//! The atlas: one layout, drawn at several levels of detail, see "Atlas (semantic zoom)" in
//! `docs/DESIGN.md`.
//!
//! Every box is placed once, with nothing collapsed, so it is where it is at every level. A level
//! only decides which boxes are visible and which arrows join them: the boundaries deeper than the
//! level are closed tiles that stand for what they hold, and the arrows are the ones of
//! [`layout`](super::layout) with those boundaries collapsed, routed over the same geometry.

use std::collections::BTreeSet;

use serde::Serialize;

use super::place::num;
use super::tree::{Kind, Tree};
use super::{
    Arranged, Container, DrawnEdge, Layer, NodeBox, Overlay, arrange, boxes, chains, layers, links,
    route,
};
use crate::contract::Contract;

/// The meter of a node that is closest to, or furthest over, its limit.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorstMeter {
    /// The node that has it.
    pub node: String,
    /// Which budget: `fan-out`, `files`, `lines` or `interface`.
    pub meter: String,
    /// What the node has.
    pub actual: usize,
    /// What the budget allows.
    pub limit: usize,
    /// `actual / limit`, to 3 decimals; a limit of 0 counts as 1.
    pub ratio: f64,
}

/// What a boundary holds, for the closed tile that stands for it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    /// The nodes inside it, at any depth.
    pub nodes: usize,
    /// The findings of those nodes, summed.
    pub findings: usize,
    /// The highest `actual / limit` of any meter of those nodes; `None` without a meter.
    pub worst_meter: Option<WorstMeter>,
}

/// A boundary of the atlas.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AtlasContainer {
    /// The boundary id.
    pub id: String,
    /// The label, wrapped.
    pub lines: Vec<String>,
    /// Left.
    pub x: f64,
    /// Top.
    pub y: f64,
    /// Width.
    pub w: f64,
    /// Height.
    pub h: f64,
    /// 1 at the top level.
    pub depth: u32,
    /// The boundary around it.
    pub parent: Option<String>,
    /// What it holds.
    pub summary: Summary,
}

/// A node of the atlas.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AtlasNode {
    /// The node as [`layout`](super::layout) draws it.
    #[serde(flatten)]
    pub node: NodeBox,
    /// The boundary around it.
    pub parent: Option<String>,
    /// 1 at the top level, one more than its boundary.
    pub depth: u32,
}

/// An arrow of one level.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AtlasEdge {
    /// The arrow as [`layout`](super::layout) draws it; its kind is `mixed` when the merged edges
    /// differ in kind.
    #[serde(flatten)]
    pub edge: DrawnEdge,
    /// How many edges are merged into it.
    pub members: usize,
}

/// The arrows of one level of detail.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Level {
    /// 0 shows the top-level boundaries as tiles; the last level shows every node.
    pub level: u32,
    /// The arrows between the visible items, sorted by the ids of their ends.
    pub edges: Vec<AtlasEdge>,
    /// The import sites of the edges that have no arrow at this level: inside one tile, or between
    /// a boundary and what it holds.
    pub internal: usize,
}

/// A contract laid out once and drawn at every level of detail.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Atlas {
    /// Width of the page.
    pub width: f64,
    /// Height of the page.
    pub height: f64,
    /// The bands of the `%% order` layers.
    pub layers: Vec<Layer>,
    /// Every boundary, outermost first, then by id.
    pub containers: Vec<AtlasContainer>,
    /// Every node by id.
    pub nodes: Vec<AtlasNode>,
    /// Level 0 up to the depth of the deepest boundary.
    pub levels: Vec<Level>,
}

/// The atlas of `contract`. Pure and deterministic.
#[must_use]
pub fn atlas(contract: &Contract, overlay: Option<&Overlay>) -> Atlas {
    let full = arrange(contract, &BTreeSet::new(), overlay);
    let (containers, nodes) = boxes(&full.tree, &full.placed, &full.intrinsic, overlay);
    let deepest = containers.iter().map(|c| c.depth).max().unwrap_or(0);
    // why: each level routes over the same fixed geometry and shares nothing, so they run side by side.
    let levels = std::thread::scope(|scope| {
        let mut running = Vec::new();
        for level in 0..=deepest {
            let full = &full;
            running.push(scope.spawn(move || one_level(contract, overlay, full, level)));
        }
        running
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    Atlas {
        width: full.placed.width,
        height: full.placed.height,
        layers: layers(&full.tree, &full.placed, &chains(contract)),
        containers: containers
            .into_iter()
            .map(|c| with_summary(&full.tree, c, &nodes))
            .collect(),
        nodes: nodes
            .into_iter()
            .map(|node| {
                let at = full.tree.index.get(&node.id).copied();
                AtlasNode {
                    parent: at.and_then(|at| parent_id(&full.tree, at)),
                    depth: at
                        .and_then(|at| full.tree.items.get(at))
                        .map_or(1, |item| item.depth),
                    node,
                }
            })
            .collect(),
        levels,
    }
}

fn parent_id(tree: &Tree, at: usize) -> Option<String> {
    tree.parent(at).map(|parent| tree.id(parent).to_owned())
}

/// The arrows at `level`: the boundaries of depth `level + 1` are closed over the fixed geometry.
fn one_level(contract: &Contract, overlay: Option<&Overlay>, full: &Arranged, level: u32) -> Level {
    let closed: BTreeSet<String> = full
        .tree
        .items
        .iter()
        .filter(|item| item.kind == Kind::Container && item.depth == level + 1)
        .map(|item| item.id.clone())
        .collect();
    let tree = Tree::build(contract, &closed);
    let (found, internal) = links::build(contract, &tree, overlay);
    let edges = route::route(&tree, &found, &full.placed, &full.intrinsic)
        .into_iter()
        .zip(&found)
        .map(|(mut edge, link)| {
            if link.mixed {
                edge.kind = Some("mixed".to_owned());
            }
            AtlasEdge {
                edge,
                members: link.members,
            }
        })
        .collect();
    Level {
        level,
        edges,
        internal,
    }
}

/// The boundary with what it holds counted.
fn with_summary(tree: &Tree, c: Container, nodes: &[NodeBox]) -> AtlasContainer {
    let at = tree.index.get(&c.id).copied();
    let mut summary = Summary {
        nodes: 0,
        findings: 0,
        worst_meter: None,
    };
    // why: ties are judged on the exact share; the ratio a tile reports is rounded for show.
    let mut worst_share = f64::NEG_INFINITY;
    if let Some(at) = at {
        for node in nodes {
            let inside = tree
                .index
                .get(&node.id)
                .is_some_and(|inner| tree.within(*inner, at));
            if !inside {
                continue;
            }
            summary.nodes += 1;
            summary.findings += node.findings;
            for meter in &node.meters {
                let share = num(meter.actual) / num(meter.limit.max(1));
                // why: nodes come by id, so on a tie the first one stays.
                if share > worst_share {
                    worst_share = share;
                    summary.worst_meter = Some(WorstMeter {
                        node: node.id.clone(),
                        meter: meter.name.clone(),
                        actual: meter.actual,
                        limit: meter.limit,
                        ratio: ratio(meter.actual, meter.limit),
                    });
                }
            }
        }
    }
    AtlasContainer {
        parent: at.and_then(|at| parent_id(tree, at)),
        id: c.id,
        lines: c.lines,
        x: c.x,
        y: c.y,
        w: c.w,
        h: c.h,
        depth: c.depth,
        summary,
    }
}

/// `actual / limit` to 3 decimals, a limit of 0 counting as 1.
fn ratio(actual: usize, limit: usize) -> f64 {
    let share = num(actual) / num(limit.max(1));
    (share * 1000.0).round() / 1000.0
}
