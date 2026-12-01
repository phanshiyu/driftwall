//! One level of an [`Atlas`] as an SVG: open boundaries as boxes around their children, closed
//! tiles as filled boxes with their title and summary, and the arrows of the level.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::atlas::{Atlas, AtlasContainer};
use super::svg::svg_with_notes;
use super::text;
use super::{Container, Drawing};

/// Writes `level` of `atlas` as an SVG document; a level past the last one is the last. Same atlas
/// and level, same bytes.
#[must_use]
pub fn atlas_svg(atlas: &Atlas, level: u32) -> String {
    let Some(shown) = atlas
        .levels
        .iter()
        .find(|l| l.level == level)
        .or_else(|| atlas.levels.last())
    else {
        return svg_with_notes(&drawing(atlas, 0), &BTreeMap::new());
    };
    let mut notes = BTreeMap::new();
    for c in atlas
        .containers
        .iter()
        .filter(|c| c.depth == shown.level + 1 && is_open(atlas, c.parent.as_deref(), shown.level))
    {
        notes.insert(c.id.clone(), summary_lines(c));
    }
    let mut picture = drawing(atlas, shown.level);
    for c in &mut picture.containers {
        c.collapsed = notes.contains_key(&c.id);
    }
    picture.edges = shown.edges.iter().map(|e| e.edge.clone()).collect();
    svg_with_notes(&picture, &notes)
}

/// Whether a boundary (none for the top) is open at `level`.
fn is_open(atlas: &Atlas, id: Option<&str>, level: u32) -> bool {
    id.is_none_or(|id| {
        atlas
            .containers
            .iter()
            .find(|c| c.id == id)
            .is_some_and(|c| c.depth <= level)
    })
}

/// The geometry of the items visible at `level`.
fn drawing(atlas: &Atlas, level: u32) -> Drawing {
    let container = |c: &AtlasContainer| Container {
        id: c.id.clone(),
        lines: c.lines.clone(),
        x: c.x,
        y: c.y,
        w: c.w,
        h: c.h,
        depth: c.depth,
        collapsed: false,
    };
    Drawing {
        width: atlas.width,
        height: atlas.height,
        containers: atlas
            .containers
            .iter()
            .filter(|c| c.depth <= level + 1 && is_open(atlas, c.parent.as_deref(), level))
            .map(container)
            .collect(),
        nodes: atlas
            .nodes
            .iter()
            .filter(|n| is_open(atlas, n.parent.as_deref(), level))
            .map(|n| n.node.clone())
            .collect(),
        edges: Vec::new(),
        layers: atlas.layers.clone(),
    }
}

/// The lines a closed tile shows under its title.
fn summary_lines(c: &AtlasContainer) -> Vec<String> {
    let s = &c.summary;
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    let mut first = format!("{} node{}", s.nodes, plural(s.nodes));
    if s.findings > 0 {
        let _ = write!(first, ", {} finding{}", s.findings, plural(s.findings));
    }
    let mut lines = vec![first];
    if let Some(w) = &s.worst_meter {
        lines.push(format!("{} {} {}/{}", w.node, w.meter, w.actual, w.limit));
    }
    lines.iter().map(|line| fit(line, c.w - 16.0)).collect()
}

/// `line` at the note size, cut with an ellipsis when it is wider than `max` px, so a note never
/// runs out of its tile.
fn fit(line: &str, max: f64) -> String {
    if text::width(line, NOTE_SIZE, false) <= max {
        return line.to_owned();
    }
    let mut kept = String::new();
    for c in text::clusters(line) {
        let mut grown = kept.clone();
        grown.push_str(c);
        grown.push('\u{2026}');
        if text::width(&grown, NOTE_SIZE, false) > max {
            break;
        }
        kept.push_str(c);
    }
    kept.push('\u{2026}');
    kept
}

/// The font size of a note under a title, as the style of `svg` sets it.
const NOTE_SIZE: f64 = 11.0;
