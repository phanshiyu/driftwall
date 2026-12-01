//! Parsing a single file and turning query matches into imports.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use tree_sitter::{Node, Parser, Query, QueryCursor, StreamingIterator};

use super::environment::Environment;
use super::language;
use super::{FileImports, ImportsError, spec};
use crate::code::{
    ImportKind, Language, Location, PackageKind, PackageUse, ResolvedImport, SkipReason, Skipped,
    Symbol, UnresolvedImport,
};
use crate::reading::syntax::literal::literal_text;
use crate::reading::syntax::resolution::{Reference, Resolution};
use crate::reading::syntax::spec::{Grammar, LanguageSpec, Region};
use crate::reading::syntax::statement::Flags;

/// What duplicate imports must agree on to merge: location, target, kind and whether it is test code.
type Merge = (Location, PathBuf, ImportKind, bool);

const SPECIFIER_CAPTURE: &str = "specifier";
const NAME_CAPTURE: &str = "name";

/// Extracts and resolves the imports of one file. Pure: it never touches the filesystem.
///
/// `file` is the repository-relative path of the importing file and `known` holds the
/// repository-relative paths of every repository file. Syntax errors are tolerated: whatever imports tree-sitter can still see are returned.
/// No library crates are known, so Rust paths that start with a crate name are not followed; use
/// [`extract_in`] to supply them.
///
/// # Errors
/// Returns [`ImportsError::Grammar`] or [`ImportsError::Query`] when a table entry is internally
/// inconsistent.
#[cfg(test)]
pub fn extract(
    source: &str,
    language: Language,
    file: &Path,
    known: &BTreeSet<PathBuf>,
) -> Result<FileImports, ImportsError> {
    use crate::reading::languages::go::GoModules;
    use crate::reading::languages::python::PythonLayout;
    use crate::reading::languages::rust;
    use crate::reading::languages::swift::SwiftModules;
    use crate::reading::languages::web;
    use crate::reading::syntax::resolution::Files;

    let crates = BTreeMap::new();
    let aliases = BTreeMap::new();
    let python = PythonLayout::new(known, BTreeMap::new());
    extract_in(
        source,
        language,
        file,
        &Environment {
            files: Files {
                known,
                assets: &BTreeSet::new(),
                unowned: &BTreeSet::new(),
            },
            test_files: &BTreeSet::new(),
            web: web::Env {
                aliases: &aliases,
                packages: &BTreeMap::new(),
                workspaces: &web::Workspaces::default(),
                projects: &BTreeMap::new(),
                vite_roots: &BTreeMap::new(),
                vite_aliases: &BTreeMap::new(),
            },
            python: &python,
            rust: rust::Env {
                crates: &crates,
                paths: &rust::PathModules::default(),
                dependencies: &BTreeMap::new(),
            },
            swift: &SwiftModules::default(),
            go: &GoModules::default(),
        },
    )
}

/// [`extract`] with an explicit [`Environment`]: the known repository files and library crates.
///
/// # Errors
/// Returns [`ImportsError::Grammar`] or [`ImportsError::Query`] when a table entry is internally
/// inconsistent.
pub fn extract_in(
    source: &str,
    language: Language,
    file: &Path,
    env: &Environment<'_>,
) -> Result<FileImports, ImportsError> {
    let spec = spec::spec(language);
    let scan = (spec.scan)(source, file);
    let mut found = Found::default();
    for region in &scan.regions {
        found_in(region, spec, source, file, env, &mut found)?;
    }
    if let Some(line) = found.syntax_error {
        let at = Location {
            file: file.to_path_buf(),
            line,
        };
        let message =
            format!("the parser could not read past line {line}: imports after it may be missing");
        let flags = Flags {
            kind: ImportKind::Runtime,
            test_only: env.test_files.contains(file),
        };
        let name = file.to_string_lossy();
        found.skip(&at, &name, SkipReason::Unparsed, Some(message), None, flags);
    }
    if let Some(loads) = &spec.loads {
        for load in &scan.loads {
            let at = Location {
                file: file.to_path_buf(),
                line: load.line,
            };
            let resolution = language::resolve_load(spec.language, load, file, env);
            found.record(resolution, &at, &load.specifier, (loads.flags)(file));
        }
    }
    let Found {
        resolved,
        unresolved,
        skipped,
        packages,
        syntax_error: _,
    } = found;
    let mut resolved: Vec<ResolvedImport> = resolved
        .into_iter()
        .map(|((at, target, kind, test_only), symbols)| ResolvedImport {
            at,
            target,
            symbols,
            kind,
            test_only,
            via: None,
        })
        .collect();
    // why: the map is ordered by its merge key; the documented order puts symbols before kind.
    resolved.sort();
    Ok(FileImports {
        resolved,
        unresolved: unresolved.into_iter().collect(),
        skipped: skipped.into_iter().collect(),
        test_file: language::test_file(language, file) || env.test_files.contains(file),
        packages: packages.into_iter().collect(),
        reexports: false,
    })
}

/// Parses `region` of `source`, the text of `file`, and files every import it holds into `found`.
fn found_in(
    region: &Region,
    spec: &LanguageSpec,
    source: &str,
    file: &Path,
    env: &Environment<'_>,
    found: &mut Found,
) -> Result<(), ImportsError> {
    let grammar = region.grammar;
    let query = compiled_query(grammar, grammar.query)?;
    let mut parser = Parser::new();
    parser.set_language(&(grammar.language)())?;
    if let Some(range) = region.range {
        // why: a range taken from the text being parsed is always accepted; a refusal means nothing to read.
        if parser.set_included_ranges(&[range]).is_err() {
            return Ok(());
        }
    }
    // why: no timeout or cancellation flag is configured, so a parse only fails on a runtime fault.
    let Some(tree) = parser.parse(source, None) else {
        return Ok(());
    };
    let Some(capture) = query.capture_index_for_name(SPECIFIER_CAPTURE) else {
        return Ok(());
    };

    if let Some(line) =
        first_error_line(tree.root_node(), spec.known_gap).filter(|_| !region.fragment)
    {
        found.syntax_error = Some(found.syntax_error.map_or(line, |first| first.min(line)));
    }
    let name_capture = query.capture_index_for_name(NAME_CAPTURE);
    let scope = language::scope(spec.language, tree.root_node(), source);

    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());
    while let Some(hit) = matches.next() {
        let Some(node) = hit
            .captures()
            .iter()
            .find(|c| c.index == capture)
            .map(|c| c.node)
        else {
            continue;
        };
        let Some(specifier) = specifier_text(node, source) else {
            continue;
        };
        let names: Vec<&str> = hit
            .captures()
            .iter()
            .filter(|c| Some(c.index) == name_capture)
            .filter_map(|c| c.node.utf8_text(source.as_bytes()).ok())
            .collect();
        let anchor = (spec.anchor)(node);
        let at = Location {
            file: file.to_path_buf(),
            line: line_of(anchor),
        };
        let mut flags = (spec.flags)(anchor, source, file);
        flags.test_only |= env.test_files.contains(file);
        let reference = Reference {
            specifier,
            names: &names,
            node,
            source,
        };
        for resolution in language::resolve(spec.language, &reference, &scope, file, env) {
            found.record(resolution, &at, specifier, flags);
        }
    }
    if let Some(docs) = spec.docs {
        for doc in (docs.read)(tree.root_node(), source) {
            let at = Location {
                file: file.to_path_buf(),
                line: doc.line,
            };
            let symbols = doc.member.map(|name| Symbol::Name(name.to_owned()));
            // why: a `reference path` is relative to the file whether or not it starts with `./`.
            let written = if doc.relative && !doc.specifier.starts_with(['.', '/']) {
                format!("./{}", doc.specifier)
            } else {
                doc.specifier.to_owned()
            };
            let resolution = language::resolve_doc(spec.language, &written, file, env)
                .using(symbols.into_iter().collect());
            found.record(resolution, &at, doc.specifier, (docs.flags)(file));
        }
    }
    Ok(())
}

/// What the resolutions of one file add up to.
#[derive(Default)]
struct Found {
    // why: keyed by (location, target, kind, test_only): duplicates merge only when all four agree.
    resolved: BTreeMap<Merge, BTreeSet<Symbol>>,
    unresolved: BTreeSet<UnresolvedImport>,
    skipped: BTreeSet<Skipped>,
    packages: BTreeSet<PackageUse>,
    /// The line of the first error or missing node of the file's syntax tree, if any.
    syntax_error: Option<u32>,
}

impl Found {
    /// Files one resolution of the reference written as `specifier` at `at`.
    fn record(&mut self, resolution: Resolution, at: &Location, specifier: &str, flags: Flags) {
        match resolution {
            Resolution::Resolved { target, symbols } => {
                let merge = (at.clone(), target, flags.kind, flags.test_only);
                self.resolved.entry(merge).or_default().extend(symbols);
            }
            Resolution::Unresolved => self.unresolve(at, specifier, None, flags),
            Resolution::UnresolvedAt { target } => {
                self.unresolve(at, specifier, Some(target), flags);
            }
            Resolution::Embedded { target } => {
                let merge = (at.clone(), target, ImportKind::Embed, flags.test_only);
                self.resolved.entry(merge).or_default();
            }
            Resolution::Asset { target } => {
                let merge = (at.clone(), target, ImportKind::Asset, flags.test_only);
                self.resolved.entry(merge).or_default();
            }
            Resolution::Skipped(reason) => self.skip(at, specifier, reason, None, None, flags),
            Resolution::SkippedWith { reason, message } => {
                self.skip(at, specifier, reason, Some(message), None, flags);
            }
            Resolution::SkippedAt {
                reason,
                message,
                target,
            } => self.skip(at, specifier, reason, Some(message), Some(target), flags),
            Resolution::AliasTargetMissing { alias, target } => {
                let message = format!(
                    "alias `{alias}` points to `{}`, which has no file in the repository",
                    target.display()
                );
                self.skip(
                    at,
                    specifier,
                    SkipReason::AliasTargetMissing,
                    Some(message),
                    Some(target),
                    flags,
                );
            }
            Resolution::Package { name, kind } => self.package(at, name, kind, flags),
            Resolution::UndeclaredPackage { name, message } => {
                self.skip(
                    at,
                    specifier,
                    SkipReason::UndeclaredPackage,
                    message,
                    None,
                    flags,
                );
                self.package(at, name, PackageKind::ThirdParty, flags);
            }
            Resolution::Ignored => {}
        }
    }

    fn unresolve(&mut self, at: &Location, specifier: &str, target: Option<PathBuf>, flags: Flags) {
        self.unresolved.insert(UnresolvedImport {
            at: at.clone(),
            specifier: specifier.to_owned(),
            target,
            test_only: flags.test_only,
        });
    }

    fn package(&mut self, at: &Location, name: String, kind: PackageKind, flags: Flags) {
        self.packages.insert(PackageUse {
            at: at.clone(),
            name,
            kind,
            test_only: flags.test_only,
        });
    }

    fn skip(
        &mut self,
        at: &Location,
        specifier: &str,
        reason: SkipReason,
        message: Option<String>,
        target: Option<PathBuf>,
        flags: Flags,
    ) {
        self.skipped.insert(Skipped {
            at: at.clone(),
            specifier: specifier.to_owned(),
            reason,
            message,
            target,
            test_only: flags.test_only,
        });
    }
}

/// The text of a captured specifier: the contents of a plain literal, else the source text of the
/// node, such as a Python module path or the computed argument of `require(..)`.
fn specifier_text<'s>(node: Node<'_>, source: &'s str) -> Option<&'s str> {
    literal_text(node, source).or_else(|| node.utf8_text(source.as_bytes()).ok())
}

/// The line of the first error or missing node under `root` that `known_gap` does not excuse,
/// `None` for a clean tree or one whose only errors are known gaps.
fn first_error_line(root: Node<'_>, known_gap: Option<fn(Node<'_>) -> bool>) -> Option<u32> {
    if !root.has_error() {
        return None;
    }
    let mut cursor = root.walk();
    let mut stack = vec![root];
    let mut first: Option<Node<'_>> = None;
    let mut gaps = false;
    while let Some(node) = stack.pop() {
        if node.is_error() && known_gap.is_some_and(|gap| gap(node)) {
            gaps = true;
            continue;
        }
        if node.is_error() || node.is_missing() {
            if first.is_none_or(|best| node.start_byte() < best.start_byte()) {
                first = Some(node);
            }
            continue;
        }
        if node.has_error() {
            stack.extend(node.children(&mut cursor));
        }
    }
    // why: a tree that has an error but no error node found is unparsed unless a known gap explains it.
    first
        .map(line_of)
        .or_else(|| (!gaps).then(|| line_of(root)))
}

fn line_of(node: Node<'_>) -> u32 {
    u32::try_from(node.start_position().row).map_or(u32::MAX, |row| row.saturating_add(1))
}

type QueryCache = Mutex<BTreeMap<&'static str, Arc<Query>>>;

/// Compiles each distinct (grammar, query) pair once for the life of the process. TSX and plain
/// TypeScript share query text but need separate compiled queries.
fn compiled_query(grammar: &Grammar, text: &str) -> Result<Arc<Query>, ImportsError> {
    static CACHE: std::sync::OnceLock<QueryCache> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(QueryCache::default);
    let key = grammar.name;
    let cached = cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key)
        .cloned();
    if let Some(query) = cached {
        return Ok(query);
    }
    // why: compiled outside the lock; two threads racing here both compile and the later insert wins.
    let query = Arc::new(Query::new(&(grammar.language)(), text)?);
    cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(key, Arc::clone(&query));
    Ok(query)
}

#[cfg(test)]
mod cache_key_tests {
    use crate::code::Language;
    use crate::reading::imports::spec::spec;
    use crate::reading::syntax::spec::Scan;
    use std::path::Path;

    #[test]
    fn grammar_names_are_unique_per_grammar() {
        let ts = spec(Language::TypeScript);
        let js = spec(Language::JavaScript);
        let name = |scan: Scan| scan.regions[0].grammar.name;
        let names = [
            name((ts.scan)("", Path::new("a.ts"))),
            name((ts.scan)("", Path::new("a.tsx"))),
            name((js.scan)("", Path::new("a.js"))),
        ];
        assert_eq!(names, ["typescript", "tsx", "javascript"]);
    }
}
