//! A small HTTP/1.1 server on the standard library: one thread per connection reads one request
//! and hands it to the serving loop, which answers on a channel; the thread writes the answer and
//! closes the connection. Requests are still answered one at a time, so the session needs no
//! lock, but a slow or idle connection never holds up another one.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// The longest request head (request line and headers) read.
const MAX_HEAD: usize = 64 << 10;
/// How long a connection may take to send its request, and the loop to answer it.
const PATIENCE: Duration = Duration::from_secs(30);

/// The body of a request.
#[derive(Debug)]
pub enum Body {
    /// The bytes, at most the limit the server was started with.
    Read(Vec<u8>),
    /// More than the limit: what was read of it is thrown away.
    TooBig,
}

/// One request, read in full.
#[derive(Debug)]
pub struct Request {
    /// The method, as sent (`GET`, `POST`).
    pub method: String,
    /// The target, as sent (`/api/state`, `/ui/app.js?x`).
    pub target: String,
    headers: Vec<(String, String)>,
    /// The body.
    pub body: Body,
}

impl Request {
    /// The first header named `name`, compared without case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(field, _)| field.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// A request and where its answer goes.
pub struct Incoming {
    /// The request.
    pub request: Request,
    answer: Sender<(Vec<u8>, Sender<()>)>,
    /// Who has the request: [`WAITING`], [`TAKEN`] by the loop, or [`ABANDONED`] by its connection.
    claim: Arc<AtomicU8>,
}

/// The request is queued and nobody has decided about it yet.
const WAITING: u8 = 0;
/// The loop that answers has taken the request: it will be served, so its connection waits.
const TAKEN: u8 = 1;
/// The connection gave up and answered `503`: the request must never be served.
const ABANDONED: u8 = 2;

/// Moves `claim` from [`WAITING`] to `to`; false when the other side decided first.
fn decide(claim: &AtomicU8, to: u8) -> bool {
    claim
        .compare_exchange(WAITING, to, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

impl Incoming {
    /// Sends the answer: `status`, extra `headers`, `body`, and returns at once: the connection's
    /// own thread writes it and closes the connection, so a client that does not read cannot hold
    /// up the loop that answers the others.
    pub fn respond(self, status: u16, headers: &[(&str, &str)], body: &[u8]) {
        drop(self.send(status, headers, body));
    }

    /// Like [`Incoming::respond`], and returns once the answer is written, so a run that ends
    /// right after answering still delivers it.
    pub fn respond_and_wait(self, status: u16, headers: &[(&str, &str)], body: &[u8]) {
        if let Some(done) = self.send(status, headers, body) {
            // why: the wait only orders the answer before the run ends; a timeout changes nothing.
            done.recv_timeout(PATIENCE).unwrap_or_default();
        }
    }

    fn send(self, status: u16, headers: &[(&str, &str)], body: &[u8]) -> Option<Receiver<()>> {
        let (written, done) = mpsc::channel();
        // why: a connection that has gone away is not the studio's problem.
        self.answer
            .send((response(status, headers, body), written))
            .ok()
            .map(|()| done)
    }
}

/// The listener: requests arrive through [`Server::recv_timeout`].
pub struct Server {
    requests: Receiver<Incoming>,
    port: u16,
}

impl Server {
    /// Listens on 127.0.0.1 at `port` (0 lets the system pick). Bodies over `max_body` bytes are
    /// [`Body::TooBig`], and at most `max_drain` bytes of them are read before the answer.
    ///
    /// # Errors
    /// The port cannot be bound.
    pub fn bind(port: u16, max_body: usize, max_drain: u64) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let port = listener.local_addr()?.port();
        let (sender, requests) = mpsc::channel();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let sender = sender.clone();
                thread::spawn(move || serve_connection(stream, &sender, max_body, max_drain));
            }
        });
        Ok(Self { requests, port })
    }

    /// The port it listens on.
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// The next request, or `None` after `wait` without one.
    ///
    /// # Errors
    /// The listener thread is gone.
    ///
    /// A request whose connection already answered `503 busy` is dropped unserved, so a client is
    /// never told an edit failed while it lands.
    pub fn recv_timeout(&self, wait: Duration) -> io::Result<Option<Incoming>> {
        let deadline = Instant::now() + wait;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.requests.recv_timeout(left) {
                Ok(incoming) if decide(&incoming.claim, TAKEN) => return Ok(Some(incoming)),
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => return Ok(None),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(io::Error::other("the listener stopped"));
                }
            }
        }
    }
}

fn serve_connection(
    stream: TcpStream,
    requests: &Sender<Incoming>,
    max_body: usize,
    max_drain: u64,
) {
    // why: an error on a socket only ends that connection.
    drop(stream.set_read_timeout(Some(PATIENCE)));
    drop(stream.set_write_timeout(Some(PATIENCE)));
    let Ok(reader) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(reader);
    let mut writer = stream;
    let (answer, written) = match read_request(&mut reader, max_body, max_drain, PATIENCE) {
        Ok(Some(request)) => {
            let (answer, reply) = mpsc::channel();
            let claim = Arc::new(AtomicU8::new(WAITING));
            let incoming = Incoming {
                request,
                answer,
                claim: Arc::clone(&claim),
            };
            if requests.send(incoming).is_err() {
                return;
            }
            match reply.recv_timeout(PATIENCE) {
                Ok((bytes, written)) => (bytes, Some(written)),
                Err(RecvTimeoutError::Timeout) if decide(&claim, ABANDONED) => (busy(), None),
                // why: the loop took the request, so it will be served: its answer is the truth.
                Err(RecvTimeoutError::Timeout) => match reply.recv() {
                    Ok((bytes, written)) => (bytes, Some(written)),
                    Err(_) => (busy(), None),
                },
                Err(RecvTimeoutError::Disconnected) => (busy(), None),
            }
        }
        Ok(None) => return,
        Err(status) => (
            response(status, &[("Content-Type", "text/plain")], b"bad request"),
            None,
        ),
    };
    drop(writer.write_all(&answer));
    drop(writer.flush());
    drop(writer.shutdown(Shutdown::Write));
    if let Some(written) = written {
        // why: nobody waiting for the write is fine.
        written.send(()).unwrap_or_default();
    }
}

fn busy() -> Vec<u8> {
    response(503, &[("Content-Type", "text/plain")], b"busy")
}

/// Reads one request. `Ok(None)` when the client closed without sending one, `Err(status)` for a
/// request that cannot be served.
fn read_request(
    reader: &mut BufReader<TcpStream>,
    max_body: usize,
    max_drain: u64,
    patience: Duration,
) -> Result<Option<Request>, u16> {
    let started = Instant::now();
    let mut head = Vec::new();
    loop {
        let before = head.len();
        limit_time(reader, started, patience)?;
        let read = reader
            .by_ref()
            .take(u64::try_from(MAX_HEAD).unwrap_or(u64::MAX))
            .read_until(b'\n', &mut head)
            .map_err(|error| failure(&error))?;
        if read == 0 {
            return if head.is_empty() { Ok(None) } else { Err(400) };
        }
        if head.len() > MAX_HEAD {
            return Err(431);
        }
        if before > 0
            && head
                .get(before..)
                .is_some_and(|line| line.iter().all(|byte| matches!(byte, b'\r' | b'\n')))
        {
            break;
        }
    }
    let text = std::str::from_utf8(&head).map_err(|_| 400_u16)?;
    let mut lines = text.split("\r\n").flat_map(|line| line.split('\n'));
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(target)) = (first.next(), first.next()) else {
        return Err(400);
    };
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(field, value)| (field.trim().to_owned(), value.trim().to_owned()))
        .collect();
    let mut request = Request {
        method: method.to_owned(),
        target: target.to_owned(),
        headers,
        body: Body::Read(Vec::new()),
    };
    if request.header("transfer-encoding").is_some() {
        return Err(411);
    }
    let length = match request.header("content-length") {
        Some(value) => value.parse::<u64>().map_err(|_| 400_u16)?,
        None => 0,
    };
    let limit = u64::try_from(max_body).unwrap_or(u64::MAX);
    request.body = if length > limit {
        // why: reading what was sent lets the client read the refusal; an error ends it anyway.
        read_within(
            reader,
            length.min(max_drain),
            started,
            patience,
            &mut io::sink(),
        )
        .unwrap_or_default();
        Body::TooBig
    } else {
        let mut body = Vec::new();
        read_within(reader, length, started, patience, &mut body)?;
        Body::Read(body)
    };
    Ok(Some(request))
}

/// The status of a failed read: a timeout is 408, anything else 400.
fn failure(error: &io::Error) -> u16 {
    match error.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => 408,
        _ => 400,
    }
}

/// Arms the read timeout with what is left of `patience` since `started`, so a client that sends
/// a byte at a time cannot hold the connection past it.
fn limit_time(
    reader: &BufReader<TcpStream>,
    started: Instant,
    patience: Duration,
) -> Result<(), u16> {
    let left = patience
        .checked_sub(started.elapsed())
        .filter(|left| !left.is_zero())
        .ok_or(408_u16)?;
    reader
        .get_ref()
        .set_read_timeout(Some(left))
        .map_err(|_| 400_u16)
}

/// Copies `length` bytes (fewer at the end of the stream) from `reader` to `out`, within the time.
fn read_within(
    reader: &mut BufReader<TcpStream>,
    length: u64,
    started: Instant,
    patience: Duration,
    out: &mut dyn Write,
) -> Result<(), u16> {
    let mut left = length;
    let mut chunk = [0_u8; 8192];
    while left > 0 {
        limit_time(reader, started, patience)?;
        let want = usize::try_from(left).map_or(chunk.len(), |left| left.min(chunk.len()));
        let got = reader
            .read(chunk.get_mut(..want).unwrap_or_default())
            .map_err(|error| failure(&error))?;
        if got == 0 {
            break;
        }
        out.write_all(chunk.get(..got).unwrap_or_default())
            .map_err(|_| 400_u16)?;
        left = left.saturating_sub(u64::try_from(got).unwrap_or(u64::MAX));
    }
    Ok(())
}

fn response(status: u16, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status} {}\r\n", reason(status)).into_bytes();
    for (name, value) in headers {
        out.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .as_bytes(),
    );
    out.extend_from_slice(body);
    out
}

const fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        408 => "Request Timeout",
        411 => "Length Required",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Content",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Status",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queued(target: &str, claim: u8) -> (Incoming, Arc<AtomicU8>) {
        let (answer, _reply) = mpsc::channel();
        let claim = Arc::new(AtomicU8::new(claim));
        let request = Request {
            method: "POST".to_owned(),
            target: target.to_owned(),
            headers: Vec::new(),
            body: Body::Read(Vec::new()),
        };
        let incoming = Incoming {
            request,
            answer,
            claim: Arc::clone(&claim),
        };
        (incoming, claim)
    }

    #[test]
    fn a_request_its_connection_answered_busy_is_never_served() {
        let (sender, requests) = mpsc::channel();
        let server = Server { requests, port: 0 };
        let (abandoned, _) = queued("/api/edit?late", ABANDONED);
        let (waiting, claim) = queued("/api/edit?next", WAITING);
        sender.send(abandoned).unwrap();
        sender.send(waiting).unwrap();
        let taken = server
            .recv_timeout(Duration::from_millis(200))
            .unwrap()
            .unwrap();
        assert_eq!(taken.request.target, "/api/edit?next");
        // why: the connection of a taken request cannot give up any more, so it waits for the answer.
        assert!(!decide(&claim, ABANDONED));
        assert!(
            server
                .recv_timeout(Duration::from_millis(50))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn a_client_that_sends_a_byte_at_a_time_is_cut_off_at_the_time_limit_not_per_read() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let drip = thread::spawn(move || {
            let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
            for byte in b"GET / HTTP/1.1\r\nHost: x\r\nX: y\r\n"
                .iter()
                .cycle()
                .take(100)
            {
                if client.write_all(&[*byte]).is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        });
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream);
        let started = Instant::now();
        let outcome = read_request(&mut reader, 1 << 20, 1 << 20, Duration::from_millis(400));
        assert_eq!(outcome.map(|r| r.is_some()), Err(408));
        assert!(started.elapsed() < Duration::from_secs(2));
        drop(reader);
        drip.join().unwrap();
    }

    #[test]
    fn a_client_that_does_not_read_its_answer_does_not_hold_up_the_loop() {
        let server = Server::bind(0, 1 << 20, 1 << 20).unwrap();
        let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, server.port())).unwrap();
        client
            .write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n")
            .unwrap();
        let incoming = server
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        let (done, finished) = mpsc::channel();
        thread::spawn(move || {
            incoming.respond(200, &[], &vec![b'x'; 64 << 20]);
            done.send(()).unwrap_or_default();
        });
        assert!(
            finished.recv_timeout(Duration::from_secs(3)).is_ok(),
            "the loop waited for a client that is not reading"
        );
        drop(client);
    }

    #[test]
    fn every_status_the_studio_sends_has_a_reason() {
        for status in [
            200, 202, 400, 401, 403, 404, 405, 408, 409, 411, 413, 415, 422, 431, 500, 503,
        ] {
            assert_ne!(reason(status), "Status", "{status}");
        }
    }
}
