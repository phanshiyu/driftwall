//! Resolution of TypeScript and JavaScript specifiers against the known repository files.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::alias::{AliasConfig, Candidate};
use super::env::Env;
use super::package::{is_builtin, package_name};
use super::project::Project;
use super::symbols;
use super::workspace;
use crate::code::{PackageKind, SkipReason};
use crate::reading::syntax::literal::literal_text;
use crate::reading::syntax::paths::join_normalised;
use crate::reading::syntax::resolution::{Files, Reference, Resolution};

/// Extensions tried, in order, for extension probing and directory index files. Declaration files
/// come after the TypeScript files of their kind. `svelte` is last so that no specifier that
/// resolves without it changes meaning; neither TypeScript nor Vite appends it itself.
const SOURCE_EXTENSIONS: [&str; 12] = [
    "ts", "tsx", "d.ts", "mts", "cts", "d.mts", "d.cts", "js", "jsx", "mjs", "cjs", "svelte",
];

/// The TypeScript ESM convention: a specifier written with a JavaScript extension refers to the
/// TypeScript file that compiles to it.
const JS_TO_TS: [(&str, &[&str]); 4] = [
    ("js", &["ts", "tsx", "d.ts"]),
    ("jsx", &["tsx"]),
    ("mjs", &["mts", "d.mts"]),
    ("cjs", &["cts", "d.cts"]),
];

/// The table entry: an ECMAScript match carries one specifier and no names. The symbols it uses
/// are read from the statement around the specifier, see [`symbols`].
///
/// A specifier that is not a plain literal (`require(name)`, a template with a substitution) names
/// no file and is skipped as dynamic. A literal that is relative or an alias is resolved against
/// the repository. A literal that is neither, and is not a Node builtin or a declared package, is
/// skipped as an undeclared package.
pub fn ecmascript(
    reference: &Reference<'_>,
    importer: &Path,
    files: &Files<'_>,
    env: &Env<'_>,
) -> Vec<Resolution> {
    if let Some(skipped) = unfollowed(reference.node, reference.source) {
        return vec![skipped];
    }
    let Some(literal) = literal_text(reference.node, reference.source) else {
        return vec![Resolution::Skipped(SkipReason::DynamicSpecifier)];
    };
    if is_file_reference(reference.node) {
        return vec![file_reference(literal, importer, files)];
    }
    let resolution = specifier(reference.specifier, importer, files, env);
    vec![resolution.using(symbols::used(reference.node, reference.source))]
}

/// The skip for a captured `node` that is a way to load code driftwall does not follow, or `None`
/// for an ordinary import: `import.meta.glob(..)`, `require.resolve(..)`, `createRequire(..)(..)`
/// and a variable that is set to `require` or to `createRequire(..)`.
fn unfollowed(node: tree_sitter::Node<'_>, source: &str) -> Option<Resolution> {
    let text = |node: tree_sitter::Node<'_>| node.utf8_text(source.as_bytes()).ok();
    let parent = node.parent()?;
    let message = match parent.kind() {
        "arguments" => {
            let function = parent.parent()?.child_by_field_name("function")?;
            match function.kind() {
                "member_expression" if function.child_by_field_name("object")?.kind() == "meta_property" => {
                    "`import.meta.glob` loads every file its pattern matches, and the pattern is not expanded".to_owned()
                }
                "member_expression" => {
                    "`require.resolve` names a file without loading it, and is not followed".to_owned()
                }
                "call_expression" => {
                    "`createRequire(..)(..)` is a `require` that is not followed".to_owned()
                }
                _ => return None,
            }
        }
        "variable_declarator" => {
            let alias = text(parent.child_by_field_name("name")?)?;
            if node.kind() == "identifier" {
                format!(
                    "`require` is also called `{alias}`, and calls through `{alias}` are not followed"
                )
            } else {
                format!(
                    "`{alias}` is made by `createRequire(..)`, and calls through `{alias}` are not followed"
                )
            }
        }
        _ => return None,
    };
    Some(Resolution::SkippedWith {
        reason: SkipReason::DynamicSpecifier,
        message,
    })
}

/// Whether `node`, a captured specifier, is the first argument of a `new` expression: the only
/// `new` form the query captures is `new URL(.., import.meta.url)`.
fn is_file_reference(node: tree_sitter::Node<'_>) -> bool {
    node.parent()
        .and_then(|arguments| arguments.parent())
        .is_some_and(|parent| parent.kind() == "new_expression")
}

/// Resolves the literal `written` of `new URL(written, import.meta.url)` in `importer`: the exact
/// file it names, relative to the importer, with no probing.
fn file_reference(written: &str, importer: &Path, files: &Files<'_>) -> Resolution {
    let path = strip_suffix(written);
    // why: `https:` and `data:` URLs name no repository file.
    if has_scheme(path) {
        return Resolution::Ignored;
    }
    match join_normalised(importer.parent(), path) {
        Some(target) if files.known.contains(&target) => Resolution::resolved(target),
        Some(target) if files.assets.contains(&target) => Resolution::Asset { target },
        Some(target) => {
            let shown = if target.as_os_str().is_empty() {
                ".".to_owned()
            } else {
                target.display().to_string()
            };
            let what = if has_file_at_or_below(&target, files) || target.as_os_str().is_empty() {
                "is a directory"
            } else {
                "has no file in the repository"
            };
            Resolution::SkippedWith {
                reason: SkipReason::FileReferenceMissing,
                message: format!("`{shown}` {what}"),
            }
        }
        None => Resolution::SkippedWith {
            reason: SkipReason::FileReferenceMissing,
            message: format!("`{written}` leaves the repository"),
        },
    }
}

/// Whether `path` starts with a URL scheme: a letter, then letters, digits, `+`, `-` or `.`, then `:`.
fn has_scheme(path: &str) -> bool {
    path.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}

/// Resolves the literal `written` as the specifier of an import in `importer`: the suffix, the
/// relative or bare resolution and the query kind of the module documentation, with no symbols.
pub fn specifier(written: &str, importer: &Path, files: &Files<'_>, env: &Env<'_>) -> Resolution {
    let stripped = strip_suffix(written);
    let resolution = if is_relative(stripped) {
        resolve(stripped, importer, files)
    } else {
        resolve_bare(stripped, importer, files, env)
    };
    with_query_kind(written, resolution)
}

/// `resolution` for a specifier written as `specifier`, with a source file target turned into an
/// embed when the query asks for its text or URL: a `raw`, `url` or `inline` parameter and no
/// `worker` or `sharedworker` one. Anything else is returned unchanged.
pub(super) fn with_query_kind(specifier: &str, resolution: Resolution) -> Resolution {
    let query = specifier
        .split_once('?')
        .map_or("", |(_, query)| query.split('#').next().unwrap_or_default());
    let names: Vec<&str> = query
        .split('&')
        .map(|parameter| parameter.split('=').next().unwrap_or_default())
        .collect();
    let loads_data = names
        .iter()
        .any(|name| matches!(*name, "raw" | "url" | "inline"))
        && !names
            .iter()
            .any(|name| matches!(*name, "worker" | "sharedworker"));
    match resolution {
        Resolution::Resolved { target, .. } if loads_data => Resolution::Embedded { target },
        other => other,
    }
}

/// The specifier without a bundler query or fragment: everything from the first `?`, or from the
/// first `#` that is not the first character (a leading `#` marks a package `imports` key).
pub(super) fn strip_suffix(specifier: &str) -> &str {
    let end = specifier
        .char_indices()
        .find(|&(index, c)| c == '?' || (c == '#' && index > 0))
        .map_or(specifier.len(), |(index, _)| index);
    specifier.get(..end).unwrap_or(specifier)
}

/// Resolves the relative `specifier`, written in `importer`, to a source file or an asset. A
/// specifier that is not relative is ignored here; see [`resolve_bare`]. Whatever its extension, a
/// relative specifier that names no file is unresolved.
pub fn resolve(specifier: &str, importer: &Path, files: &Files<'_>) -> Resolution {
    if !is_relative(specifier) {
        return Resolution::Ignored;
    }
    let Some(base) = join_normalised(importer.parent(), specifier) else {
        return Resolution::Unresolved;
    };
    locate(&base, specifier.ends_with('/'), files).map_or_else(
        || Resolution::UnresolvedAt { target: base },
        Found::resolution,
    )
}

/// Looks `base` up like [`resolve`] does after joining: the file itself, then the probes. `None`
/// when nothing is found. `directory_only` is a candidate written with a trailing `/`.
pub(super) fn find(base: &Path, directory_only: bool, files: &Files<'_>) -> Option<Resolution> {
    locate(base, directory_only, files).map(Found::resolution)
}

/// A repository file a candidate path names.
enum Found {
    /// A source file.
    Source(PathBuf),
    /// A file that is not source.
    Asset(PathBuf),
}

impl Found {
    fn resolution(self) -> Resolution {
        match self {
            Self::Source(target) => Resolution::resolved(target),
            Self::Asset(target) => Resolution::Asset { target },
        }
    }
}

/// Looks `base` up as a relative import would: the file itself, source before asset, then the
/// probes of [`probe`]. A path written with a trailing `/` names a directory only.
fn locate(base: &Path, directory_only: bool, files: &Files<'_>) -> Option<Found> {
    if !directory_only {
        if files.known.contains(base) {
            return Some(Found::Source(base.to_path_buf()));
        }
        if files.assets.contains(base) {
            return Some(Found::Asset(base.to_path_buf()));
        }
    }
    probe(base, directory_only, files.known).map(Found::Source)
}

/// The resolution of `specifier`, which names a workspace package or a linked dependency: the first
/// file of its entry, else a skipped reference that says why nothing was found, so the import is
/// never silently lost.
fn workspace_entry(specifier: &str, entry: workspace::Entry, files: &Files<'_>) -> Resolution {
    match entry {
        workspace::Entry::Paths {
            candidates,
            what,
            dir,
        } => first_found(&candidates, files).map_or_else(
            || Resolution::SkippedAt {
                reason: SkipReason::WorkspaceEntryMissing,
                message: format!(
                    "{what} has no source file for `{specifier}`: its entry is not in the repository (a build output?); `outDir` and `rootDir` in its tsconfig.json map the output to the sources"
                ),
                target: dir,
            },
            Found::resolution,
        ),
        workspace::Entry::Missing { message, dir } => match dir {
            Some(target) => Resolution::SkippedAt {
                reason: SkipReason::WorkspaceEntryMissing,
                message,
                target,
            },
            None => Resolution::SkippedWith {
                reason: SkipReason::WorkspaceEntryMissing,
                message,
            },
        },
    }
}

/// Resolves a non-relative `specifier` written in `importer`.
///
/// Through the alias configuration that governs `importer`, each candidate path is probed like a
/// relative import: exact, appended extensions, the JavaScript to TypeScript mapping and directory
/// index files. The first that names a known file wins. Then a workspace package of that name, or
/// for a `#` specifier the `imports` of the nearest `package.json`, gets its turn: it resolves. A
/// specifier that a `paths` pattern or an `imports` key matches and that finds no file is an alias:
/// skipped as [`SkipReason::AliasTargetMissing`] when nothing lies at or below its target, else
/// ignored. A virtual module is ignored. Anything else is a package
/// use: stdlib for a Node builtin, third party otherwise, which is also skipped as undeclared when no
/// `package.json` at or above the importer declares it.
fn resolve_bare(specifier: &str, importer: &Path, files: &Files<'_>, env: &Env<'_>) -> Resolution {
    let config = governing(env, importer);
    if let Some(found) = config.and_then(|config| first_found(&config.candidates(specifier), files))
    {
        return found.resolution();
    }
    if let Some(resolution) = vite_alias(specifier, importer, files, env) {
        return resolution;
    }
    let mut miss = config
        .filter(|config| config.matches(specifier))
        .map(|config| {
            let target = config.first_target(specifier);
            alias_miss(" (tsconfig `paths`)", specifier, target, files)
        });
    if specifier.starts_with('#') {
        if let Some(candidates) = env.workspaces.imports_candidates(specifier, importer) {
            if let Some(found) = first_found(&candidates, files) {
                return found.resolution();
            }
            let target = candidates.first().map(|candidate| candidate.path.clone());
            let imports = alias_miss(" (package `imports`)", specifier, target, files);
            // why: a `paths` miss comes first in resolution order, but a silent one never hides a skip.
            miss = match miss {
                Some(held) if held != Resolution::Ignored => Some(held),
                _ => Some(imports),
            };
        }
    } else if let Some(entry) = env.workspaces.entry(specifier, importer) {
        return workspace_entry(specifier, entry, files);
    }
    if let Some(miss) = miss {
        return miss;
    }
    let declared = importer.parent().is_some_and(|dir| {
        dir.ancestors().any(|ancestor| {
            env.packages
                .get(ancestor)
                .is_some_and(|names| names.contains(package_name(specifier)))
        })
    });
    if is_virtual(specifier) {
        return Resolution::Ignored;
    }
    if is_builtin(specifier) {
        let module = specifier.strip_prefix("node:").unwrap_or(specifier);
        let module = module.split('/').next().unwrap_or(module);
        return Resolution::Package {
            name: format!("node:{module}"),
            kind: PackageKind::Stdlib,
        };
    }
    let name = package_name(specifier);
    match (is_package_name(name), declared) {
        (true, true) => Resolution::Package {
            name: name.to_owned(),
            kind: PackageKind::ThirdParty,
        },
        (true, false) => Resolution::UndeclaredPackage {
            name: name.to_owned(),
            message: None,
        },
        // why: a URL, an absolute path or a `#` key names no package, but it is still not followable.
        (false, _) => Resolution::Skipped(SkipReason::UndeclaredPackage),
    }
}

/// Whether `name`, the package part of a bare specifier, can be an npm package name: it starts with
/// a letter, a digit, `@`, `_` or `$` and holds no `:`.
fn is_package_name(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|first| first.is_alphanumeric() || matches!(first, '@' | '_' | '$'))
        && !name.contains(':')
}

/// Whether `specifier` names a Vite virtual module, one a build plugin generates: `virtual:` and
/// the `\0` prefix of Rollup. No repository file or package is behind it.
fn is_virtual(specifier: &str) -> bool {
    specifier.starts_with("virtual:") || specifier.starts_with('\0')
}

/// What the Vite `resolve.alias` entries say about `specifier` written in `importer`, or `None`
/// when no entry matches. The configs at or above the importer are tried nearest first and the
/// first entry that matches decides: its target, with the rest of the specifier, resolves like a
/// relative path; when it finds no file the target either exists in the repository (an alias with
/// no file behind it, ignored) or does not (skipped, see [`Resolution::AliasTargetMissing`]).
fn vite_alias(
    specifier: &str,
    importer: &Path,
    files: &Files<'_>,
    env: &Env<'_>,
) -> Option<Resolution> {
    let (alias, rest) = importer.parent()?.ancestors().find_map(|dir| {
        env.vite_aliases
            .get(dir)?
            .iter()
            .find_map(|alias| Some((alias, alias.rest(specifier)?)))
    })?;
    let relative = rest.trim_start_matches('/');
    let Some(base) = join_normalised(Some(&alias.target), relative) else {
        return Some(Resolution::Ignored);
    };
    let found = locate(&base, rest.ends_with('/') && !relative.is_empty(), files);
    Some(match found {
        Some(found) => found.resolution(),
        None if has_file_at_or_below(&alias.target, files) => Resolution::Ignored,
        None => Resolution::AliasTargetMissing {
            alias: alias.key.clone(),
            target: alias.target.clone(),
        },
    })
}

/// The resolution of a specifier that a `paths` pattern or an `imports` key matches and that finds
/// no file, `target` being the first path it names before probing: skipped as an alias whose
/// target is missing when no known file is at or below it, else silent.
fn alias_miss(
    origin: &str,
    specifier: &str,
    target: Option<PathBuf>,
    files: &Files<'_>,
) -> Resolution {
    match target {
        Some(target) if !has_file_at_or_below(&target, files) => Resolution::SkippedAt {
            reason: SkipReason::AliasTargetMissing,
            message: format!(
                "alias `{specifier}`{origin} points to `{}`, which has no file in the repository",
                target.display()
            ),
            target,
        },
        _ => Resolution::Ignored,
    }
}

/// Whether a known file, source, excluded or asset, is `path` or lies below it.
fn has_file_at_or_below(path: &Path, files: &Files<'_>) -> bool {
    [files.known, files.assets].iter().any(|set| {
        set.range(path.to_path_buf()..)
            .next()
            .is_some_and(|first| first.starts_with(path))
    })
}

/// The alias configuration that governs `importer`: walking up from its directory, the first
/// directory whose solution-style config references a project that includes `importer`, or that
/// holds a config of its own.
fn governing<'a>(env: &Env<'a>, importer: &Path) -> Option<&'a AliasConfig> {
    importer.parent()?.ancestors().find_map(|dir| {
        let referenced = env
            .projects
            .get(dir)
            .and_then(|projects| projects.iter().find(|project| project.includes(importer)))
            .map(Project::config);
        referenced.or_else(|| env.aliases.get(dir))
    })
}

/// The first of `candidates`, in order, that names a repository file.
fn first_found(candidates: &[Candidate], files: &Files<'_>) -> Option<Found> {
    candidates
        .iter()
        .find_map(|candidate| locate(&candidate.path, candidate.directory_only, files))
}

fn is_relative(specifier: &str) -> bool {
    specifier == "."
        || specifier == ".."
        || specifier.starts_with("./")
        || specifier.starts_with("../")
}

fn probe(base: &Path, directory_only: bool, known: &BTreeSet<PathBuf>) -> Option<PathBuf> {
    let as_file = if directory_only {
        Vec::new()
    } else {
        file_candidates(base)
    };
    let as_index = SOURCE_EXTENSIONS
        .iter()
        .map(|extension| base.join("index").with_extension(extension));
    as_file
        .into_iter()
        .chain(as_index)
        .find(|candidate| known.contains(candidate))
}

fn file_candidates(base: &Path) -> Vec<PathBuf> {
    let mut candidates = vec![base.to_path_buf()];
    candidates.extend(
        SOURCE_EXTENSIONS
            .iter()
            .map(|extension| append_extension(base, extension)),
    );
    let written = base.extension().and_then(|extension| extension.to_str());
    if let Some((_, replacements)) = JS_TO_TS.iter().find(|(js, _)| Some(*js) == written) {
        candidates.extend(
            replacements
                .iter()
                .map(|extension| base.with_extension(extension)),
        );
    }
    candidates
}

/// Appends rather than replaces, so `user.service` probes `user.service.ts`.
fn append_extension(base: &Path, extension: &str) -> PathBuf {
    let mut name = OsString::from(base.as_os_str());
    name.push(".");
    name.push(extension);
    PathBuf::from(name)
}
