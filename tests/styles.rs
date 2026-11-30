//! End-to-end tests of `driftwall init --suggest` and `driftwall init --style`: the score of a
//! style is exactly what `lint` reports for the contract it writes.

use std::fs;
use std::path::Path;

use serde_json::Value;
use tempfile::TempDir;

// why: clippy's allow-*-in-tests covers only cfg(test) code, and these helpers are not #[test] fns.
#[cfg(test)]
mod support {
    use std::fs;
    use std::path::Path;
    use std::process::{Command, Output};

    use tempfile::TempDir;

    /// Writes `files` (relative path, contents) into a fresh temp directory.
    pub fn repo(files: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new().unwrap();
        for (path, contents) in files {
            let full = dir.path().join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, contents).unwrap();
        }
        dir
    }

    /// Runs `driftwall <subcommand> <root> <extra...>`.
    pub fn run_on(subcommand: &str, root: &Path, extra: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_driftwall"))
            .arg(subcommand)
            .arg(root)
            .args(extra)
            .output()
            .unwrap()
    }

    pub fn code(output: &Output) -> i32 {
        output.status.code().unwrap()
    }

    pub fn stdout(output: &Output) -> String {
        String::from_utf8(output.stdout.clone()).unwrap()
    }

    pub fn stderr(output: &Output) -> String {
        String::from_utf8(output.stderr.clone()).unwrap()
    }

    use serde_json::Value;

    pub fn suggest(root: &Path) -> Value {
        let output = run_on("init", root, &["--suggest", "--format", "json"]);
        assert_eq!(code(&output), 0, "{}", stderr(&output));
        serde_json::from_str(&stdout(&output)).unwrap()
    }

    pub fn style<'a>(suggestion: &'a Value, id: &str) -> &'a Value {
        suggestion["styles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|style| style["id"] == id)
            .unwrap()
    }

    pub fn number(style: &Value, key: &str) -> usize {
        usize::try_from(style[key].as_u64().unwrap()).unwrap()
    }

    /// Writes `id` as `style.mmd` in `root` and lints against it as JSON.
    pub fn written_lint(root: &Path, id: &str) -> Vec<Value> {
        let written = run_on(
            "init",
            root,
            &["--style", id, "--contract", "style.mmd", "--force"],
        );
        assert_eq!(code(&written), 0, "{}", stderr(&written));
        let lint = run_on(
            "lint",
            root,
            &["--contract", "style.mmd", "--format", "json"],
        );
        let report: Value = serde_json::from_str(&stdout(&lint)).unwrap();
        report["violations"].as_array().unwrap().clone()
    }

    pub fn kinds(violations: &[Value]) -> Vec<&str> {
        violations
            .iter()
            .map(|found| found["kind"].as_str().unwrap())
            .collect()
    }

    /// The invariant: for every style that applies, the written contract lints to exactly the numbers
    /// `--suggest` gave, and holds nothing the second pass was meant to remove.
    pub fn assert_scores_are_what_lint_reports(root: &Path) {
        let suggestion = suggest(root);
        let mut applied = 0;
        for fit in suggestion["styles"].as_array().unwrap() {
            if fit["applies"] != true {
                continue;
            }
            applied += 1;
            let id = fit["id"].as_str().unwrap();
            let found = written_lint(root, id);
            let errors = found
                .iter()
                .filter(|each| each["severity"] == "error" && each["kind"] != "unmapped-file")
                .count();
            let unmapped = found
                .iter()
                .filter(|each| each["kind"] == "unmapped-file")
                .count();
            assert_eq!(errors, number(fit, "problems"), "{id}: problems");
            assert_eq!(unmapped, number(fit, "to_place"), "{id}: to place");
            for forbidden in [
                "stale-edge",
                "planned-realized",
                "stale-map",
                "unknown-node",
            ] {
                assert!(!kinds(&found).contains(&forbidden), "{id}: {forbidden}");
            }
        }
        assert!(applied > 0, "no style applied: {suggestion}");
    }
}

use support::{
    assert_scores_are_what_lint_reports, code, kinds, number, repo, run_on, stderr, stdout, style,
    suggest, written_lint,
};

type Files = Vec<(&'static str, &'static str)>;

fn hexagonal() -> Files {
    vec![
        ("src/domain/order.ts", "export const order = 1;\n"),
        (
            "src/ports/store.ts",
            "import { order } from '../domain/order';\nexport const store = order;\n",
        ),
        (
            "src/application/place.ts",
            "import { store } from '../ports/store';\nimport { order } from '../domain/order';\nexport const place = [store, order];\n",
        ),
        (
            "src/adapters/http.ts",
            "import { place } from '../application/place';\nimport { store } from '../ports/store';\nimport { order } from '../domain/order';\nexport const http = [place, store, order];\n",
        ),
    ]
}

fn layered_python() -> Files {
    vec![
        ("data/repo.py", "def load():\n    return 1\n"),
        (
            "logic/service.py",
            "from data.repo import load\n\n\ndef run():\n    return load()\n",
        ),
        (
            "ui/views.py",
            "from logic.service import run\nfrom data.repo import load\n\n\ndef show():\n    return run() + load()\n",
        ),
    ]
}

fn features() -> Files {
    vec![
        ("src/features/auth/login.ts", "export const login = 1;\n"),
        (
            "src/features/cart/cart.ts",
            "import { login } from '../auth/login';\nexport const cart = login;\n",
        ),
        ("src/shared/clock.ts", "export const now = 1;\n"),
    ]
}

fn mixed() -> Files {
    vec![
        (
            "src/ui/page.ts",
            "import { run } from '../services/run';\nexport const page = run;\n",
        ),
        (
            "src/ui/forms/form.ts",
            "import { read } from '../../db/read';\nexport const form = read;\n",
        ),
        (
            "src/services/run.ts",
            "import { read } from '../db/read';\nexport const run = read;\n",
        ),
        (
            "src/db/read.ts",
            "import { page } from '../ui/page';\nexport const read = page;\n",
        ),
        ("src/utils/text.ts", "export const text = 1;\n"),
        (
            "src/billing/invoice.ts",
            "import { text } from '../utils/text';\nexport const invoice = text;\n",
        ),
        (
            "tests/page.test.ts",
            "import { page } from '../src/ui/page';\nexport const t = page;\n",
        ),
        (
            "src/main.ts",
            "import { page } from './ui/page';\nexport const main = page;\n",
        ),
    ]
}

#[test]
fn an_exact_hexagonal_ts_repo_ranks_hexagonal_first_with_nothing_to_fix() {
    let dir = repo(&hexagonal());
    let suggestion = suggest(dir.path());
    assert_eq!(suggestion["best"], "hexagonal");
    assert_eq!(suggestion["styles"][0]["id"], "hexagonal");
    let fit = style(&suggestion, "hexagonal");
    assert_eq!((number(fit, "problems"), number(fit, "to_place")), (0, 0));
    assert_eq!(fit["missing"].as_array().unwrap().len(), 1, "{fit}");
    assert_eq!(fit["missing"][0], "shared");
    assert_scores_are_what_lint_reports(dir.path());
}

#[test]
fn a_layered_python_repo_whose_ui_reads_data_has_one_undeclared_edge() {
    let dir = repo(&layered_python());
    let suggestion = suggest(dir.path());
    let fit = style(&suggestion, "layered");
    assert_eq!(
        (number(fit, "problems"), number(fit, "to_place")),
        (1, 0),
        "{fit}"
    );
    assert_eq!(fit["findings_by_kind"]["undeclared-edge"], 1);
    let found = written_lint(dir.path(), "layered");
    assert_eq!(kinds(&found), ["undeclared-edge"], "{found:?}");
    assert_scores_are_what_lint_reports(dir.path());
}

#[test]
fn a_cross_feature_import_is_the_one_problem_of_feature_slices() {
    let dir = repo(&features());
    let suggestion = suggest(dir.path());
    let fit = style(&suggestion, "feature-slices");
    assert_eq!(
        (number(fit, "problems"), number(fit, "to_place")),
        (1, 0),
        "{fit}"
    );
    let found = written_lint(dir.path(), "feature-slices");
    assert_eq!(kinds(&found), ["undeclared-edge"], "{found:?}");
    assert_scores_are_what_lint_reports(dir.path());
}

#[test]
fn the_score_is_what_lint_reports_for_a_messy_repo() {
    let dir = repo(&mixed());
    let suggestion = suggest(dir.path());
    let layered = style(&suggestion, "layered");
    assert!(number(layered, "problems") > 0, "{layered}");
    assert!(number(layered, "to_place") > 0, "{layered}");
    assert_scores_are_what_lint_reports(dir.path());
}

#[test]
fn the_score_is_what_lint_reports_for_this_repository() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let suggestion = suggest(root);
    let outside = TempDir::new().unwrap();
    let contract = outside.path().join("style.mmd");
    let contract = contract.to_str().unwrap();
    for fit in suggestion["styles"].as_array().unwrap() {
        if fit["applies"] != true {
            continue;
        }
        let id = fit["id"].as_str().unwrap();
        let written = run_on("init", root, &["--style", id, "--contract", contract]);
        assert_eq!(code(&written), 0, "{}", stderr(&written));
        let lint = run_on("lint", root, &["--contract", contract, "--format", "json"]);
        let report: Value = serde_json::from_str(&stdout(&lint)).unwrap();
        let found = report["violations"].as_array().unwrap();
        let errors = found
            .iter()
            .filter(|each| each["severity"] == "error" && each["kind"] != "unmapped-file")
            .count();
        let unmapped = found
            .iter()
            .filter(|each| each["kind"] == "unmapped-file")
            .count();
        assert_eq!(errors, number(fit, "problems"), "{id}");
        assert_eq!(unmapped, number(fit, "to_place"), "{id}");
        fs::remove_file(contract).unwrap();
    }
}

#[test]
fn an_empty_repository_gets_the_catalogue_design_and_lints_clean() {
    let dir = repo(&[("notes.txt", "no source here\n")]);
    let written = run_on("init", dir.path(), &["--style", "layered"]);
    assert_eq!(code(&written), 0, "{}", stderr(&written));
    let text = fs::read_to_string(dir.path().join("architecture.mmd")).unwrap();
    assert!(text.contains("%% Style: Layered (driftwall init --style layered)."));
    assert!(text.contains("ui -.-> logic"));
    assert!(!text.contains("%% map"));
    let lint = run_on("lint", dir.path(), &["--strict"]);
    assert_eq!(code(&lint), 0, "{}", stdout(&lint));
}

#[test]
fn a_written_style_parses_and_names_its_style_and_prints_its_row() {
    let dir = repo(&hexagonal());
    let output = run_on("init", dir.path(), &["--style", "hexagonal"]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.starts_with("driftwall: wrote architecture.mmd (hexagonal: "),
        "{text}"
    );
    assert!(text.contains("0 problems, 0 files to place"), "{text}");
    assert!(text.contains("Run `driftwall lint"), "{text}");
    let contract = fs::read_to_string(dir.path().join("architecture.mmd")).unwrap();
    assert!(driftwall::diagram::parse(&contract).is_ok());
    assert!(contract.contains("%% map domain: src/domain/"));
    assert!(contract.contains("adapters --> application"));
    assert!(contract.contains("tests -.->|test| domain"));
    assert!(!dir.path().join("src/domain/.arch").exists());
}

#[test]
fn style_refuses_to_overwrite_and_force_overwrites() {
    let dir = repo(&hexagonal());
    fs::write(dir.path().join("architecture.mmd"), "keep me\n").unwrap();
    let refused = run_on("init", dir.path(), &["--style", "layered"]);
    assert_eq!(code(&refused), 2);
    assert!(stderr(&refused).contains("--force"), "{}", stderr(&refused));
    assert_eq!(
        fs::read_to_string(dir.path().join("architecture.mmd")).unwrap(),
        "keep me\n"
    );
    let forced = run_on("init", dir.path(), &["--style", "layered", "--force"]);
    assert_eq!(code(&forced), 0, "{}", stderr(&forced));
    let contract = fs::read_to_string(dir.path().join("architecture.mmd")).unwrap();
    assert!(contract.contains("%% Style: Layered"));
}

#[test]
fn an_unknown_style_is_a_usage_error_that_lists_the_ids() {
    let dir = repo(&hexagonal());
    let output = run_on("init", dir.path(), &["--style", "onion"]);
    assert_eq!(code(&output), 2);
    let message = stderr(&output);
    for id in ["layered", "hexagonal", "clean", "feature-slices"] {
        assert!(message.contains(id), "{message}");
    }
    assert!(!dir.path().join("architecture.mmd").exists());
}

#[test]
fn style_and_suggest_conflict_with_each_other_and_with_the_init_options() {
    let dir = repo(&hexagonal());
    for flags in [
        &["--style", "layered", "--suggest"][..],
        &["--style", "layered", "--depth", "2"],
        &["--style", "layered", "--no-tags"],
        &["--style", "layered", "--map"],
        &["--suggest", "--depth", "2"],
        &["--suggest", "--no-tags"],
        &["--suggest", "--map"],
    ] {
        let output = run_on("init", dir.path(), flags);
        assert_eq!(code(&output), 2, "{flags:?}");
        assert!(stderr(&output).contains("cannot be used with"), "{flags:?}");
    }
}

#[test]
fn format_without_suggest_is_a_usage_error() {
    let dir = repo(&hexagonal());
    let output = run_on(
        "init",
        dir.path(),
        &["--style", "layered", "--format", "json"],
    );
    assert_eq!(code(&output), 2);
    assert!(stderr(&output).contains("--suggest"), "{}", stderr(&output));
    assert!(!dir.path().join("architecture.mmd").exists());
}

#[test]
fn suggest_writes_nothing_and_prints_the_ranking() {
    let dir = repo(&hexagonal());
    let before: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    let output = run_on("init", dir.path(), &["--suggest"]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains(", least work first:\n\n  hexagonal "),
        "{text}"
    );
    assert!(text.contains("  as it is "), "{text}");
    assert!(
        text.ends_with("Write one: driftwall init --style hexagonal\n"),
        "{text}"
    );
    let after: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(before, after);
}

#[test]
fn the_suggestion_does_not_change_between_runs() {
    let dir = repo(&mixed());
    let first = stdout(&run_on("init", dir.path(), &["--suggest"]));
    let second = stdout(&run_on("init", dir.path(), &["--suggest"]));
    assert_eq!(first, second);
}
