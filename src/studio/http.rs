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
        respond(incoming, &reply.body, reply.status, reply.content_type);
        if let Some(finished) = finish {
            return Ok(finished);
        }
    }
}

fn respond(incoming: Incoming, body: &[u8], status: u16, content_type: &str) {
    incoming.respond(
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

fn api_route(request: &Request, context: &mut Context, name: &str) -> Reply {
    let given = request.header("x-driftwall-token").unwrap_or_default();
    if !matches(given.as_bytes(), context.token.as_bytes()) {
        return Reply::error(401, "missing or wrong token");
    }
    let Some(session) = context.session.as_mut() else {
        if request.method == "GET" {
            return Reply::json(202, &json!({ "building": true }));
        }
        return match post_body(request) {
            Ok(_) => Reply::error(503, "the studio is still starting"),
            Err(refusal) => refusal,
        };
    };
    match (request.method.as_str(), name) {
        ("GET", "version") => api::version(session),
        ("GET", "state") => api::state(session),
        ("GET", "svg") => api::svg(session),
        ("GET", node) if node.starts_with("node/") => {
            api::node(session, node.strip_prefix("node/").unwrap_or_default())
        }
        ("POST", "layout" | "edit" | "review/accept" | "review/reject") => {
            let body = match post_body(request) {
                Ok(body) => body,
                Err(refusal) => return refusal,
            };
            match name {
                "layout" => api::layout(session, body),
                "edit" => api::edit(session, body),
                "review/accept" => api::accept(session, body),
                _ => api::reject(session, body),
            }
        }
        (
            _,
            "version" | "state" | "svg" | "layout" | "edit" | "review/accept" | "review/reject",
        ) => Reply::error(405, "method not allowed"),
        _ => Reply::error(404, "not found"),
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
