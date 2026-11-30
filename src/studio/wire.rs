//! A small HTTP/1.1 server on the standard library: one thread per connection reads one request
//! and hands it to the serving loop, which answers on a channel; the thread writes the answer and
//! closes the connection. Requests are still answered one at a time, so the session needs no
//! lock, but a slow or idle connection never holds up another one.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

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
}

impl Incoming {
    /// Sends the answer: `status`, extra `headers`, `body`, and returns once it is written, so
    /// a run that ends right after answering still delivers the answer. The connection closes
    /// after it.
    pub fn respond(self, status: u16, headers: &[(&str, &str)], body: &[u8]) {
        let (written, done) = mpsc::channel();
        // why: a connection that has gone away is not the studio's problem.
        if self
            .answer
            .send((response(status, headers, body), written))
            .is_ok()
        {
            // why: the wait only orders the answer before the run ends; a timeout changes nothing.
            done.recv_timeout(PATIENCE).unwrap_or_default();
        }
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
    pub fn recv_timeout(&self, wait: Duration) -> io::Result<Option<Incoming>> {
        match self.requests.recv_timeout(wait) {
            Ok(incoming) => Ok(Some(incoming)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(io::Error::other("the listener stopped")),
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
    let Ok(reader) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(reader);
    let mut writer = stream;
    let (answer, written) = match read_request(&mut reader, max_body, max_drain) {
        Ok(Some(request)) => {
            let (answer, reply) = mpsc::channel();
            if requests.send(Incoming { request, answer }).is_err() {
                return;
            }
            match reply.recv_timeout(PATIENCE) {
                Ok((bytes, written)) => (bytes, Some(written)),
                Err(_) => (busy(), None),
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
) -> Result<Option<Request>, u16> {
    let mut head = Vec::new();
    loop {
        let before = head.len();
        let read = reader
            .by_ref()
            .take(u64::try_from(MAX_HEAD).unwrap_or(u64::MAX))
            .read_until(b'\n', &mut head)
            .map_err(|_| 400_u16)?;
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
        drop(io::copy(
            &mut reader.take(length.min(max_drain)),
            &mut io::sink(),
        ));
        Body::TooBig
    } else {
        let mut body = Vec::new();
        reader
            .take(length)
            .read_to_end(&mut body)
            .map_err(|_| 400_u16)?;
        Body::Read(body)
    };
    Ok(Some(request))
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

    #[test]
    fn every_status_the_studio_sends_has_a_reason() {
        for status in [
            200, 202, 400, 401, 403, 404, 405, 409, 411, 413, 415, 422, 431, 500, 503,
        ] {
            assert_ne!(reason(status), "Status", "{status}");
        }
    }
}
