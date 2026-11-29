//! End to end: a small Go service with a `cmd` entry point and two internal packages. Its imports
//! must show up as edges between the nodes `init` draws, and the draft must lint clean.

use driftwall::lint::{self, LintOptions};

const GO_MOD: &str = "module example.com/shop\n\ngo 1.22\n\nrequire github.com/acme/kit v1.4.0\n";

/// The files of the repository, without any `.arch` or contract.
fn files() -> Vec<(&'static str, &'static str)> {
    vec![
        ("go.mod", GO_MOD),
        (
            "cmd/app/main.go",
            "package main\n\nimport (\n\t\"fmt\"\n\n\t\"example.com/shop/internal/api\"\n)\n\nfunc main() {\n\tfmt.Println(api.Handler())\n}\n",
        ),
        (
            "internal/api/handler.go",
            "package api\n\nimport (\n\t\"net/http\"\n\n\t\"example.com/shop/internal/store\"\n)\n\nfunc Handler() http.Handler {\n\t_ = store.Open()\n\treturn nil\n}\n",
        ),
        (
            "internal/api/routes.go",
            "package api\n\nimport \"example.com/shop/internal/store\"\n\nvar _ = store.Close\n",
        ),
        (
            "internal/api/handler_test.go",
            "package api\n\nimport \"testing\"\n\nfunc TestHandler(t *testing.T) {}\n",
        ),
        (
            "internal/store/store.go",
            "package store\n\nimport (\n\t\"encoding/json\"\n\n\t\"github.com/acme/kit/log\"\n)\n\nfunc Open() {\n\t_ = json.Marshal\n\t_ = log.New\n}\n",
        ),
        (
            "internal/store/close.go",
            "package store\n\nfunc Close() {}\n",
        ),
    ]
}

// why: clippy's allow-*-in-tests covers only cfg(test) code, and these helpers are not #[test] fns.
#[cfg(test)]
mod support {
    use std::fs;
    use std::path::Path;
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

    pub fn run_on(subcommand: &str, root: &Path, extra: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_driftwall"))
            .arg(subcommand)
            .arg(root)
            .args(extra)
            .output()
            .unwrap()
    }

    pub fn text(bytes: &[u8]) -> String {
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    pub fn read(root: &Path, path: &str) -> String {
        fs::read_to_string(root.join(path)).unwrap()
    }
}

use support::{read, repo, run_on, text};

#[test]
fn init_on_a_go_repository_lints_clean_in_strict_mode() {
    let dir = repo(&files());
    let init = run_on("init", dir.path(), &[]);
    assert_eq!(init.status.code(), Some(0), "{}", text(&init.stderr));

    let lint = run_on("lint", dir.path(), &["--strict"]);
    assert_eq!(
        lint.status.code(),
        Some(0),
        "{}\n{}\n{}",
        text(&lint.stdout),
        text(&lint.stderr),
        read(dir.path(), "architecture.mmd")
    );
    assert!(
        text(&lint.stdout).starts_with("driftwall: clean"),
        "{}",
        text(&lint.stdout)
    );
}

#[test]
fn go_imports_between_packages_are_edges_and_externals_are_package_uses() {
    let dir = repo(&files());
    let init = run_on("init", dir.path(), &[]);
    assert_eq!(init.status.code(), Some(0), "{}", text(&init.stderr));
    let observation = lint::observe(dir.path(), &LintOptions::default()).unwrap();
    let edges: Vec<String> = observation
        .observed
        .keys()
        .map(|edge| format!("{} -> {}", edge.from, edge.to))
        .collect();
    assert_eq!(edges, ["cmd -> internal"]);
    let symbols: Vec<String> = observation
        .symbols
        .values()
        .flatten()
        .map(ToString::to_string)
        .collect();
    assert_eq!(symbols, ["Handler"]);
    let uses: Vec<(String, String, String)> = observation
        .package_uses
        .values()
        .flatten()
        .map(|package| {
            (
                package.at.file.display().to_string(),
                package.name.clone(),
                package.kind.as_str().to_owned(),
            )
        })
        .collect();
    let expected = [
        ("cmd/app/main.go", "fmt", "stdlib"),
        ("internal/api/handler.go", "net", "stdlib"),
        ("internal/api/handler_test.go", "testing", "stdlib"),
        ("internal/store/store.go", "encoding", "stdlib"),
        (
            "internal/store/store.go",
            "github.com/acme/kit",
            "third-party",
        ),
    ];
    for (file, name, kind) in expected {
        assert!(
            uses.contains(&(file.to_owned(), name.to_owned(), kind.to_owned())),
            "{file} {name} in {uses:?}"
        );
    }
}
