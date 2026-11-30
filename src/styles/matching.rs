//! Which role of a style a source file belongs to, decided by the names of its directories.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::contract::MapGlob;

use super::catalogue::{Role, Style};

/// The name as it is compared with an alias: lowercase, without `-`, `_` and `.`, so `use_cases`,
/// `use-cases` and `UseCases` are all `usecases`.
#[must_use]
pub fn normalise(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, '-' | '_' | '.'))
        .flat_map(char::to_lowercase)
        .collect()
}

/// The role `name` identifies in `style`, when it is an alias of one.
fn role_named(style: &Style, name: &str) -> Option<&'static Role> {
    let name = normalise(name);
    style
        .every_role()
        .find(|role| role.aliases.contains(&name.as_str()))
}

/// What matched a file: the role, and the glob that maps files to it.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    /// The role the file belongs to.
    pub role: &'static Role,
    /// The directory (ending in `/`) or the file the role was found at.
    pub glob: String,
    /// Whether the glob is the file itself, found by its name.
    pub is_file: bool,
}

/// The role of the source file `file` (relative to the root) in `style`.
///
/// The file name without its extension is checked first, then the directories from the deepest to
/// the shallowest: the first whose name is an alias decides. A container role is never matched by
/// a file name, as it names a directory of modules. `None` when nothing matches or the path
/// cannot be written as one `%% map` glob.
#[must_use]
pub fn role_of(style: &Style, file: &Path) -> Option<Found> {
    let parts: Vec<&str> = file
        .components()
        .map(|part| part.as_os_str().to_str())
        .collect::<Option<_>>()?;
    let (name, dirs) = parts.split_last()?;
    let stem = Path::new(name).file_stem().and_then(|stem| stem.to_str())?;
    if let Some(role) = role_named(style, stem).filter(|role| role.container.is_none()) {
        return writable(Found {
            role,
            glob: parts.join("/"),
            is_file: true,
        });
    }
    (0..dirs.len())
        .rev()
        .find_map(|depth| {
            let role = role_named(style, dirs.get(depth)?)?;
            Some(Found {
                role,
                glob: format!("{}/", dirs.get(..=depth)?.join("/")),
                is_file: false,
            })
        })
        .and_then(writable)
}

/// `found` when its glob survives the `%% map` syntax unchanged.
fn writable(found: Found) -> Option<Found> {
    let plain = !found
        .glob
        .chars()
        .any(|c| c.is_whitespace() || "*?,:#%".contains(c));
    (plain && MapGlob::parse(&found.glob).is_ok()).then_some(found)
}

/// The globs of every role that has a file, sorted, by role id.
///
/// A directory glob is left out when the nearest glob around it belongs to the same role, as the
/// shallower one already maps its files there. A container's directories are always kept: each
/// one derives its own modules.
#[must_use]
pub fn globs_of(style: &Style, files: &[PathBuf]) -> BTreeMap<&'static str, Vec<String>> {
    let mut found: BTreeSet<(String, &'static str)> = BTreeSet::new();
    for file in files {
        if let Some(hit) = role_of(style, file) {
            found.insert((hit.glob, hit.role.id));
        }
    }
    let mut globs: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    for (glob, role) in &found {
        let container = style
            .every_role()
            .any(|each| each.id == *role && each.container.is_some());
        let around = found
            .iter()
            .filter(|(other, _)| other != glob && other.ends_with('/') && glob.starts_with(other))
            .max_by_key(|(other, _)| other.len());
        let covered = glob.ends_with('/') && around.is_some_and(|(_, near)| near == role);
        if !covered || container {
            globs.entry(role).or_default().push(glob.clone());
        }
    }
    globs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::styles::catalogue::style;

    fn layered() -> &'static Style {
        style("layered").unwrap()
    }

    fn role(style: &Style, file: &str) -> Option<(&'static str, String)> {
        role_of(style, Path::new(file)).map(|found| (found.role.id, found.glob))
    }

    #[test]
    fn names_are_compared_without_case_dashes_underscores_and_dots() {
        for spelling in ["use_cases", "use-cases", "UseCases", "Use.Cases"] {
            assert_eq!(normalise(spelling), "usecases");
        }
        assert_eq!(normalise("__tests__"), "tests");
    }

    #[test]
    fn the_deepest_directory_that_is_an_alias_decides() {
        let found = role(layered(), "src/services/db/query.rs");
        assert_eq!(found, Some(("data", "src/services/db/".to_owned())));
        let found = role(layered(), "src/ui/services/x.ts");
        assert_eq!(found, Some(("logic", "src/ui/services/".to_owned())));
        assert_eq!(
            role(layered(), "src/ui/forms/x.ts").map(|r| r.0),
            Some("ui")
        );
    }

    #[test]
    fn the_file_stem_counts_first_and_maps_the_file_itself() {
        let found = role(layered(), "src/ui/domain.rs");
        assert_eq!(found, Some(("logic", "src/ui/domain.rs".to_owned())));
        let found = role(layered(), "src/domain.rs");
        assert_eq!(found, Some(("logic", "src/domain.rs".to_owned())));
    }

    #[test]
    fn a_file_no_name_identifies_has_no_role() {
        assert_eq!(role(layered(), "src/billing/invoice.rs"), None);
        assert_eq!(role(layered(), "main.rs"), None);
    }

    #[test]
    fn a_path_that_no_glob_can_hold_has_no_role() {
        assert_eq!(role(layered(), "src/my ui/ui/a.ts"), None);
        assert_eq!(role(layered(), "src/a,b/ui/a.ts"), None);
        assert_eq!(role(layered(), "a*/ui/a.ts"), None);
    }

    #[test]
    fn a_container_is_matched_by_a_directory_only() {
        let slices = style("feature-slices").unwrap();
        assert_eq!(
            role(slices, "src/features/cart/a.ts"),
            Some(("features", "src/features/".to_owned()))
        );
        assert_eq!(role(slices, "src/features.ts"), None);
        assert_eq!(role(slices, "src/main.rs").map(|r| r.0), Some("app"));
    }

    #[test]
    fn globs_drop_a_directory_the_same_role_already_covers() {
        let files: Vec<PathBuf> = [
            "src/ui/a.ts",
            "src/ui/components/b.ts",
            "src/ui/logic/c.ts",
            "src/ui/logic/components/d.ts",
            "src/data/e.ts",
        ]
        .map(PathBuf::from)
        .to_vec();
        let globs = globs_of(layered(), &files);
        assert_eq!(
            globs.get("ui"),
            Some(&vec![
                "src/ui/".to_owned(),
                "src/ui/logic/components/".to_owned()
            ])
        );
        assert_eq!(globs.get("logic"), Some(&vec!["src/ui/logic/".to_owned()]));
        assert_eq!(globs.get("data"), Some(&vec!["src/data/".to_owned()]));
    }
}
