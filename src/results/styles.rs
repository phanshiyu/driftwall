//! How well each built-in architecture fits a repository.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Serialize;

use super::ViolationKind;

/// The files a role of a style owns, as `%% map` globs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RoleGlobs {
    /// The role, which is also its node id.
    pub id: String,
    /// The globs that map files to it, sorted. Empty when no file matches.
    pub globs: Vec<String>,
}

/// One style and how far the repository is from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StyleFit {
    /// The id that `driftwall init --style` takes.
    pub id: String,
    /// The name of the style.
    pub title: String,
    /// What the style says, in one line.
    pub summary: String,
    /// Whether at least two of its roles match a file. The numbers below are `None` when not.
    pub applies: bool,
    /// Findings of severity error, `unmapped-file` aside, once the style is written as a contract.
    pub problems: Option<usize>,
    /// Source files no role of the style claims.
    pub to_place: Option<usize>,
    /// `problems` plus `to_place`: what ranks the styles.
    pub work: Option<usize>,
    /// Every role of the style in catalogue order, with the globs that map files to it.
    pub roles: Vec<RoleGlobs>,
    /// The roles no file matches, `tests` aside.
    pub missing: Vec<String>,
    /// How many findings of each kind the written contract has.
    pub findings_by_kind: BTreeMap<ViolationKind, usize>,
}

impl StyleFit {
    /// The roles that match at least one file, in catalogue order.
    pub fn found(&self) -> impl Iterator<Item = &str> {
        self.roles
            .iter()
            .filter(|role| !role.globs.is_empty())
            .map(|role| role.id.as_str())
    }
}

/// Every style measured against one reading of a repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Suggestion {
    /// The styles that apply by `work`, then those that do not, each group in catalogue order.
    pub styles: Vec<StyleFit>,
    /// The id of the first style that applies.
    pub best: Option<String>,
}

/// What writing a style as a contract produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleWritten {
    /// The contract path, as given.
    pub contract: PathBuf,
    /// How the repository fits the style that was written.
    pub fit: StyleFit,
    /// Nodes in the contract.
    pub nodes: usize,
    /// Edges in the contract, boundary edges included.
    pub edges: usize,
    /// `%% map` lines in the contract.
    pub map_lines: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn found_lists_the_roles_with_files_in_order() {
        let role = |id: &str, globs: &[&str]| RoleGlobs {
            id: id.to_owned(),
            globs: globs.iter().map(|glob| (*glob).to_owned()).collect(),
        };
        let fit = StyleFit {
            id: "layered".to_owned(),
            title: String::new(),
            summary: String::new(),
            applies: true,
            problems: Some(0),
            to_place: Some(0),
            work: Some(0),
            roles: vec![
                role("ui", &["src/ui/"]),
                role("logic", &[]),
                role("data", &["db/"]),
            ],
            missing: vec!["logic".to_owned()],
            findings_by_kind: BTreeMap::new(),
        };
        assert_eq!(fit.found().collect::<Vec<_>>(), ["ui", "data"]);
    }
}
