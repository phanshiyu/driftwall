//! driftwall's own picture of a contract: a deterministic layout and an SVG writer, see "Drawing" in
//! `docs/DESIGN.md`.
//!
//! [`layout`] turns a contract into a [`Drawing`], plain geometry in px that serializes to JSON, and
//! [`svg`] writes that geometry as one self-contained SVG. Neither reads a font, a file or the clock:
//! text is measured with a fixed width table, and every tie is broken by id, so the same contract
//! gives the same bytes whatever order it declares things in.

#![expect(
    clippy::suboptimal_flops,
    reason = "layout arithmetic is whole px and reads better as written than as mul_add chains"
)]

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::contract::Contract;

mod atlas;
mod atlas_svg;
mod bands;
mod links;
mod ortho;
mod place;
mod route;
mod svg;
mod text;
mod tree;

pub use atlas::{Atlas, AtlasContainer, AtlasEdge, AtlasNode, Level, Summary, WorstMeter, atlas};
pub use atlas_svg::atlas_svg;
pub use svg::svg;

/// What to draw besides the contract.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DrawOptions {
    /// Boundaries drawn as one box with their contents hidden. Ids that name no boundary, and
    /// boundaries inside another collapsed one, are ignored.
    pub collapsed: BTreeSet<String>,
    /// What the code says, drawn on top of the contract.
    pub overlay: Option<Overlay>,
}

/// What the code says, drawn on top of the contract; the caller fills it from lint or brief.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overlay {
    /// By `(from, to)` ids: how an edge stands. The status is `ok`, `undeclared`, `stale`,
    /// `planned`, `planned-realized`, `denied`, `test-only` or `open`. An entry for a pair the
    /// contract does not declare is drawn too, unless a boundary edge covers it and it is not a
    /// finding.
    pub edges: BTreeMap<(String, String), EdgeOverlay>,
    /// By node id: its budgets and findings.
    pub nodes: BTreeMap<String, NodeOverlay>,
}

/// How one edge stands in the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeOverlay {
    /// The status, as `brief` names it.
    pub status: String,
    /// The import sites that realise the edge.
    pub count: usize,
}

/// What the code says of one node.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NodeOverlay {
    /// One bar per budget limit.
    pub meters: Vec<Meter>,
    /// Findings at the node's files.
    pub findings: usize,
    /// Source files it owns.
    pub files: usize,
}

/// One budget of a node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Meter {
    /// What is measured: `fan-out`, `files`, `lines` or `interface`.
    pub name: String,
    /// What the node has.
    pub actual: usize,
    /// What the budget allows.
    pub limit: usize,
}

/// A point on the page, in px.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Point {
    /// Distance from the left.
    pub x: f64,
    /// Distance from the top.
    pub y: f64,
}

/// A boundary: an open box around its children, or one box when collapsed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Container {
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
    /// Whether it is one box with its contents hidden.
    pub collapsed: bool,
}

/// A node.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NodeBox {
    /// The node id.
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
    /// One bar per budget limit.
    pub meters: Vec<Meter>,
    /// Findings at the node's files.
    pub findings: usize,
    /// Source files it owns.
    pub files: usize,
}

/// An arrow.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DrawnEdge {
    /// The id of the node or boundary it leaves: a collapsed boundary stands for what it holds.
    pub from: String,
    /// The id of the node or boundary it enters.
    pub to: String,
    /// The declared kind by its brief JSON name; `None` when the contract does not declare it.
    pub kind: Option<String>,
    /// How the edge stands: the overlay's status, or `declared` without one.
    pub status: String,
    /// The import sites behind it, summed over every edge merged into it; 0 without an overlay.
    pub count: usize,
    /// The SVG path: straight lines with a rounded corner at each bend.
    pub d: String,
    /// The corners of the path before they are rounded, from the source's port to the target's.
    pub points: Vec<Point>,
    /// Where the label and the mark of the arrow go: half way along the path.
    pub label: Point,
    /// The stroke width in px.
    pub stroke_width: f64,
}

/// The horizontal band of a layer of `%% order`: it spans the page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Layer {
    /// The boundary the chain lists.
    pub boundary: String,
    /// Top of the band.
    pub y: f64,
    /// Height of the band.
    pub h: f64,
}

/// Everything a renderer needs to draw a contract, in px.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Drawing {
    /// Width of the page.
    pub width: f64,
    /// Height of the page.
    pub height: f64,
    /// Boundaries, outermost first, then by id.
    pub containers: Vec<Container>,
    /// Nodes by id.
    pub nodes: Vec<NodeBox>,
    /// Arrows by their ends.
    pub edges: Vec<DrawnEdge>,
    /// The top-level boundaries that `%% order` lists, top to bottom, each with its band.
    pub layers: Vec<Layer>,
}

/// How many times the orders of the columns are improved.
const SWEEPS: usize = 4;

/// How many times the rows are moved sideways towards the neighbours of their items.
const PULLS: usize = 2;

/// A contract placed: the tree, the arrows between what is drawn, and the geometry of every item.
struct Arranged {
    tree: tree::Tree,
    links: Vec<links::Link>,
    placed: place::Placed,
    intrinsic: Vec<place::Intrinsic>,
}

/// Places `contract` with the boundaries of `collapsed` drawn as one box.
fn arrange(
    contract: &Contract,
    collapsed: &BTreeSet<String>,
    overlay: Option<&Overlay>,
) -> Arranged {
    let tree = tree::Tree::build(contract, collapsed);
    let (links, _) = links::build(contract, &tree, overlay);
    let mut levels = bands::Levels::new(&tree, &links, &chains(contract));
    let meters = |id: &str| {
        overlay
            .and_then(|o| o.nodes.get(id))
            .map_or(0, |n| n.meters.len())
    };
    let intrinsic = place::intrinsic(&tree, &meters);
    let mut placed = place::place(&tree, &levels, &intrinsic);
    for _ in 0..SWEEPS {
        place::reorder(&tree, &mut levels, &links, &placed);
        placed = place::place(&tree, &levels, &intrinsic);
    }
    for _ in 0..PULLS {
        placed = place::place_pulled(&tree, &levels, &intrinsic, &links, &placed);
    }
    Arranged {
        tree,
        links,
        placed,
        intrinsic,
    }
}

/// The `%% order` chains of the contract.
fn chains(contract: &Contract) -> Vec<&[String]> {
    contract
        .rules
        .order
        .iter()
        .map(|chain| chain.boundaries.as_slice())
        .collect()
}

/// Lays `contract` out. Pure and deterministic.
#[must_use]
pub fn layout(contract: &Contract, options: &DrawOptions) -> Drawing {
    let overlay = options.overlay.as_ref();
    let Arranged {
        tree,
        links,
        placed,
        intrinsic,
    } = arrange(contract, &options.collapsed, overlay);
    let edges = route::route(&tree, &links, &placed, &intrinsic);
    let (containers, nodes) = boxes(&tree, &placed, &intrinsic, overlay);
    Drawing {
        width: placed.width,
        height: placed.height,
        containers,
        nodes,
        edges,
        layers: layers(&tree, &placed, &chains(contract)),
    }
}

/// The containers and nodes that are drawn.
fn boxes(
    tree: &tree::Tree,
    placed: &place::Placed,
    intrinsic: &[place::Intrinsic],
    overlay: Option<&Overlay>,
) -> (Vec<Container>, Vec<NodeBox>) {
    let mut containers = Vec::new();
    let mut nodes = Vec::new();
    for (at, item) in tree.items.iter().enumerate() {
        if tree.hidden(at) {
            continue;
        }
        let (Some(geo), Some(own)) = (placed.geo.get(at), intrinsic.get(at)) else {
            continue;
        };
        match item.kind {
            tree::Kind::Container => containers.push(Container {
                id: item.id.clone(),
                lines: own.lines.clone(),
                x: geo.x,
                y: geo.y,
                w: geo.w,
                h: geo.h,
                depth: item.depth,
                collapsed: item.collapsed,
            }),
            tree::Kind::Node => {
                let seen = overlay.and_then(|overlay| overlay.nodes.get(&item.id));
                nodes.push(NodeBox {
                    id: item.id.clone(),
                    lines: own.lines.clone(),
                    x: geo.x,
                    y: geo.y,
                    w: geo.w,
                    h: geo.h,
                    meters: seen.map(|seen| seen.meters.clone()).unwrap_or_default(),
                    findings: seen.map_or(0, |seen| seen.findings),
                    files: seen.map_or(0, |seen| seen.files),
                });
            }
        }
    }
    containers.sort_by(|a, b| (a.depth, &a.id).cmp(&(b.depth, &b.id)));
    nodes.sort_by(|a, b| a.id.cmp(&b.id));
    (containers, nodes)
}

/// The top-level boundaries some `%% order` chain lists, top to bottom, with the band each is in.
fn layers(tree: &tree::Tree, placed: &place::Placed, chains: &[&[String]]) -> Vec<Layer> {
    let listed: BTreeSet<&String> = chains.iter().flat_map(|chain| chain.iter()).collect();
    let mut layers: Vec<Layer> = listed
        .into_iter()
        .filter_map(|id| {
            let at = *tree.index.get(id)?;
            let band = placed.bands.iter().find(|band| band.items.contains(&at))?;
            (tree.kind(at) == tree::Kind::Container).then(|| Layer {
                boundary: id.clone(),
                y: band.y,
                h: band.h,
            })
        })
        .collect();
    layers.sort_by(|a, b| {
        a.y.total_cmp(&b.y)
            .then_with(|| a.boundary.cmp(&b.boundary))
    });
    layers
}
