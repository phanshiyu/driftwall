//! A repository read once, so any number of contracts can be linted against it.
//!
//! [`Repository::observe`] is the one place a lint is computed: [`observe`](super::observe),
//! [`observe_source`](super::observe_source) and the suggestions of `styles` all go through it.
//! What the contract cannot change is read once and kept: the walk, the language of each file and
//! the extracted imports.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::code::{ImportKind, Language, Ownership, SkipReason};
use crate::contract::Contract;
use crate::ownership::{self, Survey};
use crate::reading::imports::{self, Facades, FileImports};
use crate::results::{BlindSpots, LintReport};

use super::{
    LintError, LintOptions, Observation, bare_comment, budget, facade, interface, observe,
    packages, reconcile, undrawable,
};

/// The imports of every source file and what they were read with.
#[derive(Debug, Clone)]
struct Reading {
    /// The non-source files no node owned: a Rust embed of one is skipped, not an edge.
    unowned: BTreeSet<PathBuf>,
    /// The facade files the re-exports stop at.
    facades: Facades,
    imports: BTreeMap<PathBuf, FileImports>,
    /// The non-source files some file may embed. Ownership of any other changes no import.
    embeddable: BTreeSet<PathBuf>,
}

impl Reading {
    /// Whether these imports are the ones a read with `facades` and `unowned` would give: the
    /// facades are the same, and so is the ownership of every file that is embedded.
    fn serves(&self, facades: &Facades, unowned: &BTreeSet<PathBuf>) -> bool {
        &self.facades == facades
            && self
                .embeddable
                .iter()
                .all(|asset| self.unowned.contains(asset) == unowned.contains(asset))
    }
}

/// The non-source files among `assets` that `imports` embed or may embed.
///
/// An embed that was followed is a resolved import of kind embed. One that was skipped names a file
/// that is not known: the file it means has the last name of the written path, so every asset with
/// that name may be it.
fn embeddable(
    imports: &BTreeMap<PathBuf, FileImports>,
    assets: &BTreeSet<PathBuf>,
) -> BTreeSet<PathBuf> {
    let skipped: BTreeSet<&OsStr> = imports
        .values()
        .flat_map(|found| &found.skipped)
        .filter(|skip| skip.reason == SkipReason::EmbedNonSource)
        .filter_map(|skip| Path::new(&skip.specifier).file_name())
        .collect();
    let followed: BTreeSet<&PathBuf> = imports
        .values()
        .flat_map(|found| &found.resolved)
        .filter(|import| import.kind == ImportKind::Embed)
        .map(|import| &import.target)
        .collect();
    assets
        .iter()
        .filter(|asset| {
            followed.contains(asset) || asset.file_name().is_some_and(|name| skipped.contains(name))
        })
        .cloned()
        .collect()
}

/// A repository whose files were walked and read once.
#[derive(Debug, Clone)]
pub struct Repository {
    survey: Survey,
    languages: BTreeMap<PathBuf, Language>,
    readings: Vec<Reading>,
}

impl Repository {
    /// Walks the repository at `root` and finds the language of each source file.
    ///
    /// # Errors
    /// The walk fails.
    pub fn read(root: &Path) -> Result<Self, LintError> {
        let survey = Survey::read(root)?;
        let languages = survey
            .sources()
            .iter()
            .filter_map(|path| Some((path.clone(), ownership::language_in(root, path)?)))
            .collect();
        Ok(Self {
            survey,
            languages,
            readings: Vec::new(),
        })
    }

    /// The source files of the repository, relative to its root and sorted.
    #[must_use]
    pub fn sources(&self) -> &[PathBuf] {
        self.survey.sources()
    }

    /// Who owns each file under `contract`, as a lint decides it.
    ///
    /// # Errors
    /// A glob ties for a file, or a module rule derives a name that is no node id.
    pub fn ownership(
        &self,
        contract_path: &Path,
        contract: &Contract,
    ) -> Result<Ownership, LintError> {
        Ok(ownership::Mechanism::of(contract_path, &contract.maps).scan_in(&self.survey)?)
    }

    /// What a lint of this repository against `contract` finds, with what it was computed from.
    /// `options.contract` names the contract in findings and decides which file the scan skips.
    ///
    /// # Errors
    /// The scan or the import extraction fails.
    pub fn observe(
        &mut self,
        options: &LintOptions,
        contract: Contract,
    ) -> Result<Observation, LintError> {
        let root = self.survey.root().to_path_buf();
        let ownership = self.ownership(&options.contract, &contract)?;
        let owners = ownership::Mechanism::of(&options.contract, &contract.maps).owners();

        // why: files of unsupported languages are skipped here, so only extractable sources are read.
        let files: BTreeMap<PathBuf, Language> = ownership
            .owners
            .keys()
            .chain(&ownership.unmapped)
            .filter_map(|path| Some((path.clone(), *self.languages.get(path)?)))
            .collect();
        let facades = facade::files(&contract, &ownership);
        let mut imports = self.imports(&root, &ownership, &facades)?;
        imports.retain(|path, _| files.contains_key(path));
        let owner_of = |path: &Path| owners.owner(path, &ownership.tag_dirs);

        // why: git-ignored files are never walked, so an import of one is judged by the ignore files, not the disk.
        let mut git = self.survey.git_ignores();
        observe::ignored_targets(&mut imports, |path, is_dir| git.ignores(path, is_dir));
        // why: a build output has no file, so the edges are computed against an ownership
        // why: that also owns those target paths; the ownership reported stays the scanned one.
        let edge_ownership =
            observe::build_output_edges(&contract, &ownership, &mut imports, owner_of);
        let mut report = reconcile(&contract, &edge_ownership, &imports, &options.contract);
        let observed = super::observed_edges(&contract, &edge_ownership, &imports);
        // why: budgets read line counts, which the pure core cannot, so their findings join its report here.
        let interfaces = interface::interfaces(&contract, &edge_ownership, &imports);
        let budgets = budget::measure(&contract, &ownership, &observed, &interfaces, |path| {
            ownership::line_count(&root, path)
        });
        extend_findings(
            &mut report,
            &contract,
            &ownership,
            &imports,
            options,
            &budgets,
        );
        let symbols = super::observed_symbols(&contract, &edge_ownership, &imports);
        let undeclared = observe::undeclared_owners(&contract, &ownership, &imports);
        let blind_spots = BlindSpots::build(
            &ownership,
            owner_of,
            |path| Some(ownership::line_count(&root, path)),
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

    /// The imports of every source file read with `facades` and with the assets `ownership`
    /// leaves unowned: those of an earlier call when they would be the same.
    fn imports(
        &mut self,
        root: &Path,
        ownership: &Ownership,
        facades: &Facades,
    ) -> Result<BTreeMap<PathBuf, FileImports>, LintError> {
        let unowned = &ownership.asset_unmapped;
        if let Some(kept) = self
            .readings
            .iter()
            .find(|kept| kept.serves(facades, unowned))
        {
            return Ok(kept.imports.clone());
        }
        let assets: BTreeSet<PathBuf> = ownership
            .asset_owners
            .keys()
            .chain(&ownership.asset_unmapped)
            .cloned()
            .collect();
        // why: a folded entry file is never read as owned source, but an import can still name it.
        let excluded: BTreeSet<PathBuf> = ownership.excluded.values().flatten().cloned().collect();
        let imports = imports::collect_with_facades(
            root,
            &self.languages,
            &assets,
            unowned,
            &excluded,
            facades,
        )?;
        self.readings.push(Reading {
            unowned: unowned.clone(),
            facades: facades.clone(),
            embeddable: embeddable(&imports, &assets),
            imports: imports.clone(),
        });
        Ok(imports)
    }
}

/// Adds the findings that need more than the pure core: budgets, facades, bare comments and
/// undrawable ids, then orders them.
fn extend_findings(
    report: &mut LintReport,
    contract: &Contract,
    ownership: &Ownership,
    imports: &BTreeMap<PathBuf, FileImports>,
    options: &LintOptions,
    budgets: &BTreeMap<crate::contract::NodeId, crate::results::NodeBudget>,
) {
    report
        .violations
        .extend(budget::findings(budgets, &options.contract));
    report.violations.extend(facade::findings(
        contract,
        ownership,
        imports,
        &options.contract,
    ));
    report
        .violations
        .extend(facade::without_exports(contract, &options.contract));
    report
        .violations
        .extend(bare_comment::findings(contract, &options.contract));
    report
        .violations
        .extend(undrawable::findings(contract, &options.contract));
    report.violations.sort();
    report.violations.dedup();
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::lint::{observe_source, parse_contract};

    const MAPS: &str = "  %% map a: src/a/\n  %% map b: src/b/\n";

    #[test]
    fn one_reading_serves_any_number_of_contracts_with_the_findings_of_a_lint_of_each() {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in [
            (
                "src/a/x.ts",
                "import { y } from '../b/y';\nexport const x = y;\n",
            ),
            ("src/b/y.ts", "export const y = 1;\n"),
        ] {
            let full = dir.path().join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, text).unwrap();
        }
        let options = LintOptions::default();
        let mut repository = Repository::read(dir.path()).unwrap();
        assert_eq!(repository.sources().len(), 2);
        for arrow in ["a --> b", "", "a -.-> b", "b --> a", "a --> b"] {
            let text = format!("flowchart LR\n  a\n  b\n  {arrow}\n{MAPS}");
            let contract = parse_contract(&text, &options.contract).unwrap();
            let shared = repository.observe(&options, contract).unwrap();
            let alone = observe_source(dir.path(), &options, &text).unwrap();
            assert_eq!(shared, alone, "{text}");
        }
    }
}
