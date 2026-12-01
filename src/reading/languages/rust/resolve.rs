//! Resolution of Rust paths against the known repository files.
//!
//! A path is a dependency when it starts with `crate`, `self`, `super` or the name of a library
//! crate in the repository, and the file that holds the item it names is another repository file.
//! Each resolution also records the symbol it uses: the first item segment after the module file,
//! or all of the module when the path is a glob that ends there. A `use` that only binds the module
//! name (`use crate::gitlab;`, `as gl`, `self` in a group) records no symbol. `mod foo;` is containment and is not itself an
//! edge.
//!
//! A path may also start with a module name the same file brought into scope: `use crate::gitlab;`
//! or `use crate::gitlab as gl;` followed by `gitlab::Client` or `gl::Client`, or `mod gitlab;`
//! followed by `gitlab::Client`. Such a path resolves through the binding, see `rust_scope`. Only
//! names that stand for a repository module file are followed: `use crate::gitlab::Client;` binds
//! `Client`, and a later `Client::new()` is not a second reference to `gitlab`, the `use` line
//! already is. A binding is visible only in the module block that declares it, a `use` inside a
//! function counts for its whole module, a name bound twice to different paths is not followed,
//! and a binding is never followed through another binding.
//!
//! `include_str!`, `include_bytes!` and `include!` with a string literal embed a file relative to the
//! importing file: a known repository file is an [`Embedded`](Resolution::Embedded) resolution that
//! uses no symbol, and so is an asset a tag covers; anything else is skipped as a non-source embed.
//!
//! In a 2015-edition crate a `use` path and a leading `::` start at the crate root, see `Env::read`.
//!
//! An inline module with `use super::*;` also sees the names its parent module block binds.
//!
//! A `#[path = ".."]` module is placed at its file, see `path_modules`.
//!
//! Known limitations, listed in "Rust resolution" in `docs/DESIGN.md`: `extern crate` renames, names that only a glob import brings in
//! (`use crate::*; gitlab::x()`), the `use` items a separate-file child inherits through
//! `use super::*;`, local names that come from an inline `mod name { }`, and macro-generated paths
//! are not followed.

use std::collections::BTreeSet;
use std::path::Path;

use super::env::Env;
use super::module::{Site, WrittenPath};
use super::scope::Bindings;
use super::tree;
use crate::code::{PackageKind, SkipReason, Symbol};
use crate::reading::syntax::paths::join_normalised;
use crate::reading::syntax::resolution::{Files, Reference, Resolution};

/// The crates the Rust toolchain ships, which no manifest lists.
const STDLIB_CRATES: [&str; 3] = ["std", "core", "alloc"];

/// The table entry. `reference.node` is a `use` argument, a scoped path, or a token inside a macro
/// argument list; each is expanded into the repository files it points at. A reference that
/// resolves to the importing file itself is dropped. Rust paths always fall back to the crate root
/// file, so nothing is ever unresolved.
pub fn resolve(
    reference: &Reference<'_>,
    bindings: &Bindings<'_>,
    importer: &Path,
    files: &Files<'_>,
    env: &Env<'_>,
) -> Vec<Resolution> {
    if matches!(
        reference.node.kind(),
        "string_literal" | "raw_string_literal"
    ) {
        return vec![embed(reference.specifier, importer, files)];
    }
    if reference.node.kind() == "token_tree" {
        return embed_arguments(reference);
    }
    let paths = tree::paths(reference.node, reference.source);
    if paths.is_empty() {
        return Vec::new();
    }
    let inline = tree::enclosing_modules(reference.node, reference.source);
    let site = Site::of(importer, &inline, files.known, env.paths);
    let mut resolutions = Vec::new();
    for path in &paths {
        let path = through_bindings(
            path,
            bindings,
            &inline,
            (importer, site.as_ref()),
            files,
            env,
        );
        let Some((target, symbol)) = path.target(importer, site.as_ref(), files, env) else {
            resolutions.extend(package(&path, importer, env));
            continue;
        };
        if target == importer {
            continue;
        }
        // why: `use crate::gitlab;` binds a module name. Its items are recorded where they are used.
        let used = if symbol == Symbol::All && path.binds_module() {
            BTreeSet::new()
        } else {
            BTreeSet::from([symbol])
        };
        resolutions.push(Resolution::resolved(target).using(used));
    }
    resolutions
}

/// The package use of `path`, when it starts with `std`, `core`, `alloc` or a crate the nearest
/// `Cargo.toml` above `importer` lists. A path that starts with `crate`, `self` or `super` has no
/// first name, and a library crate of the repository never gets here: it resolves to a file.
fn package(path: &WrittenPath<'_>, importer: &Path, env: &Env<'_>) -> Option<Resolution> {
    let name = path.crate_name()?;
    let kind = if STDLIB_CRATES.contains(&name) {
        PackageKind::Stdlib
    } else if env
        .manifest_of(importer)
        .is_some_and(|found| found.names.contains(name))
    {
        PackageKind::ThirdParty
    } else {
        return None;
    };
    Some(Resolution::Package {
        name: name.to_owned(),
        kind,
    })
}

/// The argument list of an `include_str!(..)`, `include_bytes!(..)` or `include!(..)`: nothing
/// when it is the one literal, which has its own reference, else a path computed at compile time
/// (`concat!(..)`, `env!(..)`, a macro), which is skipped as dynamic.
fn embed_arguments(reference: &Reference<'_>) -> Vec<Resolution> {
    let node = reference.node;
    let literal = node.named_child_count() == 1
        && node
            .named_child(0)
            .is_some_and(|child| matches!(child.kind(), "string_literal" | "raw_string_literal"));
    if literal {
        return Vec::new();
    }
    vec![Resolution::SkippedWith {
        reason: SkipReason::DynamicSpecifier,
        message: "the path of this `include!` family macro is not a string literal, so the embedded file is not followed".to_owned(),
    }]
}

/// An `include_str!("..")`, `include_bytes!("..")` or `include!("..")` of `path`, relative to the
/// directory of `importer`. A known repository file or an owned asset is embedded, anything else is
/// skipped.
fn embed(path: &str, importer: &Path, files: &Files<'_>) -> Resolution {
    match join_normalised(importer.parent(), path) {
        // why: an asset some node owns is a dependency on that node, as the same file is for a TypeScript import.
        Some(target)
            if files.known.contains(&target)
                || (files.assets.contains(&target) && !files.unowned.contains(&target)) =>
        {
            Resolution::Embedded { target }
        }
        _ => Resolution::Skipped(SkipReason::EmbedNonSource),
    }
}

/// `path` with its first segment replaced by the module path the file bound that name to, when
/// the name is bound in the module block `inline` to a path that is a repository module file.
/// Otherwise `path` unchanged.
pub(super) fn through_bindings<'s>(
    path: &WrittenPath<'s>,
    bindings: &Bindings<'s>,
    inline: &[&'s str],
    (importer, site): (&Path, Option<&Site>),
    files: &Files<'_>,
    env: &Env<'_>,
) -> WrittenPath<'s> {
    let in_root =
        |name: &str| site.is_some_and(|site| site.root_declares(name, files.known, env.paths));
    let path = &env.read(path.clone(), importer, in_root);
    // why: `self::z::A` reads `z` in the file's own module, so a name the file bound is looked up like a leading one.
    let (skipped, name) = match (path.first_name(), path.self_name()) {
        (Some(name), _) => (1, name),
        (None, Some(name)) => (2, name),
        (None, None) => return path.clone(),
    };
    match bindings.get(inline, name) {
        Some(prefix)
            if prefix
                .target(importer, site, files, env)
                .is_some_and(|(_, used)| used == Symbol::All) =>
        {
            path.with_leading_replaced(skipped, &env.read(prefix, importer, in_root))
        }
        _ => path.clone(),
    }
}
