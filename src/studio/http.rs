//! The HTTP layer: who may ask, what may be asked, and the routes.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::session::Session;
use super::token::{host_allowed, matches};
use super::wire::{Body, Incoming, Request, Server};
use super::{Finished, StudioError, api, assets, review};

/// The largest body a POST may carry.
pub const MAX_BODY: usize = 1 << 20;
/// The most of a refused body that is read and thrown away, so the client can read the refusal.
pub const MAX_DRAIN: u64 = 16 << 20;
/// How long the loop waits for a request before it looks at the clock.
const TICK: Duration = Duration::from_millis(100);

/// What to answer, and whether the run ends with it.
#[derive(Debug)]
pub struct Reply {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
    /// Set by a decision: the run ends once the answer is sent.
    pub finish: Option<Finished>,
}

impl Reply {
    /// A JSON answer.
    pub fn json(status: u16, value: &Value) -> Self {
        Self {
            status,
            content_type: "application/json",
            body: serde_json::to_vec(value).unwrap_or_default(),
            finish: None,
        }
    }

    /// A JSON answer `{ "error": message }`.
    pub fn error(status: u16, message: &str) -> Self {
        Self::json(status, &json!({ "error": message }))
    }

    /// A file.
    pub const fn file(content_type: &'static str, body: Vec<u8>) -> Self {
        Self {
            status: 200,
            content_type,
            body,
            finish: None,
        }
    }
}

/// Everything a request can touch.
struct Context<'a> {
    port: u16,
    token: &'a str,
    session: Option<Session>,
}

/// Serves requests until a review is decided or `deadline` passes. The files answer at once; the
/// API says it is building until the first session arrives on `ready`.
///
/// # Errors
/// The listener fails, or the first scan does.
pub fn serve(
    server: &Server,
    port: u16,
    token: &str,
    ready: &Receiver<Result<Session, String>>,
    deadline: Option<Instant>,
) -> Result<Finished, StudioError> {
    let mut context = Context {
        port,
        token,
        session: None,
    };
    loop {
        if context.session.is_none() {
            match ready.try_recv() {
                Ok(Ok(session)) => context.session = Some(session),
                Ok(Err(message)) => return Err(StudioError::Scan(message)),
                Err(TryRecvError::Disconnected) => {
                    return Err(StudioError::Scan("the first scan stopped".to_owned()));
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Ok(Finished {
                stdout: format!("{}\n", review::timeout_line()),
                success: false,
            });
        }
        let Some(incoming) = server.recv_timeout(TICK).map_err(StudioError::Serve)? else {
            continue;
        };
        let reply = route(&incoming.request, &mut context);
        let finish = reply.finish;
        respond(
            incoming,
            &reply.body,
            reply.status,
            reply.content_type,
            finish.is_some(),
        );
        if let Some(finished) = finish {
            return Ok(finished);
        }
    }
}

/// Sends the answer. A decision's answer is waited for, so the run that ends with it delivers it.
fn respond(incoming: Incoming, body: &[u8], status: u16, content_type: &str, last: bool) {
    let send = if last {
        Incoming::respond_and_wait
    } else {
        Incoming::respond
    };
    send(
        incoming,
        status,
        &[
            ("Content-Type", content_type),
            ("Cache-Control", "no-store"),
            ("X-Content-Type-Options", "nosniff"),
            ("Referrer-Policy", "no-referrer"),
            (
                "Content-Security-Policy",
                "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'",
            ),
        ],
        body,
    );
}

fn route(request: &Request, context: &mut Context) -> Reply {
    if !request
        .header("host")
        .is_some_and(|host| host_allowed(host, context.port))
    {
        return Reply::error(403, "host not allowed");
    }
    let path = request.target.split('?').next().unwrap_or_default();
    if let Some(rest) = path.strip_prefix("/api/") {
        return api_route(request, context, rest);
    }
    if request.method != "GET" {
        return Reply::error(405, "method not allowed");
    }
    let asset = if path == "/" {
        Some(&assets::INDEX)
    } else {
        path.strip_prefix("/ui/").and_then(assets::find)
    };
    asset.map_or_else(
        || Reply::error(404, "not found"),
        |asset| Reply::file(asset.content_type, asset.body.as_bytes().to_vec()),
    )
}

/// What an API request asks for, known before any session exists.
#[derive(Debug, PartialEq, Eq)]
enum Endpoint<'a> {
    Version,
    State,
    Svg,
    Node(&'a str),
    Layout,
    Edit,
    Accept,
    Reject,
}

impl<'a> Endpoint<'a> {
    /// The endpoint `method` and `name` name, or the status to answer: 404 for a name the API does
    /// not have, 405 for a method it does not take.
    fn of(method: &str, name: &'a str) -> Result<Self, u16> {
        let (get, post) = match name {
            "version" => (Some(Self::Version), None),
            "state" => (Some(Self::State), None),
            "svg" => (Some(Self::Svg), None),
            "layout" => (None, Some(Self::Layout)),
            "edit" => (None, Some(Self::Edit)),
            "review/accept" => (None, Some(Self::Accept)),
            "review/reject" => (None, Some(Self::Reject)),
            node => match node.strip_prefix("node/") {
                Some(id) => (Some(Self::Node(id)), None),
                None => return Err(404),
            },
        };
        match method {
            "GET" => get.ok_or(405),
            "POST" => post.ok_or(405),
            _ => Err(405),
        }
    }
}

fn api_route(request: &Request, context: &mut Context, name: &str) -> Reply {
    let given = request.header("x-driftwall-token").unwrap_or_default();
    if !matches(given.as_bytes(), context.token.as_bytes()) {
        return Reply::error(401, "missing or wrong token");
    }
    let endpoint = match Endpoint::of(&request.method, name) {
        Ok(endpoint) => endpoint,
        Err(405) => return Reply::error(405, "method not allowed"),
        Err(_) => return Reply::error(404, "not found"),
    };
    let Some(session) = context.session.as_mut() else {
        if request.method == "GET" {
            return Reply::json(202, &json!({ "building": true }));
        }
        return match post_body(request) {
            Ok(_) => Reply::error(503, "the studio is still starting"),
            Err(refusal) => refusal,
        };
    };
    match endpoint {
        Endpoint::Version => api::version(session),
        Endpoint::State => api::state(session),
        Endpoint::Svg => api::svg(session),
        Endpoint::Node(id) => api::node(session, id),
        post => {
            let body = match post_body(request) {
                Ok(body) => body,
                Err(refusal) => return refusal,
            };
            match post {
                Endpoint::Layout => api::layout(session, body),
                Endpoint::Edit => api::edit(session, body),
                Endpoint::Accept => api::accept(session, body),
                _ => api::reject(session, body),
            }
        }
    }
}

/// The body of a POST, or the refusal to send instead.
fn post_body(request: &Request) -> Result<&[u8], Reply> {
    let json = request.header("content-type").is_some_and(|value| {
        value
            .split(';')
            .next()
            .is_some_and(|media| media.trim().eq_ignore_ascii_case("application/json"))
    });
    if !json {
        return Err(Reply::error(415, "send application/json"));
    }
    match &request.body {
        Body::Read(body) => Ok(body),
        Body::TooBig => Err(Reply::error(413, "body over 1 MiB")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_endpoint_is_judged_by_name_and_method_before_the_session_exists() {
        assert_eq!(Endpoint::of("GET", "version"), Ok(Endpoint::Version));
        assert_eq!(Endpoint::of("GET", "node/a/b"), Ok(Endpoint::Node("a/b")));
        assert_eq!(Endpoint::of("POST", "edit"), Ok(Endpoint::Edit));
        assert_eq!(Endpoint::of("POST", "version"), Err(405));
        assert_eq!(Endpoint::of("GET", "edit"), Err(405));
        assert_eq!(Endpoint::of("DELETE", "state"), Err(405));
        assert_eq!(Endpoint::of("POST", "node/a"), Err(405));
        assert_eq!(Endpoint::of("GET", "nothing"), Err(404));
        assert_eq!(Endpoint::of("POST", "review"), Err(404));
    }
}
