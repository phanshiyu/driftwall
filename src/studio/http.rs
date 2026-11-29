//! The HTTP layer: who may ask, what may be asked, and the routes.

use std::io::{self, Read};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tiny_http::{Header, Method, Request, Response, Server};

use super::session::Session;
use super::token::{host_allowed, matches};
use super::{Finished, StudioError, api, assets, review};

/// The largest body a POST may carry.
const MAX_BODY: usize = 1 << 20;
/// The most of a refused body that is read and thrown away, so the client can read the refusal.
const MAX_DRAIN: u64 = 16 << 20;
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
    session: &'a mut Session,
}

/// Serves requests until a review is decided or `deadline` passes.
///
/// # Errors
/// The listener fails.
pub fn serve(
    server: &Server,
    port: u16,
    token: &str,
    session: &mut Session,
    deadline: Option<Instant>,
) -> Result<Finished, StudioError> {
    let mut context = Context {
        port,
        token,
        session,
    };
    loop {
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Ok(Finished {
                stdout: format!("{}\n", review::timeout_line()),
                success: false,
            });
        }
        let Some(mut request) = server.recv_timeout(TICK).map_err(StudioError::Serve)? else {
            continue;
        };
        let reply = route(&mut request, &mut context);
        let finish = reply.finish;
        respond(request, &reply.body, reply.status, reply.content_type);
        if let Some(finished) = finish {
            return Ok(finished);
        }
    }
}

fn respond(request: Request, body: &[u8], status: u16, content_type: &str) {
    let mut response = Response::from_data(body).with_status_code(status);
    for (name, value) in [
        ("Content-Type", content_type),
        ("Cache-Control", "no-store"),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        (
            "Content-Security-Policy",
            "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'",
        ),
    ] {
        if let Ok(header) = Header::from_bytes(name.as_bytes(), value.as_bytes()) {
            response.add_header(header);
        }
    }
    // why: a client that has gone away is not the studio's problem.
    drop(request.respond(response));
}

fn header<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
    request
        .headers()
        .iter()
        .find(|header| header.field.equiv(name))
        .map(|header| header.value.as_str())
}

fn route(request: &mut Request, context: &mut Context) -> Reply {
    if !header(request, "host").is_some_and(|host| host_allowed(host, context.port)) {
        return Reply::error(403, "host not allowed");
    }
    let method = request.method().clone();
    let url = request.url().to_owned();
    let path = url.split('?').next().unwrap_or_default();
    if let Some(rest) = path.strip_prefix("/api/") {
        return api_route(request, context, &method, rest);
    }
    if method != Method::Get {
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

fn api_route(request: &mut Request, context: &mut Context, method: &Method, name: &str) -> Reply {
    let given = header(request, "x-driftwall-token").unwrap_or_default();
    if !matches(given.as_bytes(), context.token.as_bytes()) {
        return Reply::error(401, "missing or wrong token");
    }
    let session = &mut *context.session;
    match (method, name) {
        (Method::Get, "version") => api::version(session),
        (Method::Get, "state") => api::state(session),
        (Method::Get, "svg") => api::svg(session),
        (Method::Get, node) if node.starts_with("node/") => {
            api::node(session, node.strip_prefix("node/").unwrap_or_default())
        }
        (Method::Post, "layout" | "edit" | "review/accept" | "review/reject") => {
            let body = match post_body(request) {
                Ok(body) => body,
                Err(refusal) => return refusal,
            };
            match name {
                "layout" => api::layout(session, &body),
                "edit" => api::edit(session, &body),
                "review/accept" => api::accept(session, &body),
                _ => api::reject(session, &body),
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
fn post_body(request: &mut Request) -> Result<Vec<u8>, Reply> {
    let json = header(request, "content-type").is_some_and(|value| {
        value
            .split(';')
            .next()
            .is_some_and(|media| media.trim().eq_ignore_ascii_case("application/json"))
    });
    if !json {
        return Err(Reply::error(415, "send application/json"));
    }
    let too_big = || Reply::error(413, "body over 1 MiB");
    if request
        .body_length()
        .is_some_and(|length| length > MAX_BODY)
    {
        drain(request);
        return Err(too_big());
    }
    let mut body = Vec::new();
    let limit = u64::try_from(MAX_BODY)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    request
        .as_reader()
        .take(limit)
        .read_to_end(&mut body)
        .map_err(|error| Reply::error(400, &error.to_string()))?;
    if body.len() > MAX_BODY {
        drain(request);
        return Err(too_big());
    }
    Ok(body)
}

fn drain(request: &mut Request) {
    // why: an error here means the client stopped sending, which is what draining waits for.
    drop(io::copy(
        &mut request.as_reader().take(MAX_DRAIN),
        &mut io::sink(),
    ));
}
