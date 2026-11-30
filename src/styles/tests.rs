//! Tests of the measuring: the applies rule, the container's module ids and the ranking.

use std::fs;
use std::path::Path;

use tempfile::TempDir;

use super::*;
use crate::results::LintReport;

fn repo(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new().unwrap();
    for (path, contents) in files {
        let full = dir.path().join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, contents).unwrap();
    }
    dir
}

fn lint_written(root: &Path) -> LintReport {
    lint::run(root, &LintOptions::default()).unwrap()
}

fn fit(suggestion: &Suggestion, id: &str) -> StyleFit {
    suggestion
        .styles
        .iter()
        .find(|fit| fit.id == id)
        .cloned()
        .unwrap()
}

#[test]
fn a_style_applies_from_two_of_its_own_roles() {
    assert_eq!(own_roles(&[], None, 0), 0);
    assert_eq!(own_roles(&["ui", "shared", "tests"], None, 0), 1);
    assert_eq!(own_roles(&["ui", "logic", "data", "shared"], None, 0), 3);
    // why: each feature is a node of the design; the container itself is not.
    assert_eq!(own_roles(&["features", "shared"], Some("features"), 2), 2);
    assert_eq!(own_roles(&["app", "features"], Some("features"), 1), 2);
    assert!(!applies(1));
    assert!(applies(2));
}

#[test]
fn the_container_nodes_are_the_ones_lint_derives() {
    let dir = repo(&[
        ("src/features/cart/index.ts", "export const cart = 1;\n"),
        ("src/features/auth/login.ts", "export const login = 1;\n"),
        (
            "src/features/auth/token.ts",
            "import { login } from './login';\n",
        ),
        ("src/shared/clock.ts", "export const now = 1;\n"),
    ]);
    let written = write(
        dir.path(),
        "feature-slices",
        Path::new("architecture.mmd"),
        false,
    )
    .unwrap();
    let text = fs::read_to_string(dir.path().join("architecture.mmd")).unwrap();
    assert!(text.contains("feature-auth[\"feature-auth: the auth feature\"]"));
    assert!(text.contains("feature-cart[\"feature-cart: the cart feature\"]"));
    assert!(text.contains("%% map feature-*: src/features/"));
    assert_eq!(written.fit.problems, Some(0));
    let report = lint_written(dir.path());
    assert!(
        report
            .violations
            .iter()
            .all(|found| found.kind != ViolationKind::UnknownNode),
        "{:?}",
        report.violations
    );
}

#[test]
fn a_container_directory_no_node_can_name_is_judged_without_the_container() {
    let dir = repo(&[
        ("src/features/my feature/a.ts", ""),
        ("src/shared/b.ts", ""),
        ("src/main.ts", ""),
    ]);
    let suggestion = suggest(dir.path()).unwrap();
    let slices = fit(&suggestion, "feature-slices");
    // why: without the container only `app` is left, one role of its own, so the style is listed and does not apply.
    assert!(!slices.applies);
    assert!(slices.found().all(|role| role != "features"));
}

#[test]
fn styles_that_apply_rank_by_work_and_the_rest_follow_in_catalogue_order() {
    let make = |id: &str, applies: bool, work: usize| StyleFit {
        id: id.to_owned(),
        title: String::new(),
        summary: String::new(),
        applies,
        problems: applies.then_some(work),
        to_place: applies.then_some(0),
        work: applies.then_some(work),
        roles: Vec::new(),
        missing: Vec::new(),
        findings_by_kind: BTreeMap::new(),
    };
    let ranked = rank(vec![
        make("layered", true, 3),
        make("hexagonal", false, 0),
        make("clean", true, 3),
        make("feature-slices", true, 1),
    ]);
    let order: Vec<&str> = ranked.styles.iter().map(|fit| fit.id.as_str()).collect();
    assert_eq!(order, ["feature-slices", "layered", "clean", "hexagonal"]);
    assert_eq!(ranked.best.as_deref(), Some("feature-slices"));
    assert_eq!(rank(vec![make("layered", false, 0)]).best, None);
}

#[test]
fn an_empty_repository_gets_the_design_with_every_arrow_dotted_and_nothing_mapped() {
    let dir = repo(&[("README.md", "nothing to read\n")]);
    let written = write(dir.path(), "layered", Path::new("architecture.mmd"), false).unwrap();
    assert!(!written.fit.applies);
    assert_eq!(written.map_lines, 0);
    let text = fs::read_to_string(dir.path().join("architecture.mmd")).unwrap();
    assert!(!text.contains(" --> "));
    assert!(text.contains("ui -.-> logic"));
    assert_eq!(lint_written(dir.path()).violations.len(), 0);
}

#[test]
fn a_style_that_does_not_apply_still_realises_the_arrows_the_code_uses() {
    let dir = repo(&[
        ("src/ui/page.ts", "import { now } from '../shared/clock';\n"),
        ("src/shared/clock.ts", "export const now = 1;\n"),
    ]);
    let written = write(dir.path(), "layered", Path::new("architecture.mmd"), false).unwrap();
    assert!(!written.fit.applies);
    let report = lint_written(dir.path());
    assert!(
        report
            .violations
            .iter()
            .all(|found| found.kind != ViolationKind::PlannedRealized
                && found.kind != ViolationKind::StaleEdge),
        "{:?}",
        report.violations
    );
}

#[test]
fn an_existing_contract_is_kept_without_force() {
    let dir = repo(&[("architecture.mmd", "flowchart LR\n")]);
    let error = write(dir.path(), "layered", Path::new("architecture.mmd"), false).unwrap_err();
    assert!(matches!(error, StylesError::Conflict { .. }), "{error}");
    write(dir.path(), "layered", Path::new("architecture.mmd"), true).unwrap();
    let error = write(dir.path(), "nonsense", Path::new("other.mmd"), true).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("layered, hexagonal, clean, feature-slices")
    );
}
