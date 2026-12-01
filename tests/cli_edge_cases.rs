//! Edge cases of the command line: `init` labels and flags, warning wording, and `studio --focus`.

// why: clippy's allow-*-in-tests covers only cfg(test) code, and these helpers are not #[test] fns.
#[cfg(test)]
mod support {
    use std::fs;
    use std::process::{Command, Output};

    use tempfile::TempDir;

    pub fn repo(files: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new().unwrap();
        for (path, contents) in files {
            let full = dir.path().join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, contents).unwrap();
        }
        dir
    }

    pub fn run(args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_driftwall"))
            .args(args)
            .output()
            .unwrap()
    }

    pub fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

use support::{repo, run, text};

#[test]
fn init_writes_no_control_character_in_a_label() {
    let dir = repo(&[
        ("src/tab\tx/a.ts", "export const a = 1;\n"),
        ("src/b/b.ts", "export const b = 1;\n"),
    ]);
    let root = dir.path().to_str().unwrap();
    assert!(run(&["init", root]).status.success());
    let contract = std::fs::read_to_string(dir.path().join("architecture.mmd")).unwrap();
    assert!(contract.contains("[\"src/tab x\"]"), "{contract}");
    let parsed = driftwall::diagram::parse(&contract).unwrap();
    for info in parsed.nodes.values() {
        let label = info.label.clone().unwrap_or_default();
        assert!(!label.chars().any(char::is_control), "{label:?}");
    }
    let lint = run(&["lint", root, "--strict"]);
    assert_eq!(lint.status.code(), Some(0), "{}", text(&lint.stdout));
}

#[test]
fn one_ignored_arch_file_is_singular() {
    let dir = repo(&[
        ("a/a.ts", "export const a = 1;\n"),
        ("a/.arch", "a\n"),
        (
            "architecture.mmd",
            "flowchart LR\n  a[\"a\"]\n  %% map a: a/**\n",
        ),
    ]);
    let out = run(&["lint", dir.path().to_str().unwrap()]);
    let stdout = text(&out.stdout);
    assert!(stdout.contains("so 1 `.arch` file is not read"), "{stdout}");
}

#[test]
fn init_depth_zero_is_a_usage_error_before_the_overwrite_refusal() {
    let dir = repo(&[
        ("a/a.ts", "export const a = 1;\n"),
        ("architecture.mmd", "flowchart LR\n  a[\"a\"]\n"),
    ]);
    let out = run(&["init", dir.path().to_str().unwrap(), "--depth", "0"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = text(&out.stderr);
    assert!(stderr.contains("--depth"), "{stderr}");
    assert!(!stderr.contains("already"), "{stderr}");
}

#[test]
fn init_suggest_with_force_is_a_usage_error() {
    let dir = repo(&[("a/a.ts", "export const a = 1;\n")]);
    let out = run(&["init", dir.path().to_str().unwrap(), "--suggest", "--force"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
}

#[test]
fn a_studio_focus_that_exists_nowhere_is_a_usage_error() {
    let dir = repo(&[
        ("a/a.ts", "export const a = 1;\n"),
        (
            "architecture.mmd",
            "flowchart LR\n  a[\"a\"]\n  %% map a: a/**\n",
        ),
        (
            "proposal.mmd",
            "flowchart LR\n  a[\"a\"]\n  %% map a: a/**\n",
        ),
    ]);
    let root = dir.path().to_str().unwrap();
    let proposal = dir.path().join("proposal.mmd");
    for focus in ["nosuch", "a->nosuch"] {
        let out = run(&[
            "studio",
            root,
            "--no-open",
            "--propose",
            proposal.to_str().unwrap(),
            "--focus",
            focus,
        ]);
        assert_eq!(out.status.code(), Some(2), "{focus}");
        assert!(text(&out.stderr).contains(focus), "{}", text(&out.stderr));
    }
}
