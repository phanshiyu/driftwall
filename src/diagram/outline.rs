//! The statements of a contract with their lines: what an editor shows and selects.

use std::ops::Range;

use serde::Serialize;

use super::error::DiagramError;
use super::parse::{directive, edge_tail, parse, parse_label, split_ident};
use super::rules::{self, Directive};
use crate::contract::{EdgeKind, NodeId, PackageRuleKind};

/// The statements of a contract with their 1-indexed lines, in file order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Outline {
    /// The line of the `flowchart` header.
    pub header_line: u32,
    /// Every `subgraph`, outermost first within the file order.
    pub boundaries: Vec<OutlineBoundary>,
    /// Every node declaration.
    pub nodes: Vec<OutlineNode>,
    /// Every edge line, between nodes or boundaries.
    pub edges: Vec<OutlineEdge>,
    /// Every directive comment, rule and subject directives alike.
    pub directives: Vec<OutlineDirective>,
}

/// A `subgraph ... end` block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutlineBoundary {
    /// The boundary id.
    pub id: String,
    /// The label as written, `None` for a bare `subgraph id`.
    pub label: Option<String>,
    /// The boundary it is written in.
    pub parent: Option<String>,
    /// The line of `subgraph`.
    pub line: u32,
    /// The line of the closing `end`.
    pub end_line: u32,
}

/// A node declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutlineNode {
    /// The node id.
    pub id: String,
    /// The label as written, `None` for a bare id.
    pub label: Option<String>,
    /// The boundary it is written in.
    pub parent: Option<String>,
    /// The line of the declaration.
    pub line: u32,
}

/// An edge line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutlineEdge {
    /// The source id, a node or a boundary.
    pub from: String,
    /// The target id, a node or a boundary.
    pub to: String,
    /// The kind, named as `brief` JSON names it.
    pub kind: EdgeKind,
    /// The display label: a label that is neither `test` nor `type`.
    pub label: Option<String>,
    /// The line of the edge.
    pub line: u32,
}

/// A directive comment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutlineDirective {
    /// The keyword: `budget`, `map`, `packages`, `forbid-packages`, `exports`, `order`,
    /// `order-open`, `isolated`, `no-cycles`, `tests`, `facade`, `deny` or `each`.
    pub kind: String,
    /// The id the directive is about: the text before the colon, or the only node of a `facade`.
    pub subject: Option<String>,
    /// The comment after `%% `.
    pub text: String,
    /// The line of the comment.
    pub line: u32,
}

/// The statements of `source` with their lines.
///
/// # Errors
/// Returns the [`DiagramError`] of [`parse`] when the source is not a valid contract: an outline
/// of a contract that does not parse would show statements the linter rejects.
pub fn outline(source: &str) -> Result<Outline, DiagramError> {
    parse(source)?;
    let mut found = Outline {
        header_line: 0,
        boundaries: Vec::new(),
        nodes: Vec::new(),
        edges: Vec::new(),
        directives: Vec::new(),
    };
    let mut open: Vec<usize> = Vec::new();
    for (index, raw) in source.lines().enumerate() {
        let line = line_number(index);
        let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
        let text = raw.trim();
        if text.starts_with("%%") {
            if let Some(kind) = directive_kind(text) {
                found.directives.push(OutlineDirective {
                    kind: kind.to_owned(),
                    subject: subject_of(kind, raw),
                    text: text.get(2..).unwrap_or_default().trim().to_owned(),
                    line,
                });
            }
            continue;
        }
        if text.is_empty() {
            continue;
        }
        if found.header_line == 0 {
            found.header_line = line;
            continue;
        }
        let parent = open
            .last()
            .and_then(|at| found.boundaries.get(*at))
            .map(|boundary| boundary.id.clone());
        if text == "end" {
            if let Some(at) = open.pop()
                && let Some(boundary) = found.boundaries.get_mut(at)
            {
                boundary.end_line = line;
            }
        } else if let Some(rest) = text
            .strip_prefix("subgraph")
            .filter(|rest| rest.starts_with(char::is_whitespace))
        {
            let (id, tail) = split_ident(rest.trim_start());
            open.push(found.boundaries.len());
            found.boundaries.push(OutlineBoundary {
                id: id.to_owned(),
                label: parse_label(tail).map(|(label, _)| label.to_owned()),
                parent,
                line,
                end_line: line,
            });
        } else {
            statement(&mut found, text, parent, line)?;
        }
    }
    Ok(found)
}

/// Records the node or edge written as `text`.
fn statement(
    found: &mut Outline,
    text: &str,
    parent: Option<String>,
    line: u32,
) -> Result<(), DiagramError> {
    let (id, rest) = split_ident(text);
    if rest.starts_with('[') || rest.trim_start().is_empty() {
        found.nodes.push(OutlineNode {
            id: id.to_owned(),
            label: parse_label(rest).map(|(label, _)| label.to_owned()),
            parent,
            line,
        });
        return Ok(());
    }
    let (kind, to, shown) = edge_tail(rest.trim_start(), text, line)?;
    found.edges.push(OutlineEdge {
        from: id.to_owned(),
        to: to.to_owned(),
        kind,
        label: shown
            .filter(|_| !kind.is_type() && !kind.is_test())
            .map(|label| label.trim().to_owned()),
        line,
    });
    Ok(())
}

/// The 1-indexed line of the 0-indexed `index`.
pub(super) fn line_number(index: usize) -> u32 {
    u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX)
}

/// The keyword of the directive comment `text`, or `None` for a plain comment.
///
/// The order of the checks is the one of the parser, which this must agree with.
fn directive_kind(text: &str) -> Option<&'static str> {
    for keyword in [
        "exports",
        PackageRuleKind::Allow.directive(),
        PackageRuleKind::Forbid.directive(),
        "map",
    ] {
        if directive(text, keyword).is_some() {
            return Some(keyword);
        }
    }
    Some(match rules::directive(text)? {
        Directive::Order(_) => "order",
        Directive::OpenOrder(_) => "order-open",
        Directive::Isolated(_) => "isolated",
        Directive::NoCycles(_) => "no-cycles",
        Directive::Budget(_) => "budget",
        Directive::Tests(_) => "tests",
        Directive::Facade(_) => "facade",
        Directive::Each(_) => "each",
        Directive::Deny(_) => "deny",
    })
}

/// The id a directive is about: its subject, or the only id a `facade` line lists.
fn subject_of(kind: &str, line: &str) -> Option<String> {
    let spans = id_spans(kind, line);
    let only_facade = kind == "facade" && spans.len() == 1;
    spans
        .iter()
        .find(|span| span.part == Part::Subject || only_facade)
        .and_then(|span| line.get(span.range.clone()))
        .map(str::to_owned)
}

/// Where in a directive an id stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// The text before the colon: what the directive is about.
    Subject,
    /// A list after the keyword or after the colon.
    Body,
}

/// An id written in a directive comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct IdSpan {
    /// The bytes of the id in the line.
    pub range: Range<usize>,
    /// Whether it is the subject or part of a list.
    pub part: Part,
}

/// Every place the directive of `kind` on `line` writes an id that may name a node or a boundary.
///
/// Whole ids only: `billing` is not found in `billing-service`. The names of an `exports` list,
/// the globs of a `map`, the measures of a `budget` and the packages of a `packages` rule are not
/// ids. In an `each` list the roles are ids too, which only the caller can tell from fixed ends.
pub(super) fn id_spans(kind: &str, line: &str) -> Vec<IdSpan> {
    let Some(comment) = line.find("%%").map(|at| at + 2) else {
        return Vec::new();
    };
    let tail = line.get(comment..).unwrap_or_default();
    let body = comment + (tail.len() - tail.trim_start().len());
    let after_keyword = match kind {
        "budget" | "map" | "packages" | "forbid-packages" | "exports" | "each" | "deny"
        | "facade" => body + kind.len(),
        _ => body,
    };
    let colon = line
        .get(after_keyword..)
        .and_then(|rest| rest.find(':'))
        .map(|at| at + after_keyword);
    let mut spans = Vec::new();
    let has_subject = matches!(
        kind,
        "budget" | "map" | "packages" | "forbid-packages" | "exports" | "each" | "deny"
    );
    if has_subject
        && let Some(colon) = colon
        && let Some(written) = line.get(after_keyword..colon)
    {
        let lead = written.len() - written.trim_start().len();
        let start = after_keyword + lead;
        let range = start..start + written.trim().len();
        if line
            .get(range.clone())
            .is_some_and(|id| NodeId::new(id).is_ok())
        {
            spans.push(IdSpan {
                range,
                part: Part::Subject,
            });
        }
    }
    let list_from = match kind {
        "deny" | "each" | "order" | "order-open" | "isolated" => colon.map(|at| at + 1),
        "facade" => Some(after_keyword),
        _ => None,
    };
    if let Some(from) = list_from {
        spans.extend(id_tokens(line, from));
    }
    spans
}

/// The ids written in `line` from byte `from` on, skipping arrows and `|labels|`.
fn id_tokens(line: &str, from: usize) -> Vec<IdSpan> {
    let tail = line.get(from..).unwrap_or_default();
    let mut found = Vec::new();
    let mut start: Option<usize> = None;
    let mut at = 0;
    let mut close = |start: &mut Option<usize>, end: usize| {
        if let Some(begin) = start.take()
            && tail
                .get(begin..end)
                .is_some_and(|id| NodeId::new(id).is_ok())
        {
            found.push(IdSpan {
                range: from + begin..from + end,
                part: Part::Body,
            });
        }
    };
    while let Some(rest) = tail.get(at..).filter(|rest| !rest.is_empty()) {
        let arrow = ["-.->", "-->"]
            .iter()
            .find(|arrow| rest.starts_with(**arrow));
        if let Some(arrow) = arrow {
            close(&mut start, at);
            at += arrow.len();
            continue;
        }
        let Some(ch) = rest.chars().next() else {
            break;
        };
        if ch == '|' {
            close(&mut start, at);
            at += rest
                .get(1..)
                .and_then(|after| after.find('|'))
                .map_or(rest.len(), |pipe| pipe + 2);
            continue;
        }
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            start.get_or_insert(at);
        } else {
            close(&mut start, at);
        }
        at += ch.len_utf8();
    }
    close(&mut start, tail.len());
    found
}
