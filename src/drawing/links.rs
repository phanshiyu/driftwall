//! The arrows of a drawing: declared edges, boundary edges and what the overlay adds, each ending
//! on what is drawn (a node, a boundary, or a collapsed boundary standing for what is inside).

use std::collections::BTreeMap;

use crate::contract::{Contract, Edge, EdgeKind, NodeId};

use super::Overlay;
use super::tree::Tree;

/// The status an arrow has when the overlay says nothing about it.
pub const DECLARED: &str = "declared";

/// One arrow between two drawn items, with every edge merged into it.
#[derive(Debug, Clone)]
pub struct Link {
    /// The drawn item it leaves.
    pub from: usize,
    /// The drawn item it enters.
    pub to: usize,
    /// The declared kind; `None` when the contract declares nothing for it.
    pub kind: Option<EdgeKind>,
    /// The status of the worst edge merged into it.
    pub status: String,
    /// Realised import sites, summed over the merged edges.
    pub count: usize,
    /// How many edges were merged into it.
    pub members: usize,
    /// Whether the merged edges differ in kind.
    pub mixed: bool,
}

/// How bad a status is, so a merged arrow shows the worst of its edges.
fn severity(status: &str) -> u8 {
    match status {
        "denied" => 8,
        "undeclared" => 7,
        "stale" => 6,
        "planned-realized" => 5,
        "test-only" => 4,
        "planned" | "open" => 3,
        "ok" => 2,
        DECLARED => 0,
        _ => 1,
    }
}

/// Every arrow of the drawing, sorted by the ids of its two ends, and the import sites of the edges
/// that have no arrow because both ends are in one box or one holds the other.
pub fn build(contract: &Contract, tree: &Tree, overlay: Option<&Overlay>) -> (Vec<Link>, usize) {
    let mut declared: BTreeMap<(String, String), EdgeKind> = BTreeMap::new();
    for (Edge { from, to }, kind) in &contract.edges {
        declared.insert((from.to_string(), to.to_string()), *kind);
    }
    for edge in &contract.boundary_edges {
        declared
            .entry((edge.from.to_string(), edge.to.to_string()))
            .or_insert(edge.kind);
    }
    let mut entries: Vec<(String, String, Option<EdgeKind>, String, usize)> = Vec::new();
    for ((from, to), kind) in &declared {
        let seen = overlay.and_then(|overlay| overlay.edges.get(&(from.clone(), to.clone())));
        let (status, count) = seen.map_or_else(
            || (DECLARED.to_owned(), 0),
            |seen| (seen.status.clone(), seen.count),
        );
        entries.push((from.clone(), to.clone(), Some(*kind), status, count));
    }
    for ((from, to), seen) in overlay.map(|overlay| &overlay.edges).into_iter().flatten() {
        if declared.contains_key(&(from.clone(), to.clone())) {
            continue;
        }
        if covered(contract, from, to) && !matches!(seen.status.as_str(), "undeclared" | "denied") {
            continue;
        }
        entries.push((
            from.clone(),
            to.clone(),
            None,
            seen.status.clone(),
            seen.count,
        ));
    }
    merge(tree, entries)
}

/// Whether a boundary edge of the contract covers the pair of nodes.
fn covered(contract: &Contract, from: &str, to: &str) -> bool {
    let (Ok(from), Ok(to)) = (NodeId::new(from), NodeId::new(to)) else {
        return false;
    };
    let pair = Edge { from, to };
    contract
        .boundary_edges
        .iter()
        .any(|edge| edge.covers(&contract.nodes, &pair))
}

/// Maps every entry onto the items that are drawn and merges the entries that land on one pair.
fn merge(
    tree: &Tree,
    entries: Vec<(String, String, Option<EdgeKind>, String, usize)>,
) -> (Vec<Link>, usize) {
    let mut dropped = 0;
    let mut merged: BTreeMap<(usize, usize), Link> = BTreeMap::new();
    for (from, to, kind, status, count) in entries {
        let (Some(from), Some(to)) = (tree.index.get(&from), tree.index.get(&to)) else {
            continue;
        };
        let (from, to) = (tree.shown(*from), tree.shown(*to));
        // why: an arrow between a boundary and what it holds has no place to go on the page.
        if tree.within(from, to) || tree.within(to, from) {
            dropped += count;
            continue;
        }
        let link = merged.entry((from, to)).or_insert_with(|| Link {
            from,
            to,
            kind,
            status: status.clone(),
            count: 0,
            members: 0,
            mixed: false,
        });
        link.mixed |= link.members > 0 && link.kind != kind;
        link.members += 1;
        link.count += count;
        link.kind = match (link.kind, kind) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        if severity(&status) > severity(&link.status) {
            link.status = status;
        }
    }
    let mut links: Vec<Link> = merged.into_values().collect();
    links.sort_by(|a, b| (tree.id(a.from), tree.id(a.to)).cmp(&(tree.id(b.from), tree.id(b.to))));
    (links, dropped)
}
