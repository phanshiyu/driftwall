//! Resolution of Go import paths to the files of a package of a module in the repository.
//!
//! See "Go resolution" in `docs/DESIGN.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::package::{GoModule, go_modules};
use super::statement::test_file;
use super::uses::Uses;
use crate::code::{Language, PackageKind, Symbol};
use crate::reading::syntax::paths::join_normalised;
use crate::reading::syntax::resolution::{Reference, Resolution};

/// The extension of Go source files.
const SOURCE_EXTENSION: &str = "go";
/// The pseudo package of cgo, which is not a package at all.
const CGO: &str = "C";
/// The import name of a dot import, which brings in every name of the package.
const DOT: &str = ".";
/// The import name of a blank import, which brings in none.
const BLANK: &str = "_";

/// What a package path names among the modules of the repository.
enum Place {
    /// The path of no module of the repository.
    Elsewhere,
    /// A path of a module whose `..` elements leave the module.
    Nowhere,
    /// The directory of the package.
    Directory(PathBuf),
}

/// The Go modules of a repository and the files of each directory, built once per run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GoModules {
    modules: Vec<GoModule>,
    /// Module path (or replaced module path) and the directory it stands for, longest path first.
    roots: Vec<(String, PathBuf)>,
    /// The non-test Go files of each directory.
    packages: BTreeMap<PathBuf, Vec<PathBuf>>,
}

impl GoModules {
    /// The modules of the `go.mod` files at or above a Go file of `files`, read from under
    /// `root`, with the Go files among `known` grouped by directory.
    #[must_use]
    pub fn load(
        root: &Path,
        files: &BTreeMap<PathBuf, Language>,
        known: &BTreeSet<PathBuf>,
    ) -> Self {
        Self::new(go_modules(root, files), known)
    }

    /// The modules of `modules`, with the Go files among `known` grouped by directory.
    fn new(modules: Vec<GoModule>, known: &BTreeSet<PathBuf>) -> Self {
        let mut roots: BTreeSet<(String, PathBuf)> = BTreeSet::new();
        for module in &modules {
            roots.insert((module.path.clone(), module.root.clone()));
            for (replaced, dir) in &module.replaces {
                // why: a replacement only reaches code when the directory holds a module of the repository.
                if modules.iter().any(|other| other.root == *dir) {
                    roots.insert((replaced.clone(), dir.clone()));
                }
            }
        }
        let mut roots: Vec<(String, PathBuf)> = roots.into_iter().collect();
        roots.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.cmp(b)));
        let mut packages: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
        for file in known {
            let is_go = file
                .extension()
                .is_some_and(|extension| extension == SOURCE_EXTENSION);
            if is_go && !test_file(file) {
                let dir = file.parent().unwrap_or_else(|| Path::new("")).to_path_buf();
                packages.entry(dir).or_default().push(file.clone());
            }
        }
        Self {
            modules,
            roots,
            packages,
        }
    }

    /// Where a package path points: into the module with the longest path that is `path` or a
    /// prefix of it at a `/`, joined with the rest, or nowhere in the repository.
    fn place(&self, path: &str) -> Place {
        let found = self.roots.iter().find_map(|(module, root)| {
            let rest = if path == module {
                ""
            } else {
                path.strip_prefix(module.as_str())?.strip_prefix('/')?
            };
            Some(join_normalised(Some(root), rest))
        });
        match found {
            None => Place::Elsewhere,
            Some(None) => Place::Nowhere,
            Some(Some(dir)) => Place::Directory(dir),
        }
    }

    /// The module that holds `importer`: the one with the deepest root above it.
    fn module_of(&self, importer: &Path) -> Option<&GoModule> {
        self.modules
            .iter()
            .filter(|module| importer.starts_with(&module.root))
            .max_by_key(|module| module.root.components().count())
    }

    /// The required module of `importer`'s module that is the longest prefix of `path` at a `/`.
    fn requirement(&self, importer: &Path, path: &str) -> Option<&str> {
        self.module_of(importer)?
            .requires
            .iter()
            .map(String::as_str)
            .filter(|required| {
                path == *required
                    || path
                        .strip_prefix(required)
                        .is_some_and(|rest| rest.starts_with('/'))
            })
            .max_by_key(|required| required.len())
    }

    /// The files of the package in `dir`, other than `importer`: one resolution each, a symbol set
    /// on every one. Unresolved when the directory holds no Go file.
    fn package(&self, dir: &Path, importer: &Path, symbols: &BTreeSet<Symbol>) -> Vec<Resolution> {
        let Some(files) = self.packages.get(dir) else {
            return vec![Resolution::Unresolved];
        };
        files
            .iter()
            .filter(|file| *file != importer)
            .map(|file| Resolution::resolved(file.clone()).using(symbols.clone()))
            .collect()
    }
}

/// The table entry. `reference.specifier` is the import path, without its quotes.
///
/// A path of the form `./x` or `../x` is relative to the importing file. A path of a module of the
/// repository (see [`GoModules::place`]) resolves to every non-test Go file of the directory it
/// names, other than the importing file. `C` is nothing. Any other path is a package use: the standard
/// library when its first element has no `.`, a third party package otherwise.
pub fn resolve(
    reference: &Reference<'_>,
    importer: &Path,
    modules: &GoModules,
    uses: &Uses,
) -> Vec<Resolution> {
    let path = reference.specifier;
    if path.is_empty() || path == CGO || path.starts_with(['"', '`']) {
        return vec![Resolution::Ignored];
    }
    if path == "." || path == ".." || path.starts_with("./") || path.starts_with("../") {
        // why: a relative path that leaves the repository names no repository file.
        let Some(dir) = join_normalised(importer.parent(), path) else {
            return vec![Resolution::Ignored];
        };
        return modules.package(&dir, importer, &symbols(reference, uses));
    }
    match modules.place(path) {
        Place::Directory(dir) => modules.package(&dir, importer, &symbols(reference, uses)),
        Place::Nowhere => vec![Resolution::Unresolved],
        Place::Elsewhere => vec![external(path, importer, modules)],
    }
}

/// The package use of an import path no module of the repository holds.
fn external(path: &str, importer: &Path, modules: &GoModules) -> Resolution {
    let first = path.split('/').next().unwrap_or(path);
    if first.contains('.') {
        let name = modules.requirement(importer, path).unwrap_or(path);
        Resolution::Package {
            name: name.to_owned(),
            kind: PackageKind::ThirdParty,
        }
    } else {
        Resolution::Package {
            name: first.to_owned(),
            kind: PackageKind::Stdlib,
        }
    }
}

/// What the file uses of the package the import spec `reference` names: nothing for a blank
/// import, everything for a dot import, else every `name.Ident` of the local name.
fn symbols(reference: &Reference<'_>, uses: &Uses) -> BTreeSet<Symbol> {
    let alias = reference
        .node
        .parent()
        .and_then(|spec| spec.child_by_field_name("name"))
        .and_then(|name| name.utf8_text(reference.source.as_bytes()).ok());
    match alias {
        Some(BLANK) => BTreeSet::new(),
        Some(DOT) => BTreeSet::from([Symbol::All]),
        Some(name) => named(name, uses),
        None => named(local_name(reference.specifier), uses),
    }
}

fn named(local: &str, uses: &Uses) -> BTreeSet<Symbol> {
    uses.of(local)
        .map(|member| Symbol::Name(member.to_owned()))
        .collect()
}

/// The name a file refers to an unaliased import by: the last element of the path, or the one
/// before it when that is a major version (`v2`, `v3`, ..).
fn local_name(path: &str) -> &str {
    let mut elements = path.rsplit('/');
    let last = elements.next().unwrap_or(path);
    match elements.next() {
        Some(previous) if is_major_version(last) => previous,
        _ => last,
    }
}

fn is_major_version(element: &str) -> bool {
    element
        .strip_prefix('v')
        .filter(|digits| digits.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|digits| digits.parse::<u32>().ok())
        .is_some_and(|major| major >= 2)
}
