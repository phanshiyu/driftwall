//! What Rust resolution reads besides the repository files.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::cargo::Dependencies;
use super::module::WrittenPath;
use super::path_modules::PathModules;

/// The library crates, the placed modules and the declared dependencies of the repository.
#[derive(Debug, Clone, Copy)]
pub struct Env<'a> {
    /// Library crate name, as imported, to the repository-relative directory holding its `lib.rs`.
    pub crates: &'a BTreeMap<String, PathBuf>,
    /// The Rust modules a `#[path = ".."]` attribute placed at a file of its own choosing, see
    /// the module `path_modules`.
    pub paths: &'a PathModules,
    /// Repository-relative directory holding a readable `Cargo.toml` to the dependencies it
    /// lists, as code imports them (`-` written `_`). A file is governed by the nearest directory
    /// at or above it.
    pub dependencies: &'a BTreeMap<PathBuf, Dependencies>,
}

impl Env<'_> {
    /// The dependencies of the nearest manifest at or above `importer`.
    pub fn manifest_of(&self, importer: &Path) -> Option<&Dependencies> {
        importer
            .ancestors()
            .skip(1)
            .find_map(|dir| self.dependencies.get(dir))
    }

    /// The directory of the library crate `name` stands for in `importer`: a dependency the
    /// nearest manifest renames (`alpha = { package = "a-lib" }`) is the crate it renames, for
    /// that manifest's files only. Any other name is the crate of that name.
    pub fn crate_dir(&self, name: &str, importer: &Path) -> Option<&PathBuf> {
        let renamed = self
            .manifest_of(importer)
            .and_then(|found| found.renames.get(name));
        self.crates.get(renamed.map_or(name, String::as_str))
    }

    /// `path` as it reads in `importer`: in a 2015 crate a `use` path starts at the crate root and
    /// so does a leading `::`, unless the first name is a dependency, a library crate of the
    /// repository (a binary reaches its own package's library through `extern crate`), or `std`,
    /// `core` or `alloc`, and is no module of the crate root (`in_root`): a crate-root module of
    /// that name is what rustc's 2015 rules find, from any file. Any other path is unchanged.
    pub fn read<'s>(
        &self,
        path: WrittenPath<'s>,
        importer: &Path,
        in_root: impl Fn(&str) -> bool,
    ) -> WrittenPath<'s> {
        match self.manifest_of(importer) {
            Some(found) if found.edition_2015 => path.rooted(|name| {
                !in_root(name)
                    && (matches!(name, "std" | "core" | "alloc")
                        || found.names.contains(name)
                        || self.crates.contains_key(name))
            }),
            _ => path,
        }
    }
}
