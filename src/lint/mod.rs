//! Reconciles the code graph against the contract and produces violations.
//!
//! The pure core is [`reconcile`]: three in-memory views in, a [`LintReport`] out. [`run`] is the
//! thin shell that reads the contract, scans ownership, extracts imports and calls it. [`observe`]
//! is its sibling that also hands back what it read, for the commands that present the architecture
//! or compare contracts, which live in `views`.

mod bare_comment;
mod budget;
mod facade;
mod interface;
mod isolation;
mod layers;
mod observe;
mod packages;
mod reconcile;
mod rules;
mod siblings;
mod undrawable;

#[cfg(test)]
mod alias_tests;
#[cfg(test)]
mod boundary_edge_tests;
#[cfg(test)]
mod each_tests;
#[cfg(test)]
mod excluded_tests;
#[cfg(test)]
mod fixtures;
#[cfg(test)]
mod nested_tests;
#[cfg(test)]
mod open_order_tests;
#[cfg(test)]
mod package_tests;
#[cfg(test)]
mod resolution_tests;
#[cfg(test)]
mod test_edge_tests;
#[cfg(test)]
mod test_site_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod type_edge_tests;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::code::{Language, Ownership, PackageUse, Symbol};
use crate::contract::{Contract, DEFAULT_CONTRACT, Edge, NodeId};
use crate::diagram::{self, DiagramError};
use crate::ownership::{self, OwnershipError};
use crate::reading::imports::{self, ImportsError};
use crate::results::{BlindSpots, InterfaceEntry, LintReport, NodeBudget, PackageSummary, Site};

pub use observe::{observed_edges, observed_symbols};
pub use reconcile::{boundary_seen, reconcile};

/// Settings for [`run`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintOptions {
    /// Path of the contract, relative to the repository root.
    pub contract: PathBuf,
}

impl Default for LintOptions {
    fn default() -> Self {
        Self {
            contract: PathBuf::from(DEFAULT_CONTRACT),
        }
    }
}

/// Everything that can stop a lint from producing a report. A report with violations is not one.
///
/// A variant's message names only its own context. The cause is reachable through `source()`.
#[derive(Debug, Error)]
pub enum LintError {
    /// The contract file could not be read.
    #[error("cannot read {}", path.display())]
    Io {
        /// The contract path as given in the options.
        path: PathBuf,
        /// The underlying error.
        source: io::Error,
    },
    /// The contract file is not valid.
    #[error("{}", path.display())]
    Diagram {
        /// The contract path as given in the options.
        path: PathBuf,
        /// What is wrong with it, including the line.
        source: DiagramError,
    },
    /// Scanning ownership failed.
    #[error(transparent)]
    Ownership(#[from] OwnershipError),
    /// Extracting imports failed.
    #[error(transparent)]
    Imports(#[from] ImportsError),
}

/// Everything one scan of a repository found: the inputs of the lint and its result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    /// The parsed contract.
    pub contract: Contract,
    /// Who owns which file.
    pub ownership: Ownership,
    /// Edges code realises with their import sites, declared or not.
    pub observed: BTreeMap<Edge, Vec<Site>>,
    /// Every node with a `%% budget` line, with its limits and what it has now.
    pub budgets: BTreeMap<NodeId, NodeBudget>,
    /// The interface of every node that code outside uses, see "Budgets" in the design.
    pub interfaces: BTreeMap<NodeId, Vec<InterfaceEntry>>,
    /// The symbols the imports behind each observed edge use.
    pub symbols: BTreeMap<Edge, BTreeSet<Symbol>>,
    /// The packages each declared node's files use, as `views` fills them in.
    pub packages: BTreeMap<NodeId, Vec<PackageSummary>>,
    /// Every package use of every source file, by file, for the commands that explain one file.
    pub package_uses: BTreeMap<PathBuf, Vec<PackageUse>>,
    /// The lint result for the same scan.
    pub report: LintReport,
    /// Everything the scan could not see: unread, excluded and ignored files, skipped references
    /// and unresolved imports, each with the node it belongs to.
    pub blind_spots: BlindSpots,
}

/// Reads and parses the contract at `contract`, relative to the repository root `root`.
///
/// # Errors
/// Fails when the file cannot be read or is not a valid contract.
pub fn read_contract(root: &Path, contract: &Path) -> Result<Contract, LintError> {
    let source = fs::read_to_string(root.join(contract)).map_err(|source| LintError::Io {
        path: contract.to_path_buf(),
        source,
    })?;
    parse_contract(&source, contract)
}

/// Parses contract text that is already in memory; `contract` names it in errors.
///
/// # Errors
/// Fails when the text is not a valid contract.
pub fn parse_contract(source: &str, contract: &Path) -> Result<Contract, LintError> {
    diagram::parse(source).map_err(|source| LintError::Diagram {
        path: contract.to_path_buf(),
        source,
    })
}

/// Scans `root` for ownership the way a lint does.
///
/// # Errors
/// The scan fails.
// why: a contract with `%% map` lines decides ownership alone, so `.arch` files are not read.
pub fn scan_ownership(
    root: &Path,
    contract_path: &Path,
    contract: &Contract,
) -> Result<Ownership, LintError> {
    Ok(ownership::Mechanism::of(contract_path, &contract.maps).scan(root)?)
}

/// Lints the repository at `root` against the contract named by `options`.
///
/// # Errors
/// Fails when the contract cannot be read or parsed, or ownership or import extraction fails.
pub fn run(root: &Path, options: &LintOptions) -> Result<LintReport, LintError> {
    observe(root, options).map(|observation| observation.report)
}

/// Scans the repository at `root` once and returns what [`run`] would report together with the
/// contract, ownership and observed edges it was computed from.
///
/// # Errors
/// The same as [`run`].
pub fn observe(root: &Path, options: &LintOptions) -> Result<Observation, LintError> {
    let contract = read_contract(root, &options.contract)?;
    observe_contract(root, options, contract)
}

/// Like [`observe`], for contract text the caller already holds, such as an unsaved proposal.
/// `options.contract` still names the contract in findings and decides which file the scan skips.
///
/// # Errors
/// The same as [`run`].
pub fn observe_source(
    root: &Path,
    options: &LintOptions,
    source: &str,
) -> Result<Observation, LintError> {
    observe_contract(root, options, parse_contract(source, &options.contract)?)
}

fn observe_contract(
    root: &Path,
    options: &LintOptions,
    contract: Contract,
) -> Result<Observation, LintError> {
    let ownership = scan_ownership(root, &options.contract, &contract)?;
    let owners = ownership::Mechanism::of(&options.contract, &contract.maps).owners();

    // why: files of unsupported languages are skipped here, so only extractable sources are read.
    let files: BTreeMap<PathBuf, Language> = ownership
        .owners
        .keys()
        .chain(&ownership.unmapped)
        .filter_map(|path| Some((path.clone(), ownership::language_in(root, path)?)))
        .collect();
    let assets: BTreeSet<PathBuf> = ownership
        .asset_owners
        .keys()
        .chain(&ownership.asset_unmapped)
        .cloned()
        .collect();
    // why: a folded entry file is never read as owned source, but an import can still name it.
    let excluded: BTreeSet<PathBuf> = ownership
        .excluded
        .values()
        .flatten()
        .chain(&ownership.folded)
        .cloned()
        .collect();
    let mut imports = imports::collect_with_facades(
        root,
        &files,
        &assets,
        &ownership.asset_unmapped,
        &excluded,
        &facade::files(&contract, &ownership),
    )?;
    let owner_of = |path: &Path| owners.owner(path, &ownership.tag_dirs);

    // why: an alias to a build output has no file, so the edges are computed against an ownership
    // why: that also owns those target paths; the ownership reported stays the scanned one.
    let edge_ownership =
        observe::alias_to_build_outputs(&contract, &ownership, &mut imports, owner_of);
    let mut report = reconcile(&contract, &edge_ownership, &imports, &options.contract);
    let observed = observed_edges(&contract, &edge_ownership, &imports);
    // why: budgets read line counts, which the pure core cannot, so their findings join its report here.
    let interfaces = interface::interfaces(&contract, &edge_ownership, &imports);
    let budgets = budget::measure(&contract, &ownership, &observed, &interfaces, |path| {
        ownership::line_count(root, path)
    });
    report
        .violations
        .extend(budget::findings(&budgets, &options.contract));
    report.violations.extend(facade::findings(
        &contract,
        &ownership,
        &imports,
        &options.contract,
    ));
    report
        .violations
        .extend(facade::without_exports(&contract, &options.contract));
    report
        .violations
        .extend(bare_comment::findings(&contract, &options.contract));
    report
        .violations
        .extend(undrawable::findings(&contract, &options.contract));
    report.violations.sort();
    report.violations.dedup();
    let symbols = observed_symbols(&contract, &edge_ownership, &imports);
    let undeclared = observe::undeclared_owners(&contract, &ownership, &imports);
    let blind_spots = BlindSpots::build(
        &ownership,
        owner_of,
        |path| Some(ownership::line_count(root, path)),
        imports
            .values()
            .flat_map(|found| &found.skipped)
            .chain(&undeclared),
        imports.values().flat_map(|found| &found.unresolved),
    );
    let packages = packages::node_packages(&contract, &ownership, &imports);
    let package_uses = imports
        .iter()
        .filter(|(_, found)| !found.packages.is_empty())
        .map(|(file, found)| (file.clone(), found.packages.clone()))
        .collect();
    Ok(Observation {
        contract,
        ownership,
        observed,
        budgets,
        interfaces,
        symbols,
        packages,
        package_uses,
        report,
        blind_spots,
    })
}
