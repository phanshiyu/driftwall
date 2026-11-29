//! Review mode: an agent proposes a contract, the user accepts, edits or rejects it.

use serde_json::{Map, Value, json};

use crate::results::ContractDiff;
use crate::views::{self, EMPTY_CONTRACT};

use super::StudioError;

/// What the proposal asks the reviewer to look at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Focus {
    /// One node or boundary.
    Node(String),
    /// One edge.
    Edge(String, String),
}

impl Focus {
    /// Reads `ID` or `A->B`.
    ///
    /// # Errors
    /// An empty id, or an arrow with an empty end.
    pub fn parse(text: &str) -> Result<Self, StudioError> {
        let bad = || StudioError::Focus(text.to_owned());
        let clean = |id: &str| {
            let id = id.trim();
            (!id.is_empty()).then(|| id.to_owned()).ok_or_else(bad)
        };
        match text.split_once("->") {
            Some((from, to)) => Ok(Self::Edge(clean(from)?, clean(to)?)),
            None => Ok(Self::Node(clean(text)?)),
        }
    }

    fn json(&self) -> Value {
        match self {
            Self::Node(id) => json!({ "node": id }),
            Self::Edge(from, to) => json!({ "from": from, "to": to }),
        }
    }
}

/// A proposal under review.
#[derive(Debug, Clone)]
pub struct Review {
    /// Why the agent proposes it.
    pub message: Option<String>,
    /// What to look at first.
    pub focus: Option<Focus>,
    /// The contract file as the studio found it; `None` when there was none.
    pub original: Option<String>,
    /// The proposal as it arrived.
    pub initial: String,
    /// The proposal now, with the reviewer's edits.
    pub proposal: String,
}

impl Review {
    /// Whether the reviewer changed the proposal.
    pub fn edited(&self) -> bool {
        self.proposal != self.initial
    }

    /// Whether the contract file is not what it was when the studio started.
    pub fn conflicts(&self, on_disk: Option<&str>) -> bool {
        on_disk != self.original.as_deref()
    }

    fn before(&self) -> &str {
        self.original.as_deref().unwrap_or(EMPTY_CONTRACT)
    }

    /// The `review` object of the state.
    ///
    /// # Errors
    /// The two texts do not compare, or the renderer fails.
    pub fn json(
        &self,
        on_disk: Option<&str>,
        render: fn(&ContractDiff) -> Result<String, String>,
    ) -> Result<Value, String> {
        let outline = crate::diagram::outline(self.before())
            .map_err(|error| error.to_string())
            .and_then(|outline| serde_json::to_value(outline).map_err(|error| error.to_string()))?;
        Ok(json!({
            "message": self.message,
            "focus": self.focus.as_ref().map(Focus::json),
            "original_source": self.original.clone().unwrap_or_default(),
            "original_outline": outline,
            "changes": self.changes(render)?,
            "conflict": self.conflicts(on_disk),
        }))
    }

    /// What the proposal as it stands changes in the original, as `driftwall diff --format json`
    /// words it: one object per change, named by `change`, the diff field it comes from.
    ///
    /// # Errors
    /// The two texts do not compare, or the renderer fails.
    pub fn changes(
        &self,
        render: fn(&ContractDiff) -> Result<String, String>,
    ) -> Result<Vec<Value>, String> {
        let diff = views::contract_diff(self.before(), &self.proposal)
            .map_err(|error| error.to_string())?;
        let document: Value =
            serde_json::from_str(&render(&diff)?).map_err(|error| error.to_string())?;
        Ok(flatten(document))
    }

    /// The one line `accept` prints.
    ///
    /// # Errors
    /// As [`Review::changes`].
    pub fn accepted_line(
        &self,
        note: &str,
        render: fn(&ContractDiff) -> Result<String, String>,
    ) -> Result<String, String> {
        Ok(json!({
            "decision": "accepted",
            "edited": self.edited(),
            "note": note,
            "changes": self.changes(render)?,
        })
        .to_string())
    }
}

/// The line `reject` prints.
pub fn rejected_line(note: &str) -> String {
    json!({ "decision": "rejected", "note": note, "changes": [] }).to_string()
}

/// The line printed when nobody decided in time.
pub fn timeout_line() -> String {
    json!({ "decision": "timeout" }).to_string()
}

/// The entries of every list in a diff document, each tagged with the list it came from. A
/// string entry becomes `{change, value}`, an object keeps its fields beside `change`.
fn flatten(document: Value) -> Vec<Value> {
    let Value::Object(fields) = document else {
        return Vec::new();
    };
    let mut changes = Vec::new();
    for (name, value) in fields {
        let Value::Array(items) = value else {
            continue;
        };
        for item in items {
            let mut change = Map::new();
            change.insert("change".to_owned(), Value::String(name.clone()));
            match item {
                Value::Object(rest) => change.extend(rest),
                other => {
                    change.insert("value".to_owned(), other);
                }
            }
            changes.push(Value::Object(change));
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(clippy::unnecessary_wraps, reason = "the signature of a renderer")]
    fn render(diff: &ContractDiff) -> Result<String, String> {
        Ok(json!({
            "version": 1,
            "added_nodes": diff.added_nodes.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "removed_nodes": [],
            "added_edges": [{ "from": "a", "to": "b", "kind": "implemented" }],
        })
        .to_string())
    }

    #[test]
    fn focus_reads_a_node_or_an_edge() {
        assert_eq!(Focus::parse("a").unwrap(), Focus::Node("a".into()));
        assert_eq!(
            Focus::parse("a -> b").unwrap(),
            Focus::Edge("a".into(), "b".into())
        );
        assert!(Focus::parse("").is_err());
        assert!(Focus::parse("a->").is_err());
    }

    #[test]
    fn changes_are_one_object_per_entry_tagged_by_list() {
        let review = Review {
            message: None,
            focus: None,
            original: Some("flowchart LR\n  a\n  b\n".into()),
            initial: "flowchart LR\n  a\n  b\n  a --> b\n".into(),
            proposal: "flowchart LR\n  a\n  b\n  a --> b\n".into(),
        };
        let changes = review.changes(render).unwrap();
        assert_eq!(
            changes,
            vec![json!({ "change": "added_edges", "from": "a", "to": "b", "kind": "implemented" })]
        );
        assert!(!review.edited());
        assert!(review.conflicts(Some("other")));
        assert!(!review.conflicts(review.original.as_deref()));
    }
}
