//! The members of each package name that a Go file uses: `store.Open(..)` and `store.Client`.

use std::collections::{BTreeMap, BTreeSet};

use tree_sitter::Node;

/// For each name written before a dot, the identifiers written after it, wherever they are in the
/// file. Shadowing is not tracked: a variable called like an import counts as the import.
#[derive(Debug, Clone, Default)]
pub struct Uses {
    members: BTreeMap<String, BTreeSet<String>>,
}

impl Uses {
    /// The uses of the tree rooted at `root`, parsed from `source`: every selector expression
    /// `a.B` and every qualified type `a.B`.
    #[must_use]
    pub fn of_tree(root: Node<'_>, source: &str) -> Self {
        let mut uses = Self::default();
        let mut cursor = root.walk();
        'walk: loop {
            uses.visit(cursor.node(), source);
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    break 'walk;
                }
            }
        }
        uses
    }

    /// The identifiers used after `name.`, sorted.
    pub fn of(&self, name: &str) -> impl Iterator<Item = &str> {
        self.members
            .get(name)
            .into_iter()
            .flat_map(|members| members.iter().map(String::as_str))
    }

    fn visit(&mut self, node: Node<'_>, source: &str) {
        let (owner, member) = match node.kind() {
            "selector_expression" => ("operand", "field"),
            "qualified_type" => ("package", "name"),
            _ => return,
        };
        let (Some(owner), Some(member)) = (
            node.child_by_field_name(owner),
            node.child_by_field_name(member),
        ) else {
            return;
        };
        if !matches!(owner.kind(), "identifier" | "package_identifier") {
            return;
        }
        let (Ok(owner), Ok(member)) = (
            owner.utf8_text(source.as_bytes()),
            member.utf8_text(source.as_bytes()),
        ) else {
            return;
        };
        self.members
            .entry(owner.to_owned())
            .or_default()
            .insert(member.to_owned());
    }
}
