//! Bands: which items of a level come before which. At the top level a band is a horizontal layer;
//! inside a boundary the groups are read in order and wrapped into rows.

use std::collections::{BTreeMap, BTreeSet};

use super::links::Link;
use super::tree::Tree;

/// How many unconstrained children a boundary holds before it lays them out as a grid.
const GRID_LIMIT: usize = 4;

/// The order of the children of one level.
#[derive(Debug, Default, Clone)]
pub struct Level {
    /// Children grouped by rank, the groups in rank order and each group in drawing order. At the
    /// top level a group is a band.
    pub groups: Vec<Vec<usize>>,
    /// Whether the children are laid out as a grid: many of them and no edge among them.
    pub grid: bool,
}

impl Level {
    /// Every child, in reading order.
    pub fn sequence(&self) -> Vec<usize> {
        self.groups.iter().flatten().copied().collect()
    }
}

/// The levels: the top level (`None`) and every open boundary.
#[derive(Debug, Default)]
pub struct Levels {
    /// By level.
    pub levels: BTreeMap<Option<usize>, Level>,
}

/// A constraint between two children of a level: the first comes before the second.
type Pair = (usize, usize);

impl Levels {
    /// Ranks the children of every level, `chains` being the `%% order` chains as boundary ids.
    pub fn new(tree: &Tree, links: &[Link], chains: &[&[String]]) -> Self {
        let mut levels = Self::default();
        let mut keys: Vec<Option<usize>> = vec![None];
        keys.extend(
            (0..tree.items.len())
                .filter(|at| tree.is_open_container(*at))
                .map(Some),
        );
        for key in keys {
            let children: Vec<usize> = key.map_or_else(
                || tree.roots.clone(),
                |at| {
                    tree.items
                        .get(at)
                        .map(|item| item.children.clone())
                        .unwrap_or_default()
                },
            );
            let hard = hard_pairs(tree, key, chains);
            let soft = soft_pairs(tree, key, links);
            levels
                .levels
                .insert(key, arrange(&children, &hard, &soft, key.is_some()));
        }
        levels
    }
}

/// The `%% order` constraints at a level: of two listed boundaries in different children, the
/// earlier one's child comes before the later one's.
fn hard_pairs(tree: &Tree, level: Option<usize>, chains: &[&[String]]) -> BTreeSet<Pair> {
    let mut pairs = BTreeSet::new();
    for chain in chains {
        let mapped: Vec<usize> = chain
            .iter()
            .filter_map(|id| tree.index.get(id))
            .filter_map(|at| tree.under(*at, level))
            .collect();
        for window in mapped.windows(2) {
            if let [first, second] = window
                && first != second
            {
                pairs.insert((*first, *second));
            }
        }
    }
    pairs
}

/// The declared edges between two different children of a level.
fn soft_pairs(tree: &Tree, level: Option<usize>, links: &[Link]) -> BTreeSet<Pair> {
    links
        .iter()
        .filter_map(|link| {
            let from = tree.under(link.from, level)?;
            let to = tree.under(link.to, level)?;
            (from != to).then_some((from, to))
        })
        .collect()
}

/// Groups the children by rank: the longest path over the constraints that do not close a cycle,
/// hard ones first, each set in id order. A child nothing constrains has rank 0, but a boundary
/// whose children none of the edges touch lays them out as a grid.
fn arrange(
    children: &[usize],
    hard: &BTreeSet<Pair>,
    soft: &BTreeSet<Pair>,
    nested: bool,
) -> Level {
    let mut before: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut after: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (first, second) in hard.iter().chain(soft.iter()) {
        if reaches(&after, *second, *first) {
            continue;
        }
        before.entry(*second).or_default().push(*first);
        after.entry(*first).or_default().push(*second);
    }
    let constrained = children
        .iter()
        .any(|child| before.contains_key(child) || after.contains_key(child));
    if nested && !constrained && children.len() > GRID_LIMIT {
        return Level {
            groups: vec![children.to_vec()],
            grid: true,
        };
    }
    let mut ranks: BTreeMap<usize, usize> = BTreeMap::new();
    for child in children {
        let at = depth_of(&before, *child, &mut ranks);
        ranks.insert(*child, at);
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for child in children {
        let at = ranks.get(child).copied().unwrap_or(0);
        groups.entry(at).or_default().push(*child);
    }
    Level {
        groups: groups.into_values().collect(),
        grid: false,
    }
}

/// Whether `to` can be reached from `from` along `after`.
fn reaches(after: &BTreeMap<usize, Vec<usize>>, from: usize, to: usize) -> bool {
    let mut seen = BTreeSet::new();
    let mut open = vec![from];
    while let Some(at) = open.pop() {
        if at == to {
            return true;
        }
        if seen.insert(at) {
            open.extend(after.get(&at).into_iter().flatten().copied());
        }
    }
    false
}

/// The longest chain of predecessors of `child`. The constraints are acyclic.
fn depth_of(
    before: &BTreeMap<usize, Vec<usize>>,
    child: usize,
    known: &mut BTreeMap<usize, usize>,
) -> usize {
    if let Some(at) = known.get(&child) {
        return *at;
    }
    let at = before
        .get(&child)
        .into_iter()
        .flatten()
        .map(|parent| depth_of(before, *parent, known) + 1)
        .max()
        .unwrap_or(0);
    known.insert(child, at);
    at
}
