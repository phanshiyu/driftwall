//! An import of a build output that git ignores is a dependency on the node that owns it: a linked
//! package with no entry file (`file:`, a workspace member), and a relative path into an ignored
//! directory (see "Vite aliases", "Workspace packages" and "Import kind" in `docs/DESIGN.md`).

// why: clippy's allow-*-in-tests covers only cfg(test) code, and these helpers are not #[test] fns.
#[cfg(test)]
mod support {
    use std::fs;
    use std::process::{Command, Output};

    use serde_json::Value;

    use tempfile::TempDir;

    /// A repository holding `files`.
    pub fn repo(files: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new().unwrap();
        for (path, contents) in files {
            let full = dir.path().join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, contents).unwrap();
        }
        dir
    }

    /// Runs the binary with `args` and the repository path last.
    pub fn run(dir: &TempDir, args: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_driftwall"));
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("GIT_") {
                command.env_remove(name);
            }
        }
        command.args(args).arg(dir.path()).output().unwrap()
    }

    pub fn stdout(output: &Output) -> String {
        String::from_utf8(output.stdout.clone()).unwrap()
    }

    /// `brief --format json` of the repository.
    pub fn brief(dir: &TempDir) -> Value {
        serde_json::from_str(&stdout(&run(dir, &["brief", "--format", "json"]))).unwrap()
    }

    /// The import sites of the edge `from` to `to` in `brief`.
    pub fn sites_of(brief: &Value, from: &str, to: &str) -> Vec<Value> {
        brief["edges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|edge| edge["from"] == from && edge["to"] == to)
            .map(|edge| edge["sites"].as_array().unwrap().clone())
            .unwrap_or_default()
    }
}

use support::{brief, repo, run, sites_of, stdout};

const ENGINE_CONTRACT: &str = "flowchart LR
  ui
  bridge
  wasm
  bridge --> wasm
%% map wasm: crates/wasm/
%% map bridge: web/src/bridge/
%% map ui: web/src/ui/
";

const ENGINE_CODE: &str = "import init, { run } from \"eng-wasm\";\nexport { init, run };\n";

fn engine(extra: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
    let mut files = vec![
        ("architecture.mmd", ENGINE_CONTRACT),
        ("crates/wasm/.gitignore", "pkg/\n"),
        (
            "crates/wasm/Cargo.toml",
            "[package]\nname = \"eng\"\nversion = \"0.0.0\"\n",
        ),
        ("crates/wasm/src/lib.rs", "pub fn run() {}\n"),
        (
            "web/package.json",
            "{ \"name\": \"web\", \"dependencies\": { \"eng-wasm\": \"file:../crates/wasm/pkg\" } }\n",
        ),
        ("web/src/bridge/engine.ts", ENGINE_CODE),
        ("web/src/ui/index.ts", "export const ui = 1;\n"),
    ];
    files.extend_from_slice(extra);
    files
}

#[test]
fn a_linked_package_with_no_build_output_is_the_declared_edge() {
    let dir = repo(&engine(&[]));
    let output = run(&dir, &["lint", "--strict", "--format", "text"]);
    let text = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(!text.contains("stale-edge"), "{text}");
    assert!(!text.contains("undeclared-edge"), "{text}");
    let sites = sites_of(&brief(&dir), "bridge", "wasm");
    assert_eq!(sites.len(), 1, "{sites:?}");
    assert_eq!(sites[0]["via"], "package-to-build-output");
    assert_eq!(sites[0]["file"], "web/src/bridge/engine.ts");
    assert_eq!(sites[0]["kind"], "runtime");
}

#[test]
fn another_node_importing_the_linked_package_is_an_undeclared_edge() {
    let dir = repo(&engine(&[("web/src/ui/view.ts", ENGINE_CODE)]));
    let output = run(&dir, &["lint", "--format", "text"]);
    let text = stdout(&output);
    assert!(
        text.contains("error[undeclared-edge]: `ui` imports `wasm`"),
        "{text}"
    );
    assert_eq!(output.status.code(), Some(1), "{text}");
}

#[test]
fn the_reference_stays_a_blind_spot() {
    let dir = repo(&engine(&[]));
    let text = stdout(&run(&dir, &["brief"]));
    assert!(text.contains("workspace-entry-missing"), "{text}");
}

#[test]
fn a_workspace_member_whose_entry_is_not_built_is_the_declared_edge() {
    let dir = repo(&[
        ("architecture.mmd", ENGINE_CONTRACT),
        ("package.json", "{ \"workspaces\": [\"crates/wasm\"] }\n"),
        (
            "crates/wasm/package.json",
            "{ \"name\": \"eng-wasm\", \"main\": \"dist/index.js\" }\n",
        ),
        ("crates/wasm/src/index.ts", "export const run = 1;\n"),
        ("web/src/bridge/engine.ts", ENGINE_CODE),
        ("web/src/ui/view.ts", "export const view = 1;\n"),
    ]);
    let output = run(&dir, &["lint", "--strict", "--format", "text"]);
    let text = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(!text.contains("stale-edge"), "{text}");
    let sites = sites_of(&brief(&dir), "bridge", "wasm");
    assert_eq!(sites.len(), 1, "{sites:?}");
    assert_eq!(sites[0]["via"], "package-to-build-output");
}

#[test]
fn a_package_directory_inside_the_importers_node_makes_no_edge() {
    let dir = repo(&[
        (
            "architecture.mmd",
            "flowchart LR\n  bridge\n%% map bridge: web/\n",
        ),
        (
            "web/package.json",
            "{ \"name\": \"web\", \"dependencies\": { \"eng-wasm\": \"file:./pkg\" } }\n",
        ),
        ("web/src/engine.ts", ENGINE_CODE),
    ]);
    let brief = brief(&dir);
    assert_eq!(brief["edges"], serde_json::json!([]));
}

const GEN_CONTRACT: &str = "flowchart LR
  app
  gen
  app --> gen
%% map app: web/src/app/
%% map gen: web/src/proto/
";

fn generated(extra: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
    let mut files = vec![
        ("architecture.mmd", GEN_CONTRACT),
        ("web/.gitignore", "gen/\n"),
        ("web/src/proto/index.ts", "export const t = 1;\n"),
        (
            "web/src/app/api.ts",
            "import { User } from \"../proto/gen/user_pb\";\nexport const user = new User();\n",
        ),
    ];
    files.extend_from_slice(extra);
    files
}

#[test]
fn a_relative_import_into_an_ignored_directory_is_an_edge_not_an_unresolved_import() {
    let dir = repo(&generated(&[]));
    let output = run(&dir, &["lint", "--strict", "--format", "text"]);
    let text = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(!text.contains("unresolved-import"), "{text}");
    let text = stdout(&run(&dir, &["brief"]));
    assert!(text.contains("ignored-target"), "{text}");
    assert!(
        text.contains("`web/src/proto/gen/user_pb`, which git ignores"),
        "{text}"
    );
    let sites = sites_of(&brief(&dir), "app", "gen");
    assert_eq!(sites.len(), 1, "{sites:?}");
    assert_eq!(sites[0]["via"], "ignored-path");
}

#[test]
fn the_verdict_does_not_depend_on_the_build_having_run() {
    let missing = repo(&generated(&[]));
    let built = repo(&generated(&[(
        "web/src/proto/gen/user_pb.ts",
        "export class User {}\n",
    )]));
    for args in [
        &["lint", "--strict", "--format", "json"][..],
        &["lint", "--format", "text"],
        &["brief", "--format", "json"],
        &["brief"],
    ] {
        assert_eq!(
            stdout(&run(&missing, args)),
            stdout(&run(&built, args)),
            "{args:?}"
        );
    }
}

#[test]
fn an_ignored_target_in_the_importers_own_node_is_no_finding() {
    let dir = repo(&[
        (
            "architecture.mmd",
            "flowchart LR\n  app\n%% map app: web/src/\n",
        ),
        ("web/.gitignore", "gen/\n"),
        (
            "web/src/api.ts",
            "import { User } from \"./gen/user_pb\";\nexport const user = new User();\n",
        ),
    ]);
    let output = run(&dir, &["lint", "--strict", "--format", "text"]);
    let text = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(!text.contains("unresolved-import"), "{text}");
    assert_eq!(brief(&dir)["edges"], serde_json::json!([]));
}

#[test]
fn a_typo_that_git_does_not_ignore_is_still_unresolved() {
    let dir = repo(&generated(&[(
        "web/src/app/other.ts",
        "import { User } from \"../proto/gne/user_pb\";\n",
    )]));
    let text = stdout(&run(&dir, &["lint", "--format", "text"]));
    assert!(text.contains("unresolved-import"), "{text}");
    assert!(text.contains("../proto/gne/user_pb"), "{text}");
    assert!(!text.contains("proto/gen/user_pb` resolves"), "{text}");
}

#[test]
fn a_target_only_driftwallignore_hides_is_still_unresolved() {
    let mut files = generated(&[(".driftwallignore", "gen/\n")]);
    files.retain(|(path, _)| *path != "web/.gitignore");
    let dir = repo(&files);
    let text = stdout(&run(&dir, &["lint", "--format", "text"]));
    assert!(text.contains("unresolved-import"), "{text}");
    assert!(!stdout(&run(&dir, &["brief"])).contains("ignored-target"));
}

#[test]
fn a_python_relative_import_into_an_ignored_directory_is_an_edge() {
    let dir = repo(&[
        (
            "architecture.mmd",
            "flowchart LR\n  app\n  gen\n  app --> gen\n%% map app: svc/app/\n%% map gen: svc/proto/\n",
        ),
        ("svc/.gitignore", "gen/\n"),
        ("svc/proto/types.py", "T = 1\n"),
        ("svc/app/main.py", "from ..proto.gen import user_pb2\n"),
    ]);
    let output = run(&dir, &["lint", "--strict", "--format", "text"]);
    let text = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(!text.contains("unresolved-import"), "{text}");
    let sites = sites_of(&brief(&dir), "app", "gen");
    assert_eq!(sites.len(), 1, "{sites:?}");
    assert_eq!(sites[0]["via"], "ignored-path");
}

#[test]
fn the_text_brief_counts_each_via_as_its_own_property() {
    let dir = repo(&generated(&[]));
    let text = stdout(&run(&dir, &["brief"]));
    assert!(
        text.contains("app --> gen (1 import) (ignored-path)"),
        "{text}"
    );
    let package = repo(&engine(&[]));
    let text = stdout(&run(&package, &["brief"]));
    assert!(
        text.contains("bridge --> wasm (1 import) (package-to-build-output)"),
        "{text}"
    );
}

const PATHS_CONTRACT: &str = "flowchart LR
  ui
  bridge
  wasm
  bridge --> wasm
%% map wasm: crates/wasm/
%% map bridge: web/src/io/bridge/
%% map ui: web/src/ui/
";

const PATHS_CODE: &str = "import init, { Engine } from \"#engine\";\nexport { init, Engine };\n";

fn paths_repo(
    target: &'static str,
    extra: &[(&'static str, &'static str)],
) -> Vec<(&'static str, &'static str)> {
    let mut files = vec![
        ("architecture.mmd", PATHS_CONTRACT),
        ("crates/wasm/.gitignore", "pkg/\n"),
        (
            "crates/wasm/Cargo.toml",
            "[package]\nname = \"eng\"\nversion = \"0.0.0\"\n",
        ),
        ("crates/wasm/src/lib.rs", "pub fn run() {}\n"),
        ("web/package.json", "{ \"name\": \"web\" }\n"),
        ("web/tsconfig.json", target),
        ("web/src/io/bridge/worker.ts", PATHS_CODE),
        ("web/src/ui/index.ts", "export const ui = 1;\n"),
    ];
    files.extend_from_slice(extra);
    files
}

const PATHS_MISSING: &str = "{ \"compilerOptions\": { \"paths\": { \"#engine\": [\"../crates/wasm/pkg/br_wasm.d.ts\"] } } }\n";

#[test]
fn a_paths_alias_to_a_build_output_is_the_declared_edge() {
    let dir = repo(&paths_repo(PATHS_MISSING, &[]));
    let output = run(&dir, &["lint", "--strict", "--format", "text"]);
    let text = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(!text.contains("stale-edge"), "{text}");
    let sites = sites_of(&brief(&dir), "bridge", "wasm");
    assert_eq!(sites.len(), 1, "{sites:?}");
    assert_eq!(sites[0]["via"], "alias-to-build-output");
    let neighbors = stdout(&run(&dir, &["neighbors", "bridge"]));
    assert!(!neighbors.contains("blind spots: none"), "{neighbors}");
    assert!(
        neighbors.contains(
            "alias `#engine` (tsconfig `paths`) points to `crates/wasm/pkg/br_wasm.d.ts`, which has no file in the repository"
        ),
        "{neighbors}"
    );
}

#[test]
fn another_node_importing_a_paths_alias_to_a_build_output_is_an_undeclared_edge() {
    let dir = repo(&paths_repo(
        PATHS_MISSING,
        &[("web/src/ui/view.ts", PATHS_CODE)],
    ));
    let output = run(&dir, &["lint", "--format", "text"]);
    let text = stdout(&output);
    assert!(
        text.contains("error[undeclared-edge]: `ui` imports `wasm`"),
        "{text}"
    );
    assert_eq!(output.status.code(), Some(1), "{text}");
}

#[test]
fn a_package_imports_key_to_a_build_output_is_the_declared_edge() {
    let contract = "flowchart LR
  ui
  bridge
  wasm
  bridge --> wasm
%% map wasm: web/pkg/
%% map bridge: web/src/io/bridge/
%% map ui: web/src/ui/
";
    let files = [
        ("architecture.mmd", contract),
        ("web/.gitignore", "pkg/\n"),
        (
            "web/package.json",
            "{ \"name\": \"web\", \"imports\": { \"#engine\": \"./pkg/br_wasm.js\" } }\n",
        ),
        ("web/pkg/.keep.txt", ""),
        ("web/src/io/bridge/worker.ts", PATHS_CODE),
        ("web/src/ui/index.ts", "export const ui = 1;\n"),
        ("web/src/ui/view.ts", PATHS_CODE),
    ];
    let dir = repo(&files);
    let text = stdout(&run(&dir, &["lint", "--format", "text"]));
    assert!(
        text.contains("error[undeclared-edge]: `ui` imports `wasm`"),
        "{text}"
    );
    assert!(!text.contains("stale-edge"), "{text}");
    let sites = sites_of(&brief(&dir), "bridge", "wasm");
    assert_eq!(sites.len(), 1, "{sites:?}");
    assert_eq!(sites[0]["via"], "alias-to-build-output");
    let neighbors = stdout(&run(&dir, &["neighbors", "bridge"]));
    assert!(
        neighbors.contains(
            "alias `#engine` (package `imports`) points to `web/pkg/br_wasm.js`, which has no file in the repository"
        ),
        "{neighbors}"
    );
}

#[test]
fn a_paths_target_with_known_files_below_it_stays_silent() {
    let target =
        "{ \"compilerOptions\": { \"paths\": { \"#engine\": [\"../crates/wasm/src\"] } } }\n";
    let dir = repo(&paths_repo(target, &[]));
    let text = stdout(&run(&dir, &["lint", "--format", "text"]));
    assert!(!text.contains("alias-target-missing"), "{text}");
    assert!(!text.contains("#engine"), "{text}");
    let sites = sites_of(&brief(&dir), "bridge", "wasm");
    assert!(sites.is_empty(), "{sites:?}");
}

#[test]
fn the_paths_verdict_does_not_depend_on_the_build_having_run() {
    let missing = repo(&paths_repo(PATHS_MISSING, &[]));
    let built = repo(&paths_repo(
        PATHS_MISSING,
        &[("crates/wasm/pkg/br_wasm.d.ts", "export class Engine {}\n")],
    ));
    for args in [
        &["lint", "--strict", "--format", "json"][..],
        &["lint", "--format", "text"],
        &["brief", "--format", "json"],
        &["brief"],
        &["neighbors", "bridge"],
    ] {
        assert_eq!(
            stdout(&run(&missing, args)),
            stdout(&run(&built, args)),
            "{args:?}"
        );
    }
}
