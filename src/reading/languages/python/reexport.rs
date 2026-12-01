//! The re-export table of a Python file: the `from .x import Y` statements of an `__init__.py` and
//! the names the file defines, see "Re-exports" in `docs/DESIGN.md`.

use std::collections::BTreeSet;
use std::path::Path;

use tree_sitter::{Node, Tree};

use super::layout::PythonLayout;
use super::resolve::resolve;
use crate::code::Symbol;
use crate::reading::syntax::resolution::{Files, Reference, Resolution};
use crate::reading::syntax::table::Table;

/// The table of `file`, whose parsed text is `source`.
pub fn table(
    tree: &Tree,
    source: &str,
    file: &Path,
    files: &Files<'_>,
    layout: &PythonLayout,
) -> Table {
    let mut table = Table {
        public_only: true,
        ..Table::default()
    };
    let facade = file.file_name().is_some_and(|name| name == "__init__.py");
    visit(
        tree.root_node(),
        source,
        file,
        facade,
        (files, layout),
        &mut table,
    );
    table
}

/// Reads `node` and, outside function and class bodies, everything below it.
fn visit(
    node: Node<'_>,
    source: &str,
    file: &Path,
    facade: bool,
    env: (&Files<'_>, &PythonLayout),
    table: &mut Table,
) {
    match node.kind() {
        "function_definition" | "class_definition" => {
            let name = node
                .child_by_field_name("name")
                .and_then(|name| name.utf8_text(source.as_bytes()).ok());
            table.local.extend(name.map(str::to_owned));
        }
        "import_from_statement" if facade => reexport(node, source, file, env, table),
        "expression_statement" => assignment(node, source, table),
        _ => {
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                visit(child, source, file, facade, env, table);
            }
        }
    }
}

/// Records `name = ..` as a local name, and `__all__ = [..]` as the names a glob exports. The
/// literal additions `__all__ += [..]`, `__all__.extend([..])` and `__all__.append("x")` join
/// them; an addition that is not a literal makes the names unknown.
fn assignment(statement: Node<'_>, source: &str, table: &mut Table) {
    let Some(inner) = statement.named_child(0) else {
        return;
    };
    let text = |node: Node<'_>| node.utf8_text(source.as_bytes()).ok();
    match inner.kind() {
        "assignment" => {
            let Some(left) = inner
                .child_by_field_name("left")
                .filter(|left| left.kind() == "identifier")
                .and_then(text)
            else {
                return;
            };
            if left == "__all__" {
                table.all_unknown = false;
                table.all = inner
                    .child_by_field_name("right")
                    .and_then(|right| string_list(right, source));
            }
            table.local.insert(left.to_owned());
        }
        "augmented_assignment" => {
            let is_all = inner
                .child_by_field_name("left")
                .and_then(text)
                .is_some_and(|left| left == "__all__");
            let plus = inner
                .child_by_field_name("operator")
                .and_then(text)
                .is_some_and(|operator| operator == "+=");
            if is_all && plus {
                let added = inner
                    .child_by_field_name("right")
                    .and_then(|right| string_list(right, source));
                extend_all(table, added);
            }
        }
        "call" => {
            let Some(function) = inner
                .child_by_field_name("function")
                .filter(|function| function.kind() == "attribute")
            else {
                return;
            };
            let on_all = function
                .child_by_field_name("object")
                .and_then(text)
                .is_some_and(|object| object == "__all__");
            let method = function.child_by_field_name("attribute").and_then(text);
            let argument = inner
                .child_by_field_name("arguments")
                .filter(|arguments| arguments.named_child_count() == 1)
                .and_then(|arguments| arguments.named_child(0));
            if !on_all {
                return;
            }
            let added = match (method, argument) {
                (Some("extend"), Some(list)) => string_list(list, source),
                (Some("append"), Some(item)) => {
                    crate::reading::syntax::literal::literal_text(item, source)
                        .map(|name| BTreeSet::from([name.to_owned()]))
                }
                _ => return,
            };
            extend_all(table, added);
        }
        _ => {}
    }
}

/// Adds `added` to the names `__all__` lists; `None` (not a literal) or an unknown base leaves
/// the names unknown.
fn extend_all(table: &mut Table, added: Option<BTreeSet<String>>) {
    table.all = if let (Some(mut all), Some(added)) = (table.all.take(), added) {
        all.extend(added);
        Some(all)
    } else {
        table.all_unknown = true;
        None
    };
}

/// The strings of a list or tuple of plain string literals, `None` for anything else.
fn string_list(node: Node<'_>, source: &str) -> Option<BTreeSet<String>> {
    if !matches!(node.kind(), "list" | "tuple") {
        return None;
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .map(|item| crate::reading::syntax::literal::literal_text(item, source).map(str::to_owned))
        .collect()
}

/// Files the names of one `from m import ..` statement of an `__init__.py`.
fn reexport(
    statement: Node<'_>,
    source: &str,
    file: &Path,
    (files, layout): (&Files<'_>, &PythonLayout),
    table: &mut Table,
) {
    let Some(module) = statement.child_by_field_name("module_name") else {
        return;
    };
    table
        .lines
        .insert(u32::try_from(statement.start_position().row + 1).unwrap_or(u32::MAX));
    let text = |node: Node<'_>| node.utf8_text(source.as_bytes()).ok();
    let mut written: Vec<(&str, &str)> = Vec::new();
    let mut star = false;
    let mut cursor = statement.walk();
    for child in statement.children_by_field_name("name", &mut cursor) {
        match child.kind() {
            "dotted_name" => written.extend(text(child).map(|name| (name, name))),
            "aliased_import" => {
                let original = child.child_by_field_name("name").and_then(text);
                let alias = child.child_by_field_name("alias").and_then(text);
                written.extend(original.map(|original| (original, alias.unwrap_or(original))));
            }
            _ => {}
        }
    }
    let mut other = statement.walk();
    star |= statement
        .children(&mut other)
        .any(|child| child.kind() == "wildcard_import");
    let names: Vec<&str> = written.iter().map(|(original, _)| *original).collect();
    let reference = Reference {
        specifier: text(module).unwrap_or_default(),
        names: &names,
        node: module,
        source,
    };
    let resolutions = resolve(&reference, file, files, layout, &super::Bindings::default());
    if star {
        table
            .stars
            .extend(resolutions.into_iter().filter_map(|r| match r {
                Resolution::Resolved { target, symbols } if symbols.contains(&Symbol::All) => {
                    Some(target)
                }
                _ => None,
            }));
        return;
    }
    for ((original, exported), resolution) in written.iter().zip(resolutions) {
        let Resolution::Resolved { target, symbols } = resolution else {
            continue;
        };
        let item = symbols.contains(&Symbol::Name((*original).to_owned()));
        let origin = item.then(|| (target.clone(), (*original).to_owned()));
        let seen = table
            .names
            .get(*exported)
            .map(|known| Some(known) != origin.as_ref());
        let module_seen = table
            .modules
            .get(*exported)
            .map(|known| item || *known != target);
        if seen.or(module_seen) == Some(true) {
            // why: one name re-exported from two places (a `try`/`except ImportError` fallback) cannot say which it is, so neither is followed.
            table.names.remove(*exported);
            table.modules.remove(*exported);
            table.local.insert((*exported).to_owned());
        } else if let Some(origin) = origin {
            table.names.insert((*exported).to_owned(), origin);
        } else {
            // why: a name that is a submodule resolves with no symbol and is a module binding, which a path through it continues in.
            table.modules.insert((*exported).to_owned(), target);
        }
    }
}
