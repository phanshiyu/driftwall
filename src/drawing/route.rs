//! Arrows as orthogonal paths: ports on the sides of the boxes, a route that crosses no node,
//! arrows to one target bundled into one trunk, and the rest nudged apart into lanes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::contract::EdgeKind;

use super::links::Link;
use super::ortho::{Dir, Grid, Rect, Veil};
use super::place::{Geo, Intrinsic, Placed, TITLE_FONT, TITLE_LINE, TITLE_PAD_X, TITLE_PAD_Y, num};
use super::text;
use super::tree::{Kind, Tree};
use super::{DrawnEdge, Point};

/// How far the obstacles are inflated, and how long the stub at a port is.
const MARGIN: f64 = 10.0;
/// Distance between a port and the side's corner.
const INSET: f64 = 8.0;
/// Distance between the lanes of arrows that run along one line.
const LANE: f64 = 4.0;
/// How far the lanes of one line may spread in all.
const LANES_SPAN: f64 = 16.0;
/// Radius of the corner of a path.
const CORNER: f64 = 6.0;
/// Stroke width of a plain arrow.
const BASE_WIDTH: f64 = 1.6;
/// Stroke width of a test or type arrow.
const THIN_WIDTH: f64 = 1.0;
/// The most a count adds to a stroke width.
const MAX_GROWTH: f64 = 3.0;

/// How far along a path the search for a free spot for a label moves at a time.
const LABEL_STEP: f64 = 4.0;
/// Width of one digit of a count label, the height of the label and the air kept around it.
const LABEL_GLYPH: f64 = 7.0;
const LABEL_HEIGHT: f64 = 12.0;
const LABEL_AIR: f64 = 1.0;
/// How far from the middle of its arrow a count may move to clear the counts already placed.
const LABEL_ROOM: f64 = 120.0;

/// More arrows than this and the router stops looking for the best route of each.
const BIG_DRAWING: usize = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

impl Side {
    /// The direction out of the box through this side.
    const fn outward(self) -> Dir {
        match self {
            Self::Top => Dir::North,
            Self::Bottom => Dir::South,
            Self::Left => Dir::West,
            Self::Right => Dir::East,
        }
    }

    const fn vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
}

/// One port of a box: either an arrow that leaves, or the one port that every arrow entering on
/// that side shares.
struct Token {
    leaving: Option<usize>,
    entering: Vec<usize>,
    others: Vec<f64>,
}

impl Token {
    fn key(&self) -> f64 {
        self.others.iter().sum::<f64>() / num(self.others.len())
    }

    fn first(&self) -> usize {
        self.leaving
            .or_else(|| self.entering.first().copied())
            .unwrap_or(usize::MAX)
    }
}

/// The name of a kind in the brief JSON.
pub const fn kind_name(kind: EdgeKind) -> &'static str {
    match kind {
        EdgeKind::Implemented => "implemented",
        EdgeKind::Planned => "planned",
        EdgeKind::Test => "test",
        EdgeKind::PlannedTest => "planned-test",
        EdgeKind::Type => "type",
        EdgeKind::PlannedType => "planned-type",
        EdgeKind::TypeTest => "type-test",
        EdgeKind::PlannedTypeTest => "planned-type-test",
    }
}

/// Rounds to one decimal.
pub fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// A number as the drawing prints it: one decimal, never `-0.0`.
pub fn fixed(value: f64) -> String {
    let text = format!("{:.1}", round1(value));
    if text == "-0.0" {
        "0.0".to_owned()
    } else {
        text
    }
}

/// Whether the two boxes are neighbours in a row: nothing between them.
fn adjacent(tree: &Tree, boxes: &[Geo], from: usize, to: usize) -> bool {
    let (Some(a), Some(b)) = (boxes.get(from), boxes.get(to)) else {
        return false;
    };
    let (left, right) = if a.x <= b.x { (a, b) } else { (b, a) };
    if left.x + left.w > right.x {
        return false;
    }
    let (top, bottom) = (a.y.max(b.y), (a.y + a.h).min(b.y + b.h));
    !leaves(tree).any(|other| {
        let Some(o) = boxes.get(other) else {
            return false;
        };
        other != from
            && other != to
            && !tree.within(other, from)
            && !tree.within(other, to)
            && o.x >= left.x + left.w - 1.0
            && o.x + o.w <= right.x + 1.0
            && o.y < bottom
            && o.y + o.h > top
    })
}

/// The items that are boxes nothing is drawn inside: nodes and collapsed boundaries.
fn leaves(tree: &Tree) -> impl Iterator<Item = usize> + '_ {
    (0..tree.items.len())
        .filter(|at| !tree.hidden(*at) && (tree.kind(*at) == Kind::Node || tree.is_collapsed(*at)))
}

/// Which sides an arrow leaves and enters by: down from a box into one below it, up into one above,
/// across between neighbours in a row, and under both otherwise.
fn sides(tree: &Tree, boxes: &[Geo], link: &Link) -> (Side, Side) {
    let (Some(f), Some(t)) = (boxes.get(link.from), boxes.get(link.to)) else {
        return (Side::Bottom, Side::Top);
    };
    if t.y >= f.y + f.h {
        (Side::Bottom, Side::Top)
    } else if f.y >= t.y + t.h {
        (Side::Top, Side::Bottom)
    } else if adjacent(tree, boxes, link.from, link.to) {
        if f.x + f.w <= t.x {
            (Side::Right, Side::Left)
        } else {
            (Side::Left, Side::Right)
        }
    } else {
        (Side::Bottom, Side::Bottom)
    }
}

/// Where the ports sit: for each arrow, the point it leaves from and the point it enters at.
fn ports(
    boxes: &[Geo],
    links: &[Link],
    chosen: &[(Side, Side)],
) -> BTreeMap<(usize, bool), (f64, f64)> {
    let mut groups: BTreeMap<(usize, Side), Vec<Token>> = BTreeMap::new();
    for (at, link) in links.iter().enumerate() {
        let Some(&(from_side, to_side)) = chosen.get(at) else {
            continue;
        };
        let (Some(f), Some(t)) = (boxes.get(link.from), boxes.get(link.to)) else {
            continue;
        };
        let across = |side: Side, geo: &Geo| {
            if side.vertical() {
                geo.mid_x()
            } else {
                geo.y + geo.h / 2.0
            }
        };
        groups
            .entry((link.from, from_side))
            .or_default()
            .push(Token {
                leaving: Some(at),
                entering: Vec::new(),
                others: vec![across(from_side, t)],
            });
        let tokens = groups.entry((link.to, to_side)).or_default();
        let other = across(to_side, f);
        match tokens.iter_mut().find(|token| token.leaving.is_none()) {
            Some(token) => {
                token.entering.push(at);
                token.others.push(other);
            }
            None => tokens.push(Token {
                leaving: None,
                entering: vec![at],
                others: vec![other],
            }),
        }
    }
    let mut points = BTreeMap::new();
    for ((item, side), mut tokens) in groups {
        let Some(geo) = boxes.get(item) else {
            continue;
        };
        tokens.sort_by(|a, b| {
            a.key()
                .total_cmp(&b.key())
                .then_with(|| a.leaving.is_none().cmp(&b.leaving.is_none()))
                .then_with(|| a.first().cmp(&b.first()))
        });
        let (start, length) = if side.vertical() {
            (geo.x, geo.w)
        } else {
            (geo.y, geo.h)
        };
        let (lo, span) = (start + INSET, length - 2.0 * INSET);
        let total = num(tokens.len() + 1);
        for (rank, token) in tokens.iter().enumerate() {
            let along = (lo + span * num(rank + 1) / total).round();
            let point = match side {
                Side::Top => (along, geo.y),
                Side::Bottom => (along, geo.y + geo.h),
                Side::Left => (geo.x, along),
                Side::Right => (geo.x + geo.w, along),
            };
            if let Some(at) = token.leaving {
                points.insert((at, false), point);
            }
            for at in &token.entering {
                points.insert((*at, true), point);
            }
        }
    }
    points
}

/// The title text of every open boundary as an obstacle for the arrows that do not end on it: the
/// text, inflated by `MARGIN` on the top and the sides and not at the bottom, where the ports of the
/// first row stand.
fn title_veils(tree: &Tree, boxes: &[Geo], intrinsic: &[Intrinsic]) -> Vec<Veil> {
    (0..tree.items.len())
        .filter(|at| tree.is_open_container(*at))
        .filter_map(|at| {
            let (geo, own) = (boxes.get(at)?, intrinsic.get(at)?);
            let left = geo.x + TITLE_PAD_X;
            let top = geo.y + TITLE_PAD_Y;
            let wide = text::widest(&own.lines, TITLE_FONT, true).ceil();
            Some(Veil {
                rect: Rect {
                    l: left - MARGIN,
                    t: top - MARGIN,
                    r: left + wide + MARGIN,
                    b: top + TITLE_LINE * num(own.lines.len()),
                },
                owner: at,
            })
        })
        .collect()
}

/// The point `MARGIN` px out of a port, through `side`.
fn stub(port: (f64, f64), side: Side) -> (f64, f64) {
    match side {
        Side::Top => (port.0, port.1 - MARGIN),
        Side::Bottom => (port.0, port.1 + MARGIN),
        Side::Left => (port.0 - MARGIN, port.1),
        Side::Right => (port.0 + MARGIN, port.1),
    }
}

/// Routes every link.
pub fn route(
    tree: &Tree,
    links: &[Link],
    placed: &Placed,
    intrinsic: &[Intrinsic],
) -> Vec<DrawnEdge> {
    let boxes = &placed.geo;
    let chosen: Vec<(Side, Side)> = links.iter().map(|link| sides(tree, boxes, link)).collect();
    let points = ports(boxes, links, &chosen);
    let mut stubs: Vec<((f64, f64), (f64, f64))> = Vec::new();
    for (at, (from_side, to_side)) in chosen.iter().enumerate() {
        let (Some(a), Some(b)) = (points.get(&(at, false)), points.get(&(at, true))) else {
            stubs.push(((0.0, 0.0), (0.0, 0.0)));
            continue;
        };
        stubs.push((stub(*a, *from_side), stub(*b, *to_side)));
    }
    let obstacles: Vec<Rect> = leaves(tree)
        .filter_map(|at| boxes.get(at))
        .map(|g| Rect {
            l: g.x - MARGIN,
            t: g.y - MARGIN,
            r: g.x + g.w + MARGIN,
            b: g.y + g.h + MARGIN,
        })
        .collect();
    let veils = title_veils(tree, boxes, intrinsic);
    let extra_x: Vec<f64> = stubs.iter().flat_map(|s| [s.0.0, s.1.0]).collect();
    let extra_y: Vec<f64> = stubs.iter().flat_map(|s| [s.0.1, s.1.1]).collect();
    let bounds = (
        MARGIN,
        MARGIN,
        placed.width - MARGIN,
        placed.height - MARGIN,
    );
    let mut grid = Grid::new(&obstacles, &veils, &extra_x, &extra_y, bounds);
    if links.len() > BIG_DRAWING {
        grid.hurry();
    }
    let mut order: Vec<usize> = (0..links.len()).collect();
    order.sort_by(|a, b| {
        let key = |at: usize| links.get(at).map(|l| (tree.id(l.to), tree.id(l.from), at));
        key(*a).cmp(&key(*b))
    });
    let mut paths: Vec<Vec<(f64, f64)>> = vec![Vec::new(); links.len()];
    for at in order {
        let (Some(link), Some(&(sa, sb)), Some(&(from_side, to_side))) =
            (links.get(at), stubs.get(at), chosen.get(at))
        else {
            continue;
        };
        let (Some(&a), Some(&b)) = (points.get(&(at, false)), points.get(&(at, true))) else {
            continue;
        };
        grid.ends(link.from, link.to);
        let try_route = |grid: &mut Grid| {
            grid.route(
                sa,
                from_side.outward(),
                sb,
                to_side.outward().opposite(),
                link.to,
            )
        };
        let mut found = try_route(&mut grid);
        if found.is_none() {
            // why: an arrow with no way round the titles may cross one; a title is not a node.
            grid.titles_off(true);
            found = try_route(&mut grid);
            grid.titles_off(false);
        }
        let middle = found.unwrap_or_else(|| vec![sa, (sa.0, sb.1), sb]);
        let mut path = vec![a];
        path.extend(middle);
        path.push(b);
        if let Some(slot) = paths.get_mut(at) {
            *slot = simplify(path);
        }
    }
    nudge(links, &veils, &mut paths);
    let mut taken: Vec<Rect> = Vec::new();
    let mut drawn = Vec::with_capacity(links.len());
    for (link, path) in links.iter().zip(paths) {
        drawn.push(edge(tree, link, &path, &obstacles, &mut taken));
    }
    drawn
}

/// The path without repeated points and without the points in the middle of a straight run.
fn simplify(path: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    let mut kept: Vec<(f64, f64)> = Vec::new();
    for point in path {
        if kept.last() != Some(&point) {
            kept.push(point);
        }
    }
    let mut out: Vec<(f64, f64)> = Vec::new();
    for point in kept {
        while let [.., a, b] = out.as_slice() {
            let same = |p: f64, q: f64| (p - q).abs() < 0.01;
            let straight =
                (same(a.0, b.0) && same(b.0, point.0)) || (same(a.1, b.1) && same(b.1, point.1));
            if !straight {
                break;
            }
            out.pop();
        }
        out.push(point);
    }
    out
}

/// A segment of a path that may move sideways: its arrow, its index, whether it runs across, the
/// line it is on and the stretch it covers.
struct Run {
    arrow: usize,
    at: usize,
    across: bool,
    line: f64,
    from: f64,
    to: f64,
}

/// Spreads the segments that lie on one line and overlap, when their arrows go to different
/// targets, into lanes. The first and the last segment of an arrow stay on their ports.
fn nudge(links: &[Link], veils: &[Veil], paths: &mut [Vec<(f64, f64)>]) {
    let mut groups: BTreeMap<(bool, String), Vec<Run>> = BTreeMap::new();
    for (arrow, path) in paths.iter().enumerate() {
        for (at, pair) in path.windows(2).enumerate() {
            let last = path.len().saturating_sub(2);
            let (Some(a), Some(b)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            if at == 0 || at >= last {
                continue;
            }
            let across = (a.1 - b.1).abs() < 0.01;
            let (line, from, to) = if across {
                (a.1, a.0.min(b.0), a.0.max(b.0))
            } else {
                (a.0, a.1.min(b.1), a.1.max(b.1))
            };
            groups
                .entry((across, format!("{line:.1}")))
                .or_default()
                .push(Run {
                    arrow,
                    at,
                    across,
                    line,
                    from,
                    to,
                });
        }
    }
    let mut shifts: Vec<(usize, usize, bool, f64)> = Vec::new();
    for runs in groups.values_mut() {
        runs.sort_by(|a, b| {
            a.from
                .total_cmp(&b.from)
                .then_with(|| a.to.total_cmp(&b.to))
                .then_with(|| a.arrow.cmp(&b.arrow))
        });
        let mut cluster: Vec<&Run> = Vec::new();
        let mut reach = f64::NEG_INFINITY;
        for run in runs.iter() {
            if !cluster.is_empty() && run.from >= reach - 0.01 {
                lanes(links, &cluster, &mut shifts);
                cluster.clear();
                reach = f64::NEG_INFINITY;
            }
            reach = reach.max(run.to);
            cluster.push(run);
        }
        lanes(links, &cluster, &mut shifts);
    }
    for (arrow, at, across, by) in shifts {
        let Some(path) = paths.get_mut(arrow) else {
            continue;
        };
        if sweeps_title(links.get(arrow), veils, path, (at, across, by)) {
            continue;
        }
        for point in path.iter_mut().skip(at).take(2) {
            if across {
                point.1 += by;
            } else {
                point.0 += by;
            }
        }
    }
}

/// Whether moving the run that starts at point `at` of `path` sideways by `by` would sweep over the
/// title of a boundary the arrow does not end on.
fn sweeps_title(
    link: Option<&Link>,
    veils: &[Veil],
    path: &[(f64, f64)],
    (at, across, by): (usize, bool, f64),
) -> bool {
    let (Some(link), Some(a), Some(b)) = (link, path.get(at), path.get(at + 1)) else {
        return false;
    };
    let (x0, x1, y0, y1) = if across {
        (
            a.0.min(b.0),
            a.0.max(b.0),
            a.1.min(a.1 + by),
            a.1.max(a.1 + by),
        )
    } else {
        (
            a.0.min(a.0 + by),
            a.0.max(a.0 + by),
            a.1.min(b.1),
            a.1.max(b.1),
        )
    };
    veils.iter().any(|veil| {
        let r = veil.rect;
        veil.owner != link.from
            && veil.owner != link.to
            && x0 < r.r - 0.01
            && x1 > r.l + 0.01
            && y0 < r.b - 0.01
            && y1 > r.t + 0.01
    })
}

/// Gives each target in a cluster of overlapping runs its own lane.
fn lanes(links: &[Link], cluster: &[&Run], shifts: &mut Vec<(usize, usize, bool, f64)>) {
    let targets: BTreeSet<usize> = cluster
        .iter()
        .filter_map(|run| links.get(run.arrow).map(|link| link.to))
        .collect();
    if targets.len() < 2 {
        return;
    }
    let step = LANE.min(LANES_SPAN / num(targets.len() - 1));
    for run in cluster {
        let Some(link) = links.get(run.arrow) else {
            continue;
        };
        let rank = targets.iter().position(|t| *t == link.to).unwrap_or(0);
        let by = (num(rank) - num(targets.len() - 1) / 2.0) * step;
        // why: a lane at the line itself is the middle one, so it is left alone.
        if by.abs() > 0.01 && run.line.is_finite() {
            shifts.push((run.arrow, run.at, run.across, by));
        }
    }
}

fn edge(
    tree: &Tree,
    link: &Link,
    path: &[(f64, f64)],
    obstacles: &[Rect],
    taken: &mut Vec<Rect>,
) -> DrawnEdge {
    let (x, y) = label_point(path, obstacles, link.count, taken);
    DrawnEdge {
        from: tree.id(link.from).to_owned(),
        to: tree.id(link.to).to_owned(),
        kind: link.kind.map(|kind| kind_name(kind).to_owned()),
        status: link.status.clone(),
        count: link.count,
        d: rounded(path),
        points: path
            .iter()
            .map(|(x, y)| Point {
                x: round1(*x),
                y: round1(*y),
            })
            .collect(),
        label: Point {
            x: round1(x),
            y: round1(y),
        },
        stroke_width: stroke(link),
    }
}

fn length(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).abs() + (a.1 - b.1).abs()
}

/// Where the label goes: half way along the path, or the nearest point to it along the path that is
/// not inside an inflated obstacle, since a lane can leave a run closer to a box than the label is
/// wide. A label that shows a count also keeps off the counts of the arrows before it, within
/// `LABEL_ROOM` of the middle, so the counts on a shared corridor do not pile up.
fn label_point(
    path: &[(f64, f64)],
    obstacles: &[Rect],
    count: usize,
    taken: &mut Vec<Rect>,
) -> (f64, f64) {
    let total: f64 = path
        .windows(2)
        .filter_map(|p| Some(length(*p.first()?, *p.get(1)?)))
        .sum();
    let free = |at: (f64, f64)| {
        !obstacles.iter().any(|o| {
            at.0 > o.l + 0.01 && at.0 < o.r - 0.01 && at.1 > o.t + 0.01 && at.1 < o.b - 0.01
        })
    };
    let half = total / 2.0;
    let shown = count > 1;
    let digits = num(count.to_string().len());
    let (rx, ry) = (
        LABEL_GLYPH * digits / 2.0 + LABEL_AIR,
        LABEL_HEIGHT / 2.0 + LABEL_AIR,
    );
    let steps = || {
        std::iter::successors(Some(0.0), |away| Some(away + LABEL_STEP))
            .take_while(|away| *away <= half)
    };
    let clear = |at: (f64, f64), taken: &[Rect]| {
        !taken
            .iter()
            .any(|o| at.0 + rx > o.l && at.0 - rx < o.r && at.1 + ry > o.t && at.1 - ry < o.b)
    };
    let apart = shown.then(|| {
        steps()
            .take_while(|away| *away <= LABEL_ROOM)
            .flat_map(|away| [1.0, -1.0].map(|sign| along(path, half + sign * away)))
            .find(|at| free(*at) && clear(*at, taken))
    });
    let found = apart.flatten().or_else(|| {
        steps()
            .flat_map(|away| [1.0, -1.0].map(|sign| along(path, half + sign * away)))
            .find(|at| free(*at))
    });
    let at = found.unwrap_or_else(|| halfway(path));
    if shown {
        taken.push(Rect {
            l: at.0 - rx,
            t: at.1 - ry,
            r: at.0 + rx,
            b: at.1 + ry,
        });
    }
    at
}

/// The point `distance` along the path.
fn along(path: &[(f64, f64)], distance: f64) -> (f64, f64) {
    let mut left = distance;
    for pair in path.windows(2) {
        if let [a, b] = pair {
            let long = length(*a, *b);
            if left <= long && long > 0.0 {
                let t = left / long;
                return (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            }
            left -= long;
        }
    }
    path.last().copied().unwrap_or((0.0, 0.0))
}

/// The point half way along the path.
fn halfway(path: &[(f64, f64)]) -> (f64, f64) {
    let total: f64 = path
        .windows(2)
        .filter_map(|p| Some(length(*p.first()?, *p.get(1)?)))
        .sum();
    let mut left = total / 2.0;
    for pair in path.windows(2) {
        if let [a, b] = pair {
            let long = length(*a, *b);
            if left <= long && long > 0.0 {
                let t = left / long;
                return (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            }
            left -= long;
        }
    }
    path.first().copied().unwrap_or((0.0, 0.0))
}

/// The path as SVG: straight lines, and a small quadratic curve at each corner.
fn rounded(path: &[(f64, f64)]) -> String {
    let Some(first) = path.first() else {
        return String::new();
    };
    let mut d = format!("M {} {}", fixed(first.0), fixed(first.1));
    for (at, corner) in path.iter().enumerate().skip(1) {
        let Some(next) = path.get(at + 1) else {
            let _ = write!(d, " L {} {}", fixed(corner.0), fixed(corner.1));
            break;
        };
        let Some(before) = path.get(at - 1) else {
            break;
        };
        let radius = CORNER
            .min(length(*before, *corner) / 2.0)
            .min(length(*corner, *next) / 2.0);
        let unit = |a: (f64, f64), b: (f64, f64)| {
            let long = length(a, b).max(1e-9);
            ((b.0 - a.0) / long, (b.1 - a.1) / long)
        };
        let (ix, iy) = unit(*before, *corner);
        let (ox, oy) = unit(*corner, *next);
        let _ = write!(
            d,
            " L {} {} Q {} {} {} {}",
            fixed(corner.0 - ix * radius),
            fixed(corner.1 - iy * radius),
            fixed(corner.0),
            fixed(corner.1),
            fixed(corner.0 + ox * radius),
            fixed(corner.1 + oy * radius)
        );
    }
    d
}

/// The stroke width of an arrow: thin for test and type kinds, growing with the log of the count.
fn stroke(link: &Link) -> f64 {
    let base = if link
        .kind
        .is_some_and(|kind| kind.is_test() || kind.is_type())
    {
        THIN_WIDTH
    } else {
        BASE_WIDTH
    };
    let growth = if link.count > 1 {
        (num(link.count).ln() * 0.7).min(MAX_GROWTH)
    } else {
        0.0
    };
    round1(base + growth)
}
