//! An orthogonal router over a visibility grid: A* on the grid lines through the sides of the
//! obstacles and the ports, paying for length and for bends, and cheaper along a segment that an
//! arrow to the same target already uses.

#![expect(
    clippy::indexing_slicing,
    reason = "indices are grid points and states numbered from the grid's own lines"
)]

use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;

/// Cost of one bend, in px of length.
const BEND: f64 = 40.0;
/// Cost of crossing an arrow to another target, in px of length.
const CROSSING: f64 = 60.0;
/// What a px costs along a segment an arrow to the same target already uses.
const SAME_TARGET: f64 = 0.3;
/// What a px costs along a segment an arrow to another target already uses.
const OTHER_TARGET: f64 = 1.3;
/// Gaps between grid lines wider than this get a line in the middle.
const MIDLINE_GAP: f64 = 24.0;
/// Two coordinates closer than this are one grid line.
const EPS: f64 = 0.01;

/// What a px left is guessed to cost when the search hurries: twice the usual rate.
const HURRIED_RATE: f64 = 2.0;
/// How many states a hurried search settles before it gives up; the arrow then takes a plain
/// two-bend path.
const HURRIED_LIMIT: usize = 10_000;

/// A direction on the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// Towards larger x.
    East,
    /// Towards smaller x.
    West,
    /// Towards larger y.
    South,
    /// Towards smaller y.
    North,
}

impl Dir {
    const ALL: [Self; 4] = [Self::East, Self::West, Self::South, Self::North];

    const fn index(self) -> usize {
        match self {
            Self::East => 0,
            Self::West => 1,
            Self::South => 2,
            Self::North => 3,
        }
    }

    /// The direction the other way.
    pub const fn opposite(self) -> Self {
        match self {
            Self::East => Self::West,
            Self::West => Self::East,
            Self::South => Self::North,
            Self::North => Self::South,
        }
    }

    const fn horizontal(self) -> bool {
        matches!(self, Self::East | Self::West)
    }
}

/// A rectangle an arrow may not enter.
#[derive(Debug, Clone, Copy)]
pub struct Rect {
    /// Left.
    pub l: f64,
    /// Top.
    pub t: f64,
    /// Right.
    pub r: f64,
    /// Bottom.
    pub b: f64,
}

/// A rectangle only some arrows may not enter: the title text of a boundary, which the arrows that
/// end on that boundary may cross.
#[derive(Debug, Clone, Copy)]
pub struct Veil {
    /// The rectangle.
    pub rect: Rect,
    /// The item it belongs to.
    pub owner: usize,
}

/// Who a blocked stretch of a segment is blocked for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Veiled {
    #[default]
    Open,
    /// The title of this item: its own arrows may pass.
    Of(usize),
    /// Two titles at once: nobody may pass.
    All,
}

impl Veiled {
    const fn add(self, owner: usize) -> Self {
        match self {
            Self::Open => Self::Of(owner),
            Self::Of(same) if same == owner => self,
            _ => Self::All,
        }
    }

    const fn stops(self, ends: (usize, usize)) -> bool {
        match self {
            Self::Open => false,
            Self::Of(owner) => owner != ends.0 && owner != ends.1,
            Self::All => true,
        }
    }
}

/// The grid and what has been routed on it.
pub struct Grid {
    xs: Vec<f64>,
    ys: Vec<f64>,
    /// Whether the segment from a point to the next one east is blocked.
    east_blocked: Vec<bool>,
    /// Whether the segment from a point to the next one south is blocked.
    south_blocked: Vec<bool>,
    /// Like `east_blocked`, for the titles.
    east_veiled: Vec<Veiled>,
    /// Like `south_blocked`, for the titles.
    south_veiled: Vec<Veiled>,
    /// The ends of the arrow being routed: it may cross the titles of these.
    ends: (usize, usize),
    /// Whether the titles are not obstacles at all, for the last try of an arrow that has no route.
    off: bool,
    /// The targets of the arrows routed along a segment, by its first point and direction.
    used: Vec<Vec<usize>>,
    /// The targets of the arrows that run straight through a point, by the point and whether the run
    /// is horizontal.
    through: Vec<Vec<usize>>,
    /// The search tables of the last route, kept so the next one only clears what it touched.
    scratch: Scratch,
    /// What a px of distance left is guessed to cost: the cheapest rate, which keeps the search
    /// exact, or a higher one, which makes it fast and leaves the route off the best.
    rate: f64,
    /// How many states one search may settle before it gives up.
    limit: usize,
}

/// The tables of one search.
#[derive(Default)]
struct Scratch {
    best: Vec<f64>,
    from: Vec<usize>,
    touched: Vec<usize>,
}

/// Where the targets of a segment or run are kept: two slots a point, one per orientation.
const fn slot(point: usize, horizontal: bool) -> usize {
    point * 2 + if horizontal { 1 } else { 0 }
}

/// Sorted, with values closer than `EPS` merged.
fn lines(mut values: Vec<f64>) -> Vec<f64> {
    values.sort_by(f64::total_cmp);
    let mut merged: Vec<f64> = Vec::new();
    for value in values {
        if merged.last().is_none_or(|last| value - last > EPS) {
            merged.push(value);
        }
    }
    let mut mids = Vec::new();
    for pair in merged.windows(2) {
        if let [a, b] = pair
            && b - a >= MIDLINE_GAP
        {
            mids.push(((a + b) / 2.0).round());
        }
    }
    merged.extend(mids);
    merged.sort_by(f64::total_cmp);
    merged.dedup_by(|a, b| (*a - *b).abs() <= EPS);
    merged
}

fn find(values: &[f64], value: f64) -> Option<usize> {
    values.iter().position(|v| (v - value).abs() <= EPS)
}

impl Grid {
    /// A grid through the sides of `obstacles`, the extra lines and the `bounds` (left, top, right,
    /// bottom).
    pub fn new(
        obstacles: &[Rect],
        veils: &[Veil],
        extra_x: &[f64],
        extra_y: &[f64],
        bounds: (f64, f64, f64, f64),
    ) -> Self {
        let mut xs = vec![bounds.0, bounds.2];
        let mut ys = vec![bounds.1, bounds.3];
        xs.extend_from_slice(extra_x);
        ys.extend_from_slice(extra_y);
        for o in obstacles.iter().chain(veils.iter().map(|veil| &veil.rect)) {
            xs.extend([o.l, o.r]);
            ys.extend([o.t, o.b]);
        }
        let xs = lines(xs);
        let ys = lines(ys);
        let count = xs.len() * ys.len();
        let mut grid = Self {
            xs,
            ys,
            east_blocked: vec![false; count],
            south_blocked: vec![false; count],
            east_veiled: vec![Veiled::Open; count],
            south_veiled: vec![Veiled::Open; count],
            ends: (usize::MAX, usize::MAX),
            off: false,
            used: vec![Vec::new(); count * 2],
            through: vec![Vec::new(); count * 2],
            scratch: Scratch {
                best: vec![f64::INFINITY; count * 4 + 1],
                from: vec![usize::MAX; count * 4 + 1],
                touched: Vec::new(),
            },
            rate: SAME_TARGET,
            limit: usize::MAX,
        };
        for o in obstacles {
            grid.block(o, None);
        }
        for veil in veils {
            grid.block(&veil.rect, Some(veil.owner));
        }
        grid
    }

    /// Sets the ends of the arrow routed next: it may cross the titles of these two items.
    pub const fn ends(&mut self, from: usize, to: usize) {
        self.ends = (from, to);
    }

    /// Whether the titles are no obstacles at all, for the last try of an arrow with no route.
    pub const fn titles_off(&mut self, off: bool) {
        self.off = off;
    }

    /// Searches for a good route, not the best, for big drawings: the guess of what is left is
    /// [`HURRIED_RATE`] a px, so the search runs towards the end instead of filling the grid, and a
    /// search that settles [`HURRIED_LIMIT`] states without arriving gives up.
    pub const fn hurry(&mut self) {
        self.rate = HURRIED_RATE;
        self.limit = HURRIED_LIMIT;
    }

    fn block(&mut self, o: &Rect, owner: Option<usize>) {
        let nx = self.xs.len();
        let (Some(x0), Some(x1), Some(y0), Some(y1)) = (
            find(&self.xs, o.l),
            find(&self.xs, o.r),
            find(&self.ys, o.t),
            find(&self.ys, o.b),
        ) else {
            return;
        };
        for j in y0 + 1..y1 {
            for i in x0..x1 {
                match owner {
                    None => {
                        if let Some(cell) = self.east_blocked.get_mut(j * nx + i) {
                            *cell = true;
                        }
                    }
                    Some(owner) => {
                        if let Some(cell) = self.east_veiled.get_mut(j * nx + i) {
                            *cell = cell.add(owner);
                        }
                    }
                }
            }
        }
        for j in y0..y1 {
            for i in x0 + 1..x1 {
                match owner {
                    None => {
                        if let Some(cell) = self.south_blocked.get_mut(j * nx + i) {
                            *cell = true;
                        }
                    }
                    Some(owner) => {
                        if let Some(cell) = self.south_veiled.get_mut(j * nx + i) {
                            *cell = cell.add(owner);
                        }
                    }
                }
            }
        }
    }

    /// The neighbour of the point `(i, j)` in a direction, with the key of the segment between.
    fn step(&self, i: usize, j: usize, dir: Dir) -> Option<(usize, usize, (usize, bool))> {
        let nx = self.xs.len();
        let (ni, nj) = match dir {
            Dir::East => (i + 1, j),
            Dir::West => (i.checked_sub(1)?, j),
            Dir::South => (i, j + 1),
            Dir::North => (i, j.checked_sub(1)?),
        };
        if ni >= nx || nj >= self.ys.len() {
            return None;
        }
        let first = match dir {
            Dir::East | Dir::South => j * nx + i,
            Dir::West | Dir::North => nj * nx + ni,
        };
        let (blocked, veiled) = if dir.horizontal() {
            (self.east_blocked.get(first), self.east_veiled.get(first))
        } else {
            (self.south_blocked.get(first), self.south_veiled.get(first))
        };
        if blocked.copied().unwrap_or(true) {
            return None;
        }
        if !self.off && veiled.is_some_and(|veiled| veiled.stops(self.ends)) {
            return None;
        }
        Some((ni, nj, (first, dir.horizontal())))
    }

    /// What it costs to run straight through a point where an arrow to another target runs across.
    fn crossing(&self, point: usize, dir: Dir, target: usize) -> f64 {
        let across = &self.through[slot(point, !dir.horizontal())];
        if across.iter().any(|other| *other != target) {
            CROSSING
        } else {
            0.0
        }
    }

    /// What a px costs along a segment for an arrow to `target`.
    fn factor(&self, key: (usize, bool), target: usize) -> f64 {
        let targets = &self.used[slot(key.0, key.1)];
        if targets.is_empty() {
            1.0
        } else if targets.contains(&target) {
            SAME_TARGET
        } else {
            OTHER_TARGET
        }
    }

    /// The cheapest path from `start`, leaving in `heading`, to `end`, arriving in `arriving`, for
    /// an arrow to `target`; the grid points on the way. The path is remembered for the arrows that
    /// follow.
    pub fn route(
        &mut self,
        start: (f64, f64),
        heading: Dir,
        end: (f64, f64),
        arriving: Dir,
        target: usize,
    ) -> Option<Vec<(f64, f64)>> {
        let nx = self.xs.len();
        let (si, sj) = (find(&self.xs, start.0)?, find(&self.ys, start.1)?);
        let (ei, ej) = (find(&self.xs, end.0)?, find(&self.ys, end.1)?);
        let states = nx * self.ys.len() * 4;
        let terminal = states;
        let Scratch {
            mut best,
            mut from,
            mut touched,
        } = std::mem::take(&mut self.scratch);
        for state in std::mem::take(&mut touched) {
            best[state] = f64::INFINITY;
            from[state] = usize::MAX;
        }
        let index = |i: usize, j: usize, dir: Dir| (j * nx + i) * 4 + dir.index();
        let mut heap = BinaryHeap::new();
        let first = index(si, sj, heading);
        best[first] = 0.0;
        touched.push(first);
        heap.push(Reverse(Entry {
            f: self.guess(si, sj, ei, ej),
            g: 0.0,
            state: first,
        }));
        let mut settled = 0_usize;
        while let Some(Reverse(entry)) = heap.pop() {
            if entry.g > best[entry.state] {
                continue;
            }
            settled += 1;
            if settled > self.limit {
                break;
            }
            if entry.state == terminal {
                let path = self.finish(&from, terminal, target);
                self.scratch = Scratch {
                    best,
                    from,
                    touched,
                };
                return Some(path);
            }
            let (point, dir) = (entry.state / 4, Dir::ALL[entry.state % 4]);
            let (i, j) = (point % nx, point / nx);
            if (i, j) == (ei, ej) {
                let extra = if dir == arriving { 0.0 } else { BEND };
                let total = entry.g + extra;
                if total < best[terminal] {
                    touched.push(terminal);
                    best[terminal] = total;
                    from[terminal] = entry.state;
                    heap.push(Reverse(Entry {
                        f: total,
                        g: total,
                        state: terminal,
                    }));
                }
            }
            for next in Dir::ALL {
                if next == dir.opposite() {
                    continue;
                }
                let Some((ni, nj, key)) = self.step(i, j, next) else {
                    continue;
                };
                let length = (self.xs[ni] - self.xs[i]).abs() + (self.ys[nj] - self.ys[j]).abs();
                let bend = if next == dir {
                    self.crossing(point, dir, target)
                } else {
                    BEND
                };
                let g = entry.g + length * self.factor(key, target) + bend;
                let state = index(ni, nj, next);
                if g < best[state] {
                    touched.push(state);
                    best[state] = g;
                    from[state] = entry.state;
                    heap.push(Reverse(Entry {
                        f: g + self.guess(ni, nj, ei, ej),
                        g,
                        state,
                    }));
                }
            }
        }
        self.scratch = Scratch {
            best,
            from,
            touched,
        };
        None
    }

    /// The least cost still ahead: the distance over the cheapest rate.
    fn guess(&self, i: usize, j: usize, ei: usize, ej: usize) -> f64 {
        ((self.xs[i] - self.xs[ei]).abs() + (self.ys[j] - self.ys[ej]).abs()) * self.rate
    }

    /// The grid points of the path that ends in `terminal`, and the segments it uses.
    fn finish(&mut self, from: &[usize], terminal: usize, target: usize) -> Vec<(f64, f64)> {
        let nx = self.xs.len();
        let mut states = Vec::new();
        let mut at = from[terminal];
        while at != usize::MAX {
            states.push(at);
            at = from[at];
        }
        states.reverse();
        let points: Vec<(usize, usize)> = states
            .iter()
            .map(|state| ((state / 4) % nx, (state / 4) / nx))
            .collect();
        for (pair, state) in points.windows(2).zip(states.iter().skip(1)) {
            if let [(i, j), _] = pair
                && let Some((_, _, key)) = self.step(*i, *j, Dir::ALL[state % 4])
            {
                let targets = &mut self.used[slot(key.0, key.1)];
                if !targets.contains(&target) {
                    targets.push(target);
                }
            }
        }
        for (at, pair) in states.windows(2).enumerate() {
            if let [now, next] = pair
                && now % 4 == next % 4
                && at > 0
            {
                let targets = &mut self.through[slot(now / 4, Dir::ALL[now % 4].horizontal())];
                if !targets.contains(&target) {
                    targets.push(target);
                }
            }
        }
        points
            .into_iter()
            .map(|(i, j)| (self.xs[i], self.ys[j]))
            .collect()
    }
}

/// A queue entry, ordered by estimated cost and then by state, so ties break the same way.
#[derive(Debug, PartialEq)]
struct Entry {
    f: f64,
    g: f64,
    state: usize,
}

impl Eq for Entry {}

impl PartialOrd for Entry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Entry {
    fn cmp(&self, other: &Self) -> Ordering {
        self.f
            .total_cmp(&other.f)
            .then_with(|| self.state.cmp(&other.state))
    }
}
