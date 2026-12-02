//! Sizing and placing: boxes are sized bottom-up from their children, the children of a boundary
//! are laid out in rows that wrap, the top level in horizontal bands, and every position is
//! absolute in the end.
//!
//! Every length here is a whole number of px, so edges can end exactly on a border.

#![expect(
    clippy::indexing_slicing,
    reason = "every index is an item of the tree the vectors were sized from"
)]

use std::collections::BTreeMap;

use super::bands::{Level, Levels};
use super::links::Link;
use super::text;
use super::tree::{Kind, Tree};

/// Largest text width of a label before it wraps.
pub const MAX_TEXT: f64 = 200.0;
/// Font size of node labels.
pub const NODE_FONT: f64 = 13.0;
/// Font size of boundary titles.
pub const TITLE_FONT: f64 = 12.0;
/// Height of a node label line.
pub const NODE_LINE: f64 = 17.0;
/// Height of a title line.
pub const TITLE_LINE: f64 = 15.0;
/// Space between a node's text and its border, left and right.
pub const NODE_PAD_X: f64 = 12.0;
/// Space above and below a node's text.
pub const NODE_PAD_Y: f64 = 8.0;
/// Height of one budget bar with the space under it.
pub const METER_ROW: f64 = 9.0;
/// Space between a boundary's border and its children, and under its title.
pub const PAD: f64 = 14.0;
/// Space around the whole drawing.
pub const MARGIN: f64 = 24.0;
/// Space between a boundary's title text and its border, left and right.
pub const TITLE_PAD_X: f64 = 12.0;
/// Space above the title text of a boundary and below it.
pub const TITLE_PAD_Y: f64 = 5.0;
/// Space between the boxes of a row inside a boundary.
const GAP_INNER: f64 = 36.0;
/// Space between the boxes of a row at the top level.
const GAP_ROOT: f64 = 48.0;
/// Space between rows, where arrows run.
const ROW_GAP: f64 = 48.0;
/// Space between bands.
const BAND_GAP: f64 = 72.0;
/// Space between a band's shading and its content.
pub const BAND_PAD: f64 = 24.0;
/// Widest a row of a top-level band grows before it wraps.
const ROOT_MAX: f64 = 1100.0;
/// Widest the content of a top-level boundary grows before its rows wrap; each level in shrinks it.
const INNER_MAX: f64 = 1300.0;
/// How much narrower the rows of a boundary are than those of the boundary around it.
const SHRINK: f64 = 0.85;
/// The narrowest a boundary's rows are allowed to wrap at.
const LEAST_MAX: f64 = 360.0;

/// The text and size an item has before anything is placed around it.
#[derive(Debug, Clone, Default)]
pub struct Intrinsic {
    /// The label, wrapped.
    pub lines: Vec<String>,
    /// The width of a box that holds it: for a node or a collapsed boundary the whole box, for an
    /// open boundary the least width of its title.
    pub w: f64,
    /// The height likewise. For an open boundary the title band.
    pub h: f64,
}

/// A box in px.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Geo {
    /// Left.
    pub x: f64,
    /// Top.
    pub y: f64,
    /// Width.
    pub w: f64,
    /// Height.
    pub h: f64,
}

impl Geo {
    /// The horizontal middle.
    pub fn mid_x(&self) -> f64 {
        self.x + self.w / 2.0
    }
}

/// The count as a float; counts here are small.
pub fn num(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// Text and size of every item, `meters` being the budget rows of a node.
pub fn intrinsic(tree: &Tree, meters: &dyn Fn(&str) -> usize) -> Vec<Intrinsic> {
    tree.items
        .iter()
        .enumerate()
        .map(|(at, item)| match item.kind {
            Kind::Node => {
                let lines = text::wrap(&item.label, NODE_FONT, false, MAX_TEXT);
                let w =
                    (text::widest(&lines, NODE_FONT, false).ceil() + 2.0 * NODE_PAD_X).max(72.0);
                let rows = num(meters(&item.id));
                let bars = if rows > 0.0 {
                    rows * METER_ROW + 3.0
                } else {
                    0.0
                };
                let h = num(lines.len()) * NODE_LINE + 2.0 * NODE_PAD_Y + bars;
                Intrinsic { lines, w, h }
            }
            Kind::Container => {
                let lines = text::wrap(&item.label, TITLE_FONT, true, MAX_TEXT);
                let w = text::widest(&lines, TITLE_FONT, true).ceil() + 2.0 * TITLE_PAD_X;
                let title = num(lines.len()) * TITLE_LINE + 2.0 * TITLE_PAD_Y;
                if tree.is_collapsed(at) {
                    let h = (title + 12.0).max(40.0);
                    Intrinsic {
                        lines,
                        w: w.max(96.0),
                        h,
                    }
                } else {
                    Intrinsic { lines, w, h: title }
                }
            }
        })
        .collect()
}

/// A horizontal layer of the top level: the items in it and where it is.
#[derive(Debug, Clone)]
pub struct Band {
    /// The items in it.
    pub items: Vec<usize>,
    /// Top of its shading.
    pub y: f64,
    /// Height of its shading.
    pub h: f64,
}

/// The place of every item and the size of the page.
#[derive(Debug, Default)]
pub struct Placed {
    /// A box per item; items hidden inside a collapsed boundary have an empty one.
    pub geo: Vec<Geo>,
    /// Width of the page.
    pub width: f64,
    /// Height of the page.
    pub height: f64,
    /// The bands of the top level, top to bottom.
    pub bands: Vec<Band>,
}

struct Placer<'a> {
    tree: &'a Tree,
    levels: &'a Levels,
    intrinsic: &'a [Intrinsic],
    size: Vec<(f64, f64)>,
    rel: Vec<(f64, f64)>,
    geo: Vec<Geo>,
    bands: Vec<Band>,
    /// The first placement and where the arrows pull each box to, for a second placement.
    pulled: Option<Pulled<'a>>,
}

/// What a second placement reads: the first placement, and the horizontal middle each item is
/// drawn towards.
#[derive(Clone, Copy)]
struct Pulled<'a> {
    before: &'a Placed,
    towards: &'a [Option<f64>],
}

/// Lays everything out for the orders in `levels`, every row centred.
pub fn place(tree: &Tree, levels: &Levels, intrinsic: &[Intrinsic]) -> Placed {
    place_with(tree, levels, intrinsic, None)
}

/// Lays everything out again for `before`, each row moved sideways, within the room its boundary
/// leaves, to the mean horizontal middle of the neighbours of its items.
pub fn place_pulled(
    tree: &Tree,
    levels: &Levels,
    intrinsic: &[Intrinsic],
    links: &[Link],
    before: &Placed,
) -> Placed {
    let towards = pulls(tree, links, before);
    place_with(
        tree,
        levels,
        intrinsic,
        Some(Pulled {
            before,
            towards: &towards,
        }),
    )
}

/// For every item, the mean horizontal middle in `placed` of the neighbours its arrows reach: those
/// among its siblings if it has any, else those outside the boundary around it.
fn pulls(tree: &Tree, links: &[Link], placed: &Placed) -> Vec<Option<f64>> {
    let mut among = vec![(0.0, 0usize); tree.items.len()];
    let mut beyond = vec![(0.0, 0usize); tree.items.len()];
    for link in links {
        for (near, far) in [(link.from, link.to), (link.to, link.from)] {
            let mut cursor = Some(near);
            while let Some(child) = cursor {
                let parent = tree.parent(child);
                let sibling = tree.under(far, parent);
                if sibling != Some(child) {
                    let sums = if sibling.is_some() {
                        &mut among
                    } else {
                        &mut beyond
                    };
                    sums[child].0 += placed.geo[far].mid_x();
                    sums[child].1 += 1;
                }
                cursor = parent;
            }
        }
    }
    among
        .into_iter()
        .zip(beyond)
        .map(|(near, far)| {
            let (sum, n) = if near.1 > 0 { near } else { far };
            (n > 0).then(|| sum / num(n))
        })
        .collect()
}

fn place_with(
    tree: &Tree,
    levels: &Levels,
    intrinsic: &[Intrinsic],
    pulled: Option<Pulled<'_>>,
) -> Placed {
    let count = tree.items.len();
    let mut placer = Placer {
        tree,
        levels,
        intrinsic,
        size: vec![(0.0, 0.0); count],
        rel: vec![(0.0, 0.0); count],
        geo: vec![Geo::default(); count],
        bands: Vec::new(),
        pulled,
    };
    let (w, h) = placer.measure_root();
    placer.assign(None, MARGIN, MARGIN + BAND_PAD);
    for band in &mut placer.bands {
        band.y += MARGIN + BAND_PAD;
    }
    Placed {
        geo: placer.geo,
        width: w + 2.0 * MARGIN,
        height: h + 2.0 * (MARGIN + BAND_PAD),
        bands: placer.bands,
    }
}

impl Placer<'_> {
    /// Sizes and places the bands of the top level: each a few wrapped rows, centred on the widest.
    fn measure_root(&mut self) -> (f64, f64) {
        let level = self.levels.levels.get(&None).cloned().unwrap_or_default();
        let mut plans = Vec::new();
        for group in &level.groups {
            for item in group {
                self.measure_item(*item);
            }
            let rows = self.wrap(group, ROOT_MAX, GAP_ROOT, false);
            let (w, h) = self.extent(&rows, GAP_ROOT);
            plans.push((group.clone(), rows, w, h));
        }
        let total = plans.iter().map(|plan| plan.2).fold(0.0, f64::max);
        let mut y = 0.0;
        for (items, rows, _, h) in plans {
            self.place_rows(&rows, (total, GAP_ROOT), (0.0, y), MARGIN);
            self.bands.push(Band {
                items,
                y: y - BAND_PAD,
                h: h + 2.0 * BAND_PAD,
            });
            y += h + BAND_GAP;
        }
        let height = if self.bands.is_empty() {
            0.0
        } else {
            y - BAND_GAP
        };
        (total, height)
    }

    /// Splits `sequence` into rows no wider than `max`, or into a grid of about square shape.
    fn wrap(&self, sequence: &[usize], max: f64, gap: f64, grid: bool) -> Vec<Vec<usize>> {
        let mut rows: Vec<Vec<usize>> = Vec::new();
        if grid {
            let mut columns = 1;
            while columns * columns < sequence.len() {
                columns += 1;
            }
            rows.extend(sequence.chunks(columns).map(<[usize]>::to_vec));
            return rows;
        }
        let mut width = 0.0;
        for item in sequence {
            let own = self.size[*item].0;
            match rows.last_mut() {
                Some(row) if width + gap + own <= max => {
                    row.push(*item);
                    width += gap + own;
                }
                _ => {
                    rows.push(vec![*item]);
                    width = own;
                }
            }
        }
        rows
    }

    /// The width and height of rows laid out one under the other.
    fn extent(&self, rows: &[Vec<usize>], gap: f64) -> (f64, f64) {
        let width = rows
            .iter()
            .map(|row| self.row_size(row, gap).0)
            .fold(0.0, f64::max);
        let heights: f64 = rows.iter().map(|row| self.row_size(row, gap).1).sum();
        (width, heights + ROW_GAP * num(rows.len().saturating_sub(1)))
    }

    /// How far from the left of its room a row starts: half the slack, or as near as the slack
    /// allows to where the neighbours of its items would have it.
    fn row_left(&self, row: &[usize], gap: f64, base: f64, slack: f64) -> f64 {
        let centred = (slack / 2.0).floor();
        let Some(pulled) = self.pulled else {
            return centred;
        };
        let mut offset = 0.0;
        let mut wants = Vec::new();
        for at in row {
            let w = self.size[*at].0;
            if let Some(Some(x)) = pulled.towards.get(*at) {
                wants.push(x - base - offset - w / 2.0);
            }
            offset += w + gap;
        }
        if wants.is_empty() || slack <= 0.0 {
            return centred;
        }
        (wants.iter().sum::<f64>() / num(wants.len()))
            .clamp(0.0, slack)
            .floor()
    }

    fn row_size(&self, row: &[usize], gap: f64) -> (f64, f64) {
        let width: f64 = row.iter().map(|at| self.size[*at].0).sum();
        let height = row.iter().map(|at| self.size[*at].1).fold(0.0, f64::max);
        (gap * num(row.len().saturating_sub(1)) + width, height)
    }

    /// Sets where each item of the rows sits: rows in `total.0`, boxes centred in their row. A row
    /// is centred, or with a second placement moved towards its items' neighbours, `base` being the
    /// absolute left of the rows' area in the first placement.
    fn place_rows(
        &mut self,
        rows: &[Vec<usize>],
        total: (f64, f64),
        origin: (f64, f64),
        base: f64,
    ) {
        let (total_w, gap) = total;
        let mut y = origin.1;
        for row in rows {
            let (row_w, row_h) = self.row_size(row, gap);
            let slack = total_w - row_w;
            let left = self.row_left(row, gap, base, slack);
            let mut x = origin.0 + left;
            for at in row {
                let (w, h) = self.size[*at];
                self.rel[*at] = (x, y + ((row_h - h) / 2.0).floor());
                x += w + gap;
            }
            y += row_h + ROW_GAP;
        }
    }

    fn measure_item(&mut self, at: usize) {
        let own = &self.intrinsic[at];
        if self.tree.kind(at) == Kind::Node || self.tree.is_collapsed(at) {
            self.size[at] = (own.w, own.h);
            return;
        }
        let (title_w, title_h) = (own.w, own.h);
        let level = self
            .levels
            .levels
            .get(&Some(at))
            .cloned()
            .unwrap_or_default();
        let sequence = level.sequence();
        for child in &sequence {
            self.measure_item(*child);
        }
        let depth = i32::try_from(self.tree.items[at].depth).unwrap_or(1);
        let max = (INNER_MAX * SHRINK.powi(depth - 1)).max(LEAST_MAX);
        let rows: Vec<Vec<usize>> = level
            .groups
            .iter()
            .flat_map(|group| self.wrap(group, max, GAP_INNER, level.grid))
            .collect();
        let (w, h) = self.extent(&rows, GAP_INNER);
        let origin = (PAD, title_h + TITLE_PAD_Y);
        let content_w = w.max(title_w - 2.0 * PAD);
        let base = self.pulled.map_or(0.0, |p| p.before.geo[at].x + PAD);
        self.place_rows(&rows, (content_w, GAP_INNER), origin, base);
        self.size[at] = (content_w + 2.0 * PAD, title_h + TITLE_PAD_Y + h + PAD);
    }

    /// Fixes the absolute box of every item of a level, the level's corner at `(ox, oy)`.
    fn assign(&mut self, level: Option<usize>, ox: f64, oy: f64) {
        let sequence = self
            .levels
            .levels
            .get(&level)
            .map(Level::sequence)
            .unwrap_or_default();
        for at in sequence {
            let (rx, ry) = self.rel[at];
            let (w, h) = self.size[at];
            self.geo[at] = Geo {
                x: ox + rx,
                y: oy + ry,
                w,
                h,
            };
            if self.tree.is_open_container(at) {
                self.assign(Some(at), ox + rx, oy + ry);
            }
        }
    }
}

/// Re-orders every group by the barycentre of the neighbours of its items, using the horizontal
/// middles of the boxes of `placed`. Items with no neighbour outside their group keep their place.
pub fn reorder(tree: &Tree, levels: &mut Levels, links: &[Link], placed: &Placed) {
    let keys: Vec<Option<usize>> = levels.levels.keys().copied().collect();
    for key in keys {
        let Some(level) = levels.levels.get(&key).cloned() else {
            continue;
        };
        let group_of: BTreeMap<usize, usize> = level
            .groups
            .iter()
            .enumerate()
            .flat_map(|(at, group)| group.iter().map(move |item| (*item, at)))
            .collect();
        let mut pulls: BTreeMap<usize, Vec<f64>> = BTreeMap::new();
        for link in links {
            for (near, far) in [(link.from, link.to), (link.to, link.from)] {
                let Some(child) = tree.under(near, key) else {
                    continue;
                };
                let beyond = tree.under(far, key);
                if beyond == Some(child) {
                    continue;
                }
                let same_group =
                    beyond.is_some_and(|other| group_of.get(&other) == group_of.get(&child));
                if !same_group {
                    pulls
                        .entry(child)
                        .or_default()
                        .push(placed.geo[far].mid_x());
                }
            }
        }
        let groups = level
            .groups
            .into_iter()
            .map(|group| order_group(tree, group, &pulls, placed))
            .collect();
        let grid = level.grid;
        levels.levels.insert(key, Level { groups, grid });
    }
}

fn order_group(
    tree: &Tree,
    group: Vec<usize>,
    pulls: &BTreeMap<usize, Vec<f64>>,
    placed: &Placed,
) -> Vec<usize> {
    let mut keyed: Vec<(f64, usize)> = group
        .into_iter()
        .map(|item| {
            let key = pulls.get(&item).map_or_else(
                || placed.geo[item].mid_x(),
                |xs| xs.iter().sum::<f64>() / num(xs.len()),
            );
            (key, item)
        })
        .collect();
    keyed.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then_with(|| tree.id(a.1).cmp(tree.id(b.1)))
    });
    keyed.into_iter().map(|(_, item)| item).collect()
}
