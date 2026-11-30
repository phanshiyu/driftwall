//! The built-in architectures, and how far a repository is from each one.
//!
//! A style is data (see `catalogue`): roles, the directory names that identify them, and the arrows
//! between them. [`suggest`] reads the repository once, writes every style as a contract in
//! memory, lints each against that one reading and ranks the styles by the work left. `write`
//! writes one of them. The contract holds only the style's own arrows: what the code does that the
//! style does not allow is a lint finding, never a declared arrow.

mod catalogue;
mod design;
mod matching;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::contract::NodeId;
use crate::lint::{self, LintError, LintOptions, Observation, Repository};
use crate::ownership::OwnershipError;
use crate::results::{RoleGlobs, Severity, StyleFit, StyleWritten, Suggestion, ViolationKind};

use catalogue::{SHARED, STYLES, Style, TESTS};
use design::Design;

/// How many roles of a style must match a file for the style to apply.
const ROLES_TO_APPLY: usize = 2;

/// Everything that can stop [`suggest`] or `write`.
#[derive(Debug, Error)]
pub enum StylesError {
    /// The repository could not be read, or a generated contract could not be linted.
    #[error(transparent)]
    Lint(#[from] LintError),
    /// The style is not in the catalogue.
    #[error("unknown style `{id}`; the styles are: {known}")]
    Unknown {
        /// What was asked for.
        id: String,
        /// The ids of the catalogue, comma separated.
        known: String,
    },
    /// The contract exists and would be overwritten.
    #[error("refusing to overwrite existing files (use --force): {}", path.display())]
    Conflict {
        /// The contract path, relative to the root.
        path: PathBuf,
    },
    /// The contract could not be written.
    #[error("cannot write {}", path.display())]
    Io {
        /// The path that failed.
        path: PathBuf,
        /// The underlying error.
        source: io::Error,
    },
}

/// A style measured: how it fits and the contract that was scored.
struct Measured {
    fit: StyleFit,
    text: String,
}

/// The ids of the styles, in the order they are offered.
pub fn ids() -> impl Iterator<Item = &'static str> {
    STYLES.iter().map(|style| style.id)
}

/// Measures every style against the repository at `root`, which is read once. Writes nothing.
///
/// # Errors
/// The repository cannot be read.
pub fn suggest(root: &Path) -> Result<Suggestion, StylesError> {
    let mut repository = Repository::read(root)?;
    let mut fits = Vec::new();
    for style in &STYLES {
        fits.push(measure(&mut repository, style)?.fit);
    }
    Ok(rank(fits))
}

/// Writes the style `id` as the contract `contract` (relative to `root`).
///
/// Returns how the repository fits it. A repository without source files gets the design of the
/// style with every arrow dotted and no `%% map` line.
///
/// # Errors
/// The style is unknown, the contract exists and `force` is not set, the repository cannot be
/// read, or the contract cannot be written.
pub fn write(
    root: &Path,
    id: &str,
    contract: &Path,
    force: bool,
) -> Result<StyleWritten, StylesError> {
    let style = catalogue::style(id).ok_or_else(|| StylesError::Unknown {
        id: id.to_owned(),
        known: ids().collect::<Vec<_>>().join(", "),
    })?;
    let target = root.join(contract);
    if !force && fs::symlink_metadata(&target).is_ok() {
        return Err(StylesError::Conflict {
            path: contract.to_path_buf(),
        });
    }
    let mut repository = Repository::read(root)?;
    let Measured { fit, text } = measure(&mut repository, style)?;
    let written = lint::parse_contract(&text, contract)?;
    let io_error = |source| StylesError::Io {
        path: target.clone(),
        source,
    };
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(io_error)?;
    }
    fs::write(&target, &text).map_err(io_error)?;
    Ok(StyleWritten {
        contract: contract.to_path_buf(),
        fit,
        nodes: written.nodes.len(),
        edges: written.edges.len() + written.boundary_edges.len(),
        map_lines: written.maps.len(),
    })
}

/// The styles that apply by the work they leave, then those that do not. The sort is stable, so
/// ties keep the order of the catalogue.
fn rank(mut styles: Vec<StyleFit>) -> Suggestion {
    styles.sort_by_key(|fit| (!fit.applies, fit.work));
    let best = styles
        .iter()
        .find(|fit| fit.applies)
        .map(|fit| fit.id.clone());
    Suggestion { styles, best }
}

/// How many of a style's own roles have files: each module of the container counts as one, since
/// each is a node of the design. The common roles do not count, as nearly every repository has
/// shared code and tests and they say nothing about its shape.
fn own_roles<'a>(
    found: impl IntoIterator<Item = &'a &'static str>,
    container: Option<&str>,
    modules: usize,
) -> usize {
    let plain = found
        .into_iter()
        .filter(|role| ![SHARED, TESTS].contains(role) && container != Some(**role))
        .count();
    plain + modules
}

/// Whether `found` roles of its own with files are enough for a style to apply.
const fn applies(found: usize) -> bool {
    found >= ROLES_TO_APPLY
}

/// Writes `style` as a contract for the repository, in two passes over one reading of the code.
///
/// Pass one draws every arrow dotted. Pass two draws solid the arrows pass one reported as
/// realised, so it holds no stale or realised-planned finding, and it is the contract that is
/// scored and written.
fn measure(repository: &mut Repository, style: &'static Style) -> Result<Measured, StylesError> {
    let mut globs = matching::globs_of(style, repository.sources());
    loop {
        let design = Design::new(style, &globs, Vec::new());
        let dotted = BTreeSet::new();
        let modules = match modules_of(repository, style, &design) {
            Ok(modules) => modules,
            Err(StylesError::Lint(LintError::Ownership(OwnershipError::InvalidModule {
                ..
            }))) => {
                // why: a directory of the container has a name no node id can hold, so the
                // why: container cannot be written; the style is judged without it.
                globs.retain(|role, _| container_of(style).is_none_or(|id| id != *role));
                continue;
            }
            Err(error) => return Err(error),
        };
        let fits = applies(own_roles(globs.keys(), container_of(style), modules.len()));
        if !fits && repository.sources().is_empty() {
            return Ok(Measured {
                text: design.text(&dotted),
                fit: fit_of(style, &globs, None),
            });
        }
        let design = if fits {
            design.with_modules(modules)
        } else {
            design
        };
        let first = observe(repository, &design.text(&dotted))?;
        let realised: BTreeSet<String> = first
            .report
            .violations
            .iter()
            .filter(|found| found.kind == ViolationKind::PlannedRealized)
            .map(|found| found.key.clone())
            .collect();
        let text = design.text(&realised);
        let scored = if fits {
            Some(observe(repository, &text)?)
        } else {
            None
        };
        return Ok(Measured {
            fit: fit_of(style, &globs, scored.as_ref()),
            text,
        });
    }
}

/// The id of the container role of `style`, when it has one.
fn container_of(style: &Style) -> Option<&'static str> {
    style
        .every_role()
        .find(|role| role.container.is_some())
        .map(|role| role.id)
}

/// The nodes of the modules of the container: exactly the ones a lint of the contract derives,
/// because the ownership scan that derives them is the one `lint` runs.
fn modules_of(
    repository: &Repository,
    style: &Style,
    design: &Design,
) -> Result<Vec<NodeId>, StylesError> {
    if container_of(style).is_none() {
        return Ok(Vec::new());
    }
    let options = LintOptions::default();
    let contract = lint::parse_contract(&design.text(&BTreeSet::new()), &options.contract)?;
    let ownership = repository.ownership(&options.contract, &contract)?;
    let names: BTreeSet<&str> = ownership
        .tags
        .iter()
        .map(|(_, name)| name.as_str())
        .collect();
    Ok(names
        .into_iter()
        .filter_map(|name| NodeId::new(name).ok())
        .collect())
}

/// Lints `repository` against the contract `text`.
fn observe(repository: &mut Repository, text: &str) -> Result<Observation, StylesError> {
    let options = LintOptions::default();
    let contract = lint::parse_contract(text, &options.contract)?;
    Ok(repository.observe(&options, contract)?)
}

/// How the repository fits `style`, from the second pass when the style applies.
fn fit_of(
    style: &Style,
    globs: &BTreeMap<&'static str, Vec<String>>,
    scored: Option<&Observation>,
) -> StyleFit {
    let roles: Vec<RoleGlobs> = style
        .every_role()
        .map(|role| RoleGlobs {
            id: role.id.to_owned(),
            globs: globs.get(role.id).cloned().unwrap_or_default(),
        })
        .collect();
    let missing = roles
        .iter()
        .filter(|role| role.globs.is_empty() && role.id != TESTS)
        .map(|role| role.id.clone())
        .collect();
    let mut findings_by_kind: BTreeMap<ViolationKind, usize> = BTreeMap::new();
    let (mut problems, mut to_place) = (0, 0);
    for found in scored.iter().flat_map(|seen| &seen.report.violations) {
        *findings_by_kind.entry(found.kind).or_default() += 1;
        if found.kind == ViolationKind::UnmappedFile {
            to_place += 1;
        } else if found.severity == Severity::Error {
            problems += 1;
        }
    }
    StyleFit {
        id: style.id.to_owned(),
        title: style.title.to_owned(),
        summary: style.summary.to_owned(),
        applies: scored.is_some(),
        problems: scored.map(|_| problems),
        to_place: scored.map(|_| to_place),
        work: scored.map(|_| problems + to_place),
        roles,
        missing,
        findings_by_kind,
    }
}

#[cfg(test)]
mod tests;
