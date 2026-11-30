//! The endpoints behind `/api/`.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::drawing;

use super::http::Reply;
use super::session::{Decided, Edited, Session};
use super::{Finished, review};

#[derive(Deserialize)]
struct LayoutBody {
    collapsed: Vec<String>,
}

#[derive(Deserialize)]
struct EditBody {
    base: String,
    ops: Vec<Value>,
}

#[derive(Deserialize)]
struct DecisionBody {
    #[serde(default)]
    base: String,
    #[serde(default)]
    note: String,
}

/// Reads a JSON body, or the 400 to answer.
fn read<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, Reply> {
    let bad = |error: serde_json::Error| Reply::error(400, &error.to_string());
    let value: Value = serde_json::from_slice(body).map_err(bad)?;
    // why: serde reads a struct from a JSON array too; an endpoint takes an object.
    if !value.is_object() {
        return Err(Reply::error(400, "send a JSON object"));
    }
    serde_json::from_value(value).map_err(bad)
}

fn failed(message: &str) -> Reply {
    Reply::error(500, message)
}

/// `GET /api/version`.
pub fn version(session: &Session) -> Reply {
    session.version().map_or_else(
        |message| failed(&message),
        |version| Reply::json(200, &json!({ "version": version })),
    )
}

/// `GET /api/state`.
pub fn state(session: &mut Session) -> Reply {
    session
        .state()
        .map_or_else(|message| failed(&message), |state| Reply::json(200, &state))
}

/// `GET /api/svg`.
pub fn svg(session: &Session) -> Reply {
    session.drawing().map_or_else(
        |message| failed(&message),
        |drawn| Reply::file("image/svg+xml", drawing::svg(&drawn).into_bytes()),
    )
}

/// `GET /api/node/<id>`.
pub fn node(session: &mut Session, id: &str) -> Reply {
    match session.node(id) {
        Ok(Some(view)) => Reply::json(200, &view),
        Ok(None) => Reply::error(404, "unknown node"),
        Err(message) => failed(&message),
    }
}

/// `POST /api/layout`.
pub fn layout(session: &mut Session, body: &[u8]) -> Reply {
    let parsed: LayoutBody = match read(body) {
        Ok(parsed) => parsed,
        Err(reply) => return reply,
    };
    session.collapse(parsed.collapsed.into_iter().collect::<BTreeSet<_>>());
    match session
        .drawing()
        .and_then(|drawn| serde_json::to_value(drawn).map_err(|error| error.to_string()))
    {
        Ok(drawn) => Reply::json(200, &json!({ "drawing": drawn })),
        Err(message) => failed(&message),
    }
}

/// `POST /api/edit`.
pub fn edit(session: &mut Session, body: &[u8]) -> Reply {
    let parsed: EditBody = match read(body) {
        Ok(parsed) => parsed,
        Err(reply) => return reply,
    };
    match session.edit(&parsed.base, &parsed.ops) {
        Edited::Done(state) => Reply::json(200, &state),
        Edited::Stale(state) => Reply::json(
            409,
            &json!({ "error": "the contract changed since base", "state": state }),
        ),
        Edited::Refused { error, index } => {
            Reply::json(422, &json!({ "error": error, "index": index }))
        }
        Edited::Failed(message) => failed(&message),
    }
}

/// `POST /api/review/accept`.
pub fn accept(session: &mut Session, body: &[u8]) -> Reply {
    let parsed: DecisionBody = match read(body) {
        Ok(parsed) => parsed,
        Err(reply) => return reply,
    };
    match session.accept(&parsed.base, &parsed.note) {
        Decided::Line(line) => {
            let mut reply = Reply::json(200, &json!({ "ok": true }));
            reply.finish = Some(Finished {
                stdout: format!("{line}\n"),
                success: true,
            });
            reply
        }
        Decided::Conflict(state) => Reply::json(
            409,
            &json!({ "error": "the contract or the proposal changed; look again", "state": state }),
        ),
        Decided::NoReview => Reply::error(404, "not in review mode"),
        Decided::Failed(message) => failed(&message),
    }
}

/// `POST /api/review/reject`.
pub fn reject(session: &Session, body: &[u8]) -> Reply {
    let parsed: DecisionBody = match read(body) {
        Ok(parsed) => parsed,
        Err(reply) => return reply,
    };
    if session.review().is_none() {
        return Reply::error(404, "not in review mode");
    }
    let mut reply = Reply::json(200, &json!({ "ok": true }));
    reply.finish = Some(Finished {
        stdout: format!("{}\n", review::rejected_line(&parsed.note)),
        success: false,
    });
    reply
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_that_is_not_an_object_is_refused() {
        assert!(read::<LayoutBody>(br#"{"collapsed":["a"]}"#).is_ok());
        assert!(read::<LayoutBody>(br#"[["a"]]"#).is_err());
        assert!(read::<DecisionBody>(b"[]").is_err());
        assert!(read::<DecisionBody>(b"{}").is_ok());
        assert!(read::<EditBody>(br#"["v", []]"#).is_err());
    }
}
