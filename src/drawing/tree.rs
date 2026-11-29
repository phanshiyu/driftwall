//! The boundaries and nodes of a contract as one tree, in an arena, with every list sorted by id.

use std::collections::{BTreeMap, BTreeSet};

use crate::contract::Contract;

/// What an item of the tree is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A node of the contract.
    Node,
    /// A boundary (`subgraph`).
    Container,
}

/// A node or a boundary.
#[derive(Debug)]
pub struct Item {
    /// The id as the contract writes it.
    pub id: String,
    /// Node or boundary.
    pub kind: Kind,
    /// The boundary around it.
    pub parent: Option<usize>,
    /// What it holds, sorted by id.
    pub children: Vec<usize>,
    /// The label as written, the id when there is none.
    pub label: String,
    /// 1 at the top level.
    pub depth: u32,
    /// Whether it is a boundary drawn as one box, its contents hidden.
    pub collapsed: bool,
}

/// All items of a contract.
#[derive(Debug, Default)]
pub struct Tree {
    /// The arena. An item's position is its index everywhere else.
    pub items: Vec<Item>,
    /// Index by id.
    pub index: BTreeMap<String, usize>,
    /// The items with no boundary around them, sorted by id.
    pub roots: Vec<usize>,
}

impl Tree {
    /// Builds the tree of `contract`, with the boundaries of `collapsed` drawn as one box.
    pub fn build(contract: &Contract, collapsed: &BTreeSet<String>) -> Self {
        let mut boundaries: BTreeMap<String, Option<String>> = BTreeMap::new();
        let mut nodes: BTreeMap<String, (Option<String>, String)> = BTreeMap::new();
        for (id, info) in &contract.nodes {
            let chain: Vec<&str> = info.boundaries().collect();
            for (at, boundary) in chain.iter().enumerate() {
                let parent = at
                    .checked_sub(1)
                    .and_then(|before| chain.get(before))
                    .map(|id| (*id).to_owned());
                boundaries.entry((*boundary).to_owned()).or_insert(parent);
            }
            let label = info.label.clone().unwrap_or_else(|| id.to_string());
            nodes.insert(
                id.to_string(),
                (chain.last().map(|id| (*id).to_owned()), label),
            );
        }
        let mut tree = Self::default();
        let mut parents: Vec<Option<String>> = Vec::new();
        for (id, parent) in boundaries {
            let label = contract.boundary_labels.get(&id).cloned();
            tree.push(id, Kind::Container, label);
            parents.push(parent);
        }
        for (id, (parent, label)) in nodes {
            tree.push(id, Kind::Node, Some(label));
            parents.push(parent);
        }
        tree.link(&parents);
        tree.collapse(collapsed);
        tree
    }

    fn push(&mut self, id: String, kind: Kind, label: Option<String>) {
        self.index.insert(id.clone(), self.items.len());
        let label = label
            .filter(|label| !label.is_empty())
            .unwrap_or_else(|| id.clone());
        self.items.push(Item {
            id,
            kind,
            parent: None,
            children: Vec::new(),
            label,
            depth: 1,
            collapsed: false,
        });
    }

    /// Sets parents, children and depths.
    fn link(&mut self, parents: &[Option<String>]) {
        for (at, parent) in parents.iter().enumerate() {
            let parent = parent.as_ref().and_then(|id| self.index.get(id)).copied();
            if let Some(item) = self.items.get_mut(at) {
                item.parent = parent;
            }
            match parent {
                Some(parent) => {
                    if let Some(holder) = self.items.get_mut(parent) {
                        holder.children.push(at);
                    }
                }
                None => self.roots.push(at),
            }
        }
        let by_id = |tree: &Self, list: &mut Vec<usize>| {
            list.sort_by(|a, b| tree.id(*a).cmp(tree.id(*b)));
        };
        let mut roots = std::mem::take(&mut self.roots);
        by_id(self, &mut roots);
        self.roots = roots;
        for at in 0..self.items.len() {
            let mut children = self
                .items
                .get_mut(at)
                .map(|item| std::mem::take(&mut item.children))
                .unwrap_or_default();
            by_id(self, &mut children);
            if let Some(item) = self.items.get_mut(at) {
                item.children = children;
            }
            let depth = u32::try_from(self.chain(at).len()).unwrap_or(u32::MAX);
            if let Some(item) = self.items.get_mut(at) {
                item.depth = depth;
            }
        }
    }

    /// Marks the outermost boundary of each chain of `wanted` as collapsed.
    fn collapse(&mut self, wanted: &BTreeSet<String>) {
        for id in wanted {
            let Some(at) = self.index.get(id).copied() else {
                continue;
            };
            if self.kind(at) != Kind::Container || self.hidden(at) {
                continue;
            }
            if let Some(item) = self.items.get_mut(at) {
                item.collapsed = true;
            }
        }
        // why: a boundary below a collapsed one is hidden, so it is never drawn as a box itself.
        let hidden: Vec<usize> = (0..self.items.len())
            .filter(|at| self.hidden(*at))
            .collect();
        for at in hidden {
            if let Some(item) = self.items.get_mut(at) {
                item.collapsed = false;
            }
        }
    }

    /// The id of an item.
    pub fn id(&self, at: usize) -> &str {
        self.items.get(at).map_or("", |item| item.id.as_str())
    }

    /// The kind of an item; a missing one counts as a node.
    pub fn kind(&self, at: usize) -> Kind {
        self.items.get(at).map_or(Kind::Node, |item| item.kind)
    }

    /// The boundary around an item.
    pub fn parent(&self, at: usize) -> Option<usize> {
        self.items.get(at).and_then(|item| item.parent)
    }

    /// The items from the outermost one down to `at`.
    pub fn chain(&self, at: usize) -> Vec<usize> {
        let mut chain = vec![at];
        let mut cursor = at;
        while let Some(parent) = self.parent(cursor) {
            chain.push(parent);
            cursor = parent;
        }
        chain.reverse();
        chain
    }

    /// Whether the item is drawn as one box.
    pub fn is_collapsed(&self, at: usize) -> bool {
        self.items.get(at).is_some_and(|item| item.collapsed)
    }

    /// Whether some boundary around the item is drawn as one box, so the item is not drawn.
    pub fn hidden(&self, at: usize) -> bool {
        let mut cursor = at;
        while let Some(parent) = self.parent(cursor) {
            if self.is_collapsed(parent) {
                return true;
            }
            cursor = parent;
        }
        false
    }

    /// The item that stands for `at` in the drawing: the outermost collapsed boundary around it,
    /// or the item itself.
    pub fn shown(&self, at: usize) -> usize {
        self.chain(at)
            .into_iter()
            .find(|link| self.is_collapsed(*link))
            .unwrap_or(at)
    }

    /// Whether `inner` is `outer` or inside it.
    pub fn within(&self, inner: usize, outer: usize) -> bool {
        self.chain(inner).contains(&outer)
    }

    /// The child of `level` (the roots for `None`) that holds `at`, if any.
    pub fn under(&self, at: usize, level: Option<usize>) -> Option<usize> {
        let mut cursor = at;
        loop {
            let parent = self.parent(cursor);
            if parent == level {
                return Some(cursor);
            }
            cursor = parent?;
        }
    }

    /// Whether the item is a boundary drawn open, with a level of its own.
    pub fn is_open_container(&self, at: usize) -> bool {
        self.kind(at) == Kind::Container && !self.is_collapsed(at) && !self.hidden(at)
    }
}
