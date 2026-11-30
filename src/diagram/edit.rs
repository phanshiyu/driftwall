//! Edits a contract the way a careful human would: the lines that must change change, and every
//! other byte stays. Text in, text out; see "Contract editing" in `docs/DESIGN.md`.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::outline::{IdSpan, Outline, OutlineBoundary, OutlineDirective, Part, id_spans, outline};
use crate::contract::{EdgeKind, NodeId};

/// One change to a contract. Ops apply in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum EditOp {
    /// Declares a node in `parent`, or at the top level.
    AddNode {
        /// The new id.
        id: String,
        /// The label, if any.
        label: Option<String>,
        /// The boundary to put it in.
        parent: Option<String>,
    },
    /// Sets or removes the label of a node or a boundary.
    SetLabel {
        /// The node or boundary.
        id: String,
        /// The new label, `None` to remove it.
        label: Option<String>,
    },
    /// Moves a node declaration into another boundary or to the top level.
    MoveNode {
        /// The node.
        id: String,
        /// The new boundary, `None` for the top level.
        parent: Option<String>,
    },
    /// Removes a node with its edges and its subject directives.
    DeleteNode {
        /// The node.
        id: String,
    },
    /// Adds an empty boundary in `parent`, or at the top level.
    AddBoundary {
        /// The new id.
        id: String,
        /// The label, if any.
        label: Option<String>,
        /// The boundary to put it in.
        parent: Option<String>,
    },
    /// Removes an empty boundary nothing names.
    DeleteBoundary {
        /// The boundary.
        id: String,
    },
    /// Adds an edge between two nodes or boundaries.
    AddEdge {
        /// The source.
        from: String,
        /// The target.
        to: String,
        /// The kind, written with its arrow and label.
        kind: EdgeKind,
    },
    /// Removes the edge between two ids.
    DeleteEdge {
        /// The source.
        from: String,
        /// The target.
        to: String,
    },
    /// Rewrites the arrow of an edge.
    SetEdgeKind {
        /// The source.
        from: String,
        /// The target.
        to: String,
        /// The new kind.
        kind: EdgeKind,
    },
    /// Writes, replaces or removes `%% <kind> <subject>: <value>`.
    SetDirective {
        /// `budget`, `map`, `packages`, `forbid-packages` or `exports`.
        kind: String,
        /// The node the directive is about.
        subject: String,
        /// The text after the colon, `None` to remove the line.
        value: Option<String>,
    },
    /// Renames a node or a boundary everywhere the contract names it.
    RenameId {
        /// The id now.
        from: String,
        /// The id to write.
        to: String,
    },
    /// Removes a blank line, or a bare `%%` before the header.
    RemoveLine {
        /// The 1-indexed line.
        line: u32,
    },
    /// Replaces the whole text.
    SetSource {
        /// The new text.
        text: String,
    },
}

/// An op that could not be applied. Nothing was changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("op {index}: {reason}")]
pub struct EditError {
    /// The 0-indexed position of the failing op.
    pub index: usize,
    /// Why it failed.
    pub reason: String,
}

/// Applies `ops` to `source` in order, all or none.
///
/// # Errors
/// Returns the index of the first op that failed and why: a missing or taken id, a label the
/// grammar cannot hold, a name that is still used elsewhere, or a result that does not parse.
pub fn apply(source: &str, ops: &[EditOp]) -> Result<String, EditError> {
    let mut text = source.to_owned();
    for (index, op) in ops.iter().enumerate() {
        text = step(&text, op).map_err(|reason| EditError { index, reason })?;
    }
    Ok(text)
}

/// The text after one op, checked to parse and to show the op's effect.
fn step(text: &str, op: &EditOp) -> Result<String, String> {
    if let EditOp::SetSource { text: new } = op {
        outline(new).map_err(|e| e.to_string())?;
        return Ok(new.clone());
    }
    let before = outline(text).map_err(|e| e.to_string())?;
    let mut doc = Doc::new(text);
    run(op, &mut doc, &before)?;
    let written = doc.render();
    let after = outline(&written).map_err(|e| e.to_string())?;
    verify(op, &before, &after)?;
    Ok(written)
}

/// The lines of a file, each with its own line end, so a file with mixed ends keeps them.
struct Doc {
    lines: Vec<Line>,
    /// The end new lines get: the first one the file has.
    eol: String,
}

struct Line {
    text: String,
    eol: String,
}

impl Doc {
    fn new(source: &str) -> Self {
        let lines: Vec<Line> = source
            .split_inclusive('\n')
            .map(|chunk| {
                let (text, eol) = chunk
                    .strip_suffix("\r\n")
                    .map(|text| (text, "\r\n"))
                    .or_else(|| chunk.strip_suffix('\n').map(|text| (text, "\n")))
                    .unwrap_or((chunk, ""));
                Line {
                    text: text.to_owned(),
                    eol: eol.to_owned(),
                }
            })
            .collect();
        let eol = lines
            .iter()
            .map(|line| line.eol.as_str())
            .find(|eol| !eol.is_empty())
            .unwrap_or("\n")
            .to_owned();
        Self { lines, eol }
    }

    fn render(&self) -> String {
        self.lines
            .iter()
            .flat_map(|line| [line.text.as_str(), line.eol.as_str()])
            .collect()
    }

    /// The text of the 1-indexed `line`.
    fn text(&self, line: u32) -> &str {
        usize::try_from(line)
            .ok()
            .and_then(|line| line.checked_sub(1))
            .and_then(|at| self.lines.get(at))
            .map_or("", |line| line.text.as_str())
    }

    fn text_mut(&mut self, line: u32) -> Option<&mut String> {
        let at = usize::try_from(line).ok()?.checked_sub(1)?;
        self.lines.get_mut(at).map(|line| &mut line.text)
    }

    /// Puts `text` as a new line before the 0-indexed `at`. A file without a final line end keeps
    /// none: the line it ended with gets one and the new last line has none.
    fn insert(&mut self, at: usize, text: String) {
        let at = at.min(self.lines.len());
        let ends_bare =
            at == self.lines.len() && self.lines.last().is_some_and(|last| last.eol.is_empty());
        let eol = if ends_bare {
            if let Some(last) = self.lines.last_mut() {
                last.eol.clone_from(&self.eol);
            }
            String::new()
        } else {
            self.eol.clone()
        };
        self.lines.insert(at, Line { text, eol });
    }

    /// Removes the 1-indexed `line`. The file keeps a missing final line end missing.
    fn remove(&mut self, line: u32) {
        let Some(at) = usize::try_from(line).ok().and_then(|n| n.checked_sub(1)) else {
            return;
        };
        if at >= self.lines.len() {
            return;
        }
        let removed = self.lines.remove(at);
        if removed.eol.is_empty()
            && at == self.lines.len()
            && let Some(last) = self.lines.last_mut()
        {
            last.eol = String::new();
        }
    }

    /// The indentation of the 1-indexed `line`.
    fn indent(&self, line: u32) -> String {
        indent_of(self.text(line))
    }

    /// The indentation step of the file: its shallowest indented line, two spaces by default.
    fn step(&self) -> String {
        self.lines
            .iter()
            .filter(|line| !line.text.trim().is_empty())
            .map(|line| indent_of(&line.text))
            .filter(|indent| !indent.is_empty())
            .min_by_key(String::len)
            .unwrap_or_else(|| "  ".to_owned())
    }
}

/// The leading whitespace of `text`, after a byte order mark.
fn indent_of(text: &str) -> String {
    text.strip_prefix('\u{feff}')
        .unwrap_or(text)
        .chars()
        .take_while(|c| c.is_whitespace())
        .collect()
}

/// Where a new line goes and how it is indented.
struct Place {
    /// The 0-indexed position the line takes: the number of the line it follows.
    at: usize,
    indent: String,
}

fn at_after(line: u32) -> usize {
    usize::try_from(line).unwrap_or(usize::MAX)
}

fn run(op: &EditOp, doc: &mut Doc, o: &Outline) -> Result<(), String> {
    match op {
        EditOp::AddNode { id, label, parent } => {
            add_node(doc, o, id, label.as_deref(), parent.as_deref())
        }
        EditOp::SetLabel { id, label } => set_label(doc, o, id, label.as_deref()),
        EditOp::MoveNode { id, parent } => move_node(doc, o, id, parent.as_deref()),
        EditOp::DeleteNode { id } => delete_node(doc, o, id),
        EditOp::AddBoundary { id, label, parent } => {
            add_boundary(doc, o, id, label.as_deref(), parent.as_deref())
        }
        EditOp::DeleteBoundary { id } => delete_boundary(doc, o, id),
        EditOp::AddEdge { from, to, kind } => add_edge(doc, o, from, to, *kind),
        EditOp::DeleteEdge { from, to } => {
            let edge = find_edge(o, from, to)?;
            doc.remove(edge.line);
            Ok(())
        }
        EditOp::SetEdgeKind { from, to, kind } => set_edge_kind(doc, o, from, to, *kind),
        EditOp::SetDirective {
            kind,
            subject,
            value,
        } => set_directive(doc, o, kind, subject, value.as_deref()),
        EditOp::RenameId { from, to } => rename_id(doc, o, from, to),
        EditOp::RemoveLine { line } => remove_line(doc, o, *line),
        EditOp::SetSource { .. } => Ok(()),
    }
}

fn check_id(id: &str) -> Result<(), String> {
    NodeId::new(id)
        .map(|_| ())
        .map_err(|_| format!("`{id}` is not a valid id: it must match [A-Za-z][A-Za-z0-9_-]*"))
}

/// A label the grammar can hold: `["..."]` ends at the first `"`, and a line holds one line.
fn check_label(label: &str) -> Result<(), String> {
    if label.trim().is_empty() {
        return Err("an empty label cannot be drawn: remove the label instead".to_owned());
    }
    if label.contains('"') {
        return Err(format!(
            "the label `{label}` has a `\"`, which ends a label: the grammar has no escape"
        ));
    }
    if label.chars().any(char::is_control) {
        return Err(format!(
            "the label `{label}` has a control character or line break"
        ));
    }
    Ok(())
}

fn label_part(label: Option<&str>) -> String {
    label.map_or_else(String::new, |label| format!("[\"{label}\"]"))
}

fn is_declared(o: &Outline, id: &str) -> Option<u32> {
    let node = o.nodes.iter().find(|n| n.id == id).map(|n| n.line);
    node.or_else(|| o.boundaries.iter().find(|b| b.id == id).map(|b| b.line))
}

fn check_free(o: &Outline, id: &str) -> Result<(), String> {
    check_id(id)?;
    is_declared(o, id).map_or(Ok(()), |line| {
        Err(format!("`{id}` is already declared on line {line}"))
    })
}

fn check_parent<'a>(
    o: &'a Outline,
    parent: Option<&str>,
) -> Result<Option<&'a OutlineBoundary>, String> {
    let Some(parent) = parent else {
        return Ok(None);
    };
    o.boundaries
        .iter()
        .find(|b| b.id == parent)
        .map(Some)
        .ok_or_else(|| format!("`{parent}` is not a declared boundary"))
}

/// The lines of the nodes and boundaries written directly in `parent`.
fn children(o: &Outline, parent: Option<&str>) -> Vec<u32> {
    let nodes = o
        .nodes
        .iter()
        .filter(|n| n.parent.as_deref() == parent)
        .map(|n| n.line);
    let boundaries = o
        .boundaries
        .iter()
        .filter(|b| b.parent.as_deref() == parent)
        .map(|b| b.line);
    let mut lines: Vec<u32> = nodes.chain(boundaries).collect();
    lines.sort_unstable();
    lines
}

/// The indentation for a new child of `parent`: its sibling's, else its parent's plus one step.
fn child_indent(doc: &Doc, o: &Outline, parent: Option<&str>, sibling: Option<u32>) -> String {
    if let Some(line) = sibling.or_else(|| children(o, parent).last().copied()) {
        return doc.indent(line);
    }
    let base = parent
        .and_then(|id| o.boundaries.iter().find(|b| b.id == id))
        .map_or(o.header_line, |b| b.line);
    format!("{}{}", doc.indent(base), doc.step())
}

/// The line a declaration in `parent` follows: `parent`'s `subgraph` line or the header.
fn opening_line(o: &Outline, parent: Option<&str>) -> u32 {
    parent
        .and_then(|id| o.boundaries.iter().find(|b| b.id == id))
        .map_or(o.header_line, |b| b.line)
}

/// Where a node of `parent` goes, ignoring the node `ignore`.
fn node_place(doc: &Doc, o: &Outline, parent: Option<&str>, ignore: Option<&str>) -> Place {
    let last = o
        .nodes
        .iter()
        .filter(|n| n.parent.as_deref() == parent && Some(n.id.as_str()) != ignore)
        .map(|n| n.line)
        .max();
    Place {
        at: at_after(last.unwrap_or_else(|| opening_line(o, parent))),
        indent: child_indent(doc, o, parent, last),
    }
}

fn add_node(
    doc: &mut Doc,
    o: &Outline,
    id: &str,
    label: Option<&str>,
    parent: Option<&str>,
) -> Result<(), String> {
    check_free(o, id)?;
    label.map(check_label).transpose()?;
    check_parent(o, parent)?;
    let place = node_place(doc, o, parent, None);
    doc.insert(
        place.at,
        format!("{}{id}{}", place.indent, label_part(label)),
    );
    Ok(())
}

fn set_label(doc: &mut Doc, o: &Outline, id: &str, label: Option<&str>) -> Result<(), String> {
    label.map(check_label).transpose()?;
    let (line, keyword) = if let Some(node) = o.nodes.iter().find(|n| n.id == id) {
        (node.line, "")
    } else if let Some(boundary) = o.boundaries.iter().find(|b| b.id == id) {
        (boundary.line, "subgraph ")
    } else {
        return Err(format!("`{id}` is not a declared node or boundary"));
    };
    let written = format!("{}{keyword}{id}{}", doc.indent(line), label_part(label));
    if let Some(text) = doc.text_mut(line) {
        // why: a BOM is part of the first line's bytes; keep it in front of the rewritten line.
        let bom = if text.starts_with('\u{feff}') {
            "\u{feff}"
        } else {
            ""
        };
        *text = format!("{bom}{written}");
    }
    Ok(())
}

fn move_node(doc: &mut Doc, o: &Outline, id: &str, parent: Option<&str>) -> Result<(), String> {
    let node = o
        .nodes
        .iter()
        .find(|n| n.id == id)
        .ok_or_else(|| format!("`{id}` is not a declared node"))?;
    check_parent(o, parent)?;
    if node.parent.as_deref() == parent {
        return Ok(());
    }
    let place = node_place(doc, o, parent, Some(id));
    let declaration = doc.text(node.line).trim().to_owned();
    // why: the new line goes in first, so the old line number is still valid when it is removed.
    doc.insert(place.at, format!("{}{declaration}", place.indent));
    let old = if place.at < at_after(node.line) {
        node.line + 1
    } else {
        node.line
    };
    doc.remove(old);
    Ok(())
}

/// A directive line's number if it names `id` as one of the ids in `spans`.
fn names(doc: &Doc, d: &OutlineDirective, id: &str) -> Vec<(IdSpan, bool)> {
    let line = doc.text(d.line);
    id_spans(&d.kind, line)
        .into_iter()
        .filter(|span| line.get(span.range.clone()) == Some(id))
        .map(|span| {
            let own = span.part == Part::Subject
                || (d.kind == "facade" && d.subject.as_deref() == Some(id));
            (span, own)
        })
        .collect()
}

fn describe(doc: &Doc, line: u32) -> String {
    format!("line {line} (`{}`)", doc.text(line).trim())
}

fn delete_node(doc: &mut Doc, o: &Outline, id: &str) -> Result<(), String> {
    let node = o
        .nodes
        .iter()
        .find(|n| n.id == id)
        .ok_or_else(|| format!("`{id}` is not a declared node"))?;
    let mut gone = vec![node.line];
    gone.extend(
        o.edges
            .iter()
            .filter(|e| e.from == id || e.to == id)
            .map(|e| e.line),
    );
    for d in &o.directives {
        let found = names(doc, d, id);
        if found.is_empty() {
            continue;
        }
        let removable = matches!(
            d.kind.as_str(),
            "budget" | "map" | "packages" | "forbid-packages" | "exports" | "facade"
        ) && found.iter().all(|(_, own)| *own);
        if !removable {
            return Err(format!(
                "`{id}` is still named on {}: edit that line first",
                describe(doc, d.line)
            ));
        }
        gone.push(d.line);
    }
    remove_lines(doc, gone);
    Ok(())
}

fn remove_lines(doc: &mut Doc, mut lines: Vec<u32>) {
    lines.sort_unstable_by(|a, b| b.cmp(a));
    lines.dedup();
    for line in lines {
        doc.remove(line);
    }
}

fn add_boundary(
    doc: &mut Doc,
    o: &Outline,
    id: &str,
    label: Option<&str>,
    parent: Option<&str>,
) -> Result<(), String> {
    check_free(o, id)?;
    label.map(check_label).transpose()?;
    check_parent(o, parent)?;
    let last_boundary = o
        .boundaries
        .iter()
        .filter(|b| b.parent.as_deref() == parent)
        .max_by_key(|b| b.end_line);
    let last_node = o
        .nodes
        .iter()
        .filter(|n| n.parent.as_deref() == parent)
        .map(|n| n.line)
        .max();
    let after = last_boundary
        .map(|b| b.end_line)
        .or(last_node)
        .unwrap_or_else(|| opening_line(o, parent));
    let indent = child_indent(doc, o, parent, last_boundary.map(|b| b.line));
    doc.insert(
        at_after(after),
        format!("{indent}subgraph {id}{}", label_part(label)),
    );
    doc.insert(at_after(after) + 1, format!("{indent}end"));
    Ok(())
}

fn delete_boundary(doc: &mut Doc, o: &Outline, id: &str) -> Result<(), String> {
    let boundary = o
        .boundaries
        .iter()
        .find(|b| b.id == id)
        .ok_or_else(|| format!("`{id}` is not a declared boundary"))?;
    for line in boundary.line + 1..boundary.end_line {
        if !doc.text(line).trim().is_empty() {
            return Err(format!(
                "`{id}` still holds {}: move or delete it first",
                describe(doc, line)
            ));
        }
    }
    if let Some(edge) = o.edges.iter().find(|e| e.from == id || e.to == id) {
        return Err(format!(
            "`{id}` is still an edge endpoint on {}",
            describe(doc, edge.line)
        ));
    }
    if let Some(d) = o.directives.iter().find(|d| !names(doc, d, id).is_empty()) {
        return Err(format!(
            "`{id}` is still named on {}",
            describe(doc, d.line)
        ));
    }
    remove_lines(doc, (boundary.line..=boundary.end_line).collect());
    Ok(())
}

fn find_edge<'a>(
    o: &'a Outline,
    from: &str,
    to: &str,
) -> Result<&'a super::outline::OutlineEdge, String> {
    o.edges
        .iter()
        .find(|e| e.from == from && e.to == to)
        .ok_or_else(|| format!("there is no edge from `{from}` to `{to}`"))
}

fn add_edge(
    doc: &mut Doc,
    o: &Outline,
    from: &str,
    to: &str,
    kind: EdgeKind,
) -> Result<(), String> {
    for end in [from, to] {
        check_id(end)?;
        if is_declared(o, end).is_none() {
            return Err(format!("`{end}` is not a declared node or boundary"));
        }
    }
    if let Ok(edge) = find_edge(o, from, to) {
        return Err(format!(
            "`{from}` to `{to}` already has an edge on line {}",
            edge.line
        ));
    }
    let text = |indent: &str| format!("{indent}{from} {} {to}", kind.arrow());
    if let Some(last) = o.edges.iter().max_by_key(|e| e.line) {
        let line = text(&doc.indent(last.line));
        doc.insert(at_after(last.line), line);
        return Ok(());
    }
    let top_node = o
        .nodes
        .iter()
        .filter(|n| n.parent.is_none())
        .map(|n| n.line);
    let top_end = o
        .boundaries
        .iter()
        .filter(|b| b.parent.is_none())
        .map(|b| b.end_line);
    let after = top_node.chain(top_end).max().unwrap_or(o.header_line);
    let line = text(&child_indent(doc, o, None, None));
    doc.insert(at_after(after), line);
    Ok(())
}

/// The arrow with the display label of a plain edge kept: only `-->` and `-.->` can carry one.
fn arrow_with(kind: EdgeKind, label: Option<&str>) -> String {
    match (kind, label) {
        (EdgeKind::Implemented, Some(label)) => format!("-->|{label}|"),
        (EdgeKind::Planned, Some(label)) => format!("-.->|{label}|"),
        _ => kind.arrow().to_owned(),
    }
}

fn set_edge_kind(
    doc: &mut Doc,
    o: &Outline,
    from: &str,
    to: &str,
    kind: EdgeKind,
) -> Result<(), String> {
    let edge = find_edge(o, from, to)?;
    if edge.kind == kind {
        return Ok(());
    }
    let written = format!(
        "{}{from} {} {to}",
        doc.indent(edge.line),
        arrow_with(kind, edge.label.as_deref())
    );
    if let Some(text) = doc.text_mut(edge.line) {
        *text = written;
    }
    Ok(())
}

/// What a directive says it is about: its subject, or for a module-form `%% map prefix-*:` the
/// target as written, which is no node id and so has no subject in the outline.
fn subject_written(d: &OutlineDirective) -> Option<&str> {
    d.subject.as_deref().or_else(|| {
        let target = d.text.strip_prefix("map")?.split(':').next()?.trim();
        target.ends_with('*').then_some(target)
    })
}

const SUBJECT_KINDS: [&str; 5] = ["budget", "map", "packages", "forbid-packages", "exports"];

fn set_directive(
    doc: &mut Doc,
    o: &Outline,
    kind: &str,
    subject: &str,
    value: Option<&str>,
) -> Result<(), String> {
    if !SUBJECT_KINDS.contains(&kind) {
        return Err(format!(
            "`{kind}` is not a subject directive: expected one of {}",
            SUBJECT_KINDS.join(", ")
        ));
    }
    let module_target = kind == "map" && subject.ends_with('*');
    if module_target {
        let prefix = subject.trim_end_matches('*');
        if !prefix.is_empty() {
            check_id(prefix.strip_suffix('-').unwrap_or(prefix))?;
        }
    } else {
        check_id(subject)?;
    }
    if let Some(value) = value
        && value.chars().any(char::is_control)
    {
        return Err("the value has a control character or line break".to_owned());
    }
    let existing: Vec<&OutlineDirective> = o
        .directives
        .iter()
        .filter(|d| d.kind == kind && subject_written(d) == Some(subject))
        .collect();
    let Some(value) = value else {
        remove_lines(doc, existing.iter().map(|d| d.line).collect());
        return Ok(());
    };
    let value = value.trim();
    let text = if value.is_empty() {
        format!("%% {kind} {subject}:")
    } else {
        format!("%% {kind} {subject}: {value}")
    };
    if let Some((first, rest)) = existing.split_first() {
        if first.text != text.get(3..).unwrap_or_default() {
            let written = format!("{}{text}", doc.indent(first.line));
            if let Some(line) = doc.text_mut(first.line) {
                *line = written;
            }
        }
        remove_lines(doc, rest.iter().map(|d| d.line).collect());
        return Ok(());
    }
    let same_kind = o
        .directives
        .iter()
        .filter(|d| d.kind == kind)
        .max_by_key(|d| d.line);
    if let Some(last) = same_kind {
        let written = format!("{}{text}", doc.indent(last.line));
        doc.insert(at_after(last.line), written);
        return Ok(());
    }
    let end = doc
        .lines
        .iter()
        .rposition(|line| !line.text.trim().is_empty())
        .map_or(0, |at| at + 1);
    let indent = o.directives.iter().max_by_key(|d| d.line).map_or_else(
        || format!("{}{}", doc.indent(o.header_line), doc.step()),
        |d| doc.indent(d.line),
    );
    doc.insert(end, format!("{indent}{text}"));
    Ok(())
}

/// Where the id of a declaration starts in its line: after the indentation and `subgraph `.
fn declaration_id(text: &str, keyword: &str) -> Range<usize> {
    let bom = if text.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let after_indent = text
        .get(bom..)
        .map_or(0, |t| t.len() - t.trim_start().len());
    let mut start = bom + after_indent + keyword.len();
    if !keyword.is_empty() {
        let rest = text.get(start..).unwrap_or_default();
        start += rest.len() - rest.trim_start().len();
    }
    let id_len = text
        .get(start..)
        .map_or(0, |rest| super::parse::split_ident(rest).0.len());
    start..start + id_len
}

fn rename_id(doc: &mut Doc, o: &Outline, from: &str, to: &str) -> Result<(), String> {
    check_id(to)?;
    if is_declared(o, from).is_none() {
        return Err(format!("`{from}` is not a declared node or boundary"));
    }
    if from == to {
        return Ok(());
    }
    if let Some(line) = is_declared(o, to) {
        return Err(format!("`{to}` is already declared on line {line}"));
    }
    let mut changes: Vec<(u32, Vec<Range<usize>>)> = Vec::new();
    for node in o.nodes.iter().filter(|n| n.id == from) {
        changes.push((node.line, vec![declaration_id(doc.text(node.line), "")]));
    }
    for boundary in o.boundaries.iter().filter(|b| b.id == from) {
        let range = declaration_id(doc.text(boundary.line), "subgraph");
        changes.push((boundary.line, vec![range]));
    }
    for edge in o.edges.iter().filter(|e| e.from == from || e.to == from) {
        let text = doc.text(edge.line);
        let mut ranges = Vec::new();
        if edge.from == from {
            ranges.push(declaration_id(text, ""));
        }
        if edge.to == from {
            let end = text.trim_end().len();
            ranges.push(end - edge.to.len()..end);
        }
        changes.push((edge.line, ranges));
    }
    for d in &o.directives {
        let found = names(doc, d, from);
        if d.kind == "each" && found.iter().any(|(span, _)| span.part == Part::Body) {
            return Err(format!(
                "`{from}` is named in the list of {}: it may be a role or a fixed end, \
                 so it is not rewritten; edit that line first",
                describe(doc, d.line)
            ));
        }
        if !found.is_empty() {
            changes.push((
                d.line,
                found.into_iter().map(|(span, _)| span.range).collect(),
            ));
        }
    }
    for (line, mut ranges) in changes {
        ranges.sort_by_key(|range| std::cmp::Reverse(range.start));
        if let Some(text) = doc.text_mut(line) {
            for range in ranges {
                text.replace_range(range, to);
            }
        }
    }
    Ok(())
}

fn remove_line(doc: &mut Doc, o: &Outline, line: u32) -> Result<(), String> {
    let at = usize::try_from(line)
        .ok()
        .filter(|at| (1..=doc.lines.len()).contains(at));
    if at.is_none() {
        return Err(format!(
            "there is no line {line}: the file has {} lines",
            doc.lines.len()
        ));
    }
    let text = doc.text(line);
    let blank = text.trim().is_empty();
    let bare_before_header =
        line < o.header_line && text.strip_prefix('\u{feff}').unwrap_or(text).trim_start() == "%%";
    if !blank && !bare_before_header {
        return Err(format!(
            "line {line} (`{}`) is not a blank line or a bare `%%` before the header",
            text.trim()
        ));
    }
    doc.remove(line);
    Ok(())
}

/// Checks the outline after an op shows what the op was for.
fn verify(op: &EditOp, before: &Outline, after: &Outline) -> Result<(), String> {
    let ok = match op {
        EditOp::AddNode { id, label, parent } => after
            .nodes
            .iter()
            .any(|n| n.id == *id && n.label == *label && n.parent == *parent),
        EditOp::SetLabel { id, label } => {
            after.nodes.iter().any(|n| n.id == *id && n.label == *label)
                || after
                    .boundaries
                    .iter()
                    .any(|b| b.id == *id && b.label == *label)
        }
        EditOp::MoveNode { id, parent } => after
            .nodes
            .iter()
            .any(|n| n.id == *id && n.parent == *parent),
        EditOp::DeleteNode { id } => {
            !after.nodes.iter().any(|n| n.id == *id)
                && !after.edges.iter().any(|e| e.from == *id || e.to == *id)
        }
        EditOp::AddBoundary { id, label, parent } => after.boundaries.iter().any(|b| {
            b.id == *id && b.label == *label && b.parent == *parent && b.end_line > b.line
        }),
        EditOp::DeleteBoundary { id } => !after.boundaries.iter().any(|b| b.id == *id),
        EditOp::AddEdge { from, to, kind } | EditOp::SetEdgeKind { from, to, kind } => after
            .edges
            .iter()
            .any(|e| e.from == *from && e.to == *to && e.kind == *kind),
        EditOp::DeleteEdge { from, to } => {
            !after.edges.iter().any(|e| e.from == *from && e.to == *to)
        }
        EditOp::SetDirective {
            kind,
            subject,
            value,
        } => {
            let lines = after
                .directives
                .iter()
                .filter(|d| d.kind == *kind && subject_written(d) == Some(subject.as_str()));
            lines.count() == usize::from(value.is_some())
        }
        EditOp::RenameId { from, to } => {
            from == to
                || (is_declared(after, to).is_some()
                    && is_declared(after, from).is_none()
                    && after.edges.len() == before.edges.len()
                    && after.nodes.len() == before.nodes.len()
                    && after.boundaries.len() == before.boundaries.len()
                    && after.directives.len() == before.directives.len())
        }
        EditOp::RemoveLine { .. } | EditOp::SetSource { .. } => true,
    };
    if ok {
        Ok(())
    } else {
        Err("the result does not show the change: this is a bug in the editor".to_owned())
    }
}
