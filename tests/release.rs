//! The npm package is published by trusted publishing (an OIDC id-token), never a stored token,
//! and `release.yml` keeps the hand fix for dist 0.34's broken local `uses:` path.

use std::fs;
use std::path::Path;

fn read(path: &str) -> std::io::Result<String> {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path))
}

#[test]
fn release_calls_the_local_publish_workflow_with_an_id_token() {
    let release = read(".github/workflows/release.yml").unwrap();
    assert!(
        release.contains("uses: ./.github/workflows/publish-npm.yml"),
        "release.yml must call ./.github/workflows/publish-npm.yml; after `dist generate`, fix \
         dist's `uses: $/.github/...` line by hand"
    );
    assert!(
        !release.contains("uses: $/"),
        "dist's broken `uses: $/` path is back"
    );
    assert!(
        release.contains("\"id-token\": \"write\""),
        "the publish job needs id-token: write"
    );
}

#[test]
fn no_workflow_uses_an_npm_token() {
    for workflow in [
        ".github/workflows/release.yml",
        ".github/workflows/publish-npm.yml",
    ] {
        let text = read(workflow).unwrap();
        assert!(
            !text.contains("NPM_TOKEN"),
            "{workflow} must not use NPM_TOKEN"
        );
        assert!(
            !text.contains("NODE_AUTH_TOKEN"),
            "{workflow} must not use NODE_AUTH_TOKEN"
        );
    }
}

#[test]
fn publishing_uses_an_npm_new_enough_for_trusted_publishing() {
    let publish = read(".github/workflows/publish-npm.yml").unwrap();
    assert!(publish.contains("id-token: write"));
    let version = publish
        .split_once("npm install --global --ignore-scripts npm@")
        .and_then(|(_, rest)| rest.split_whitespace().next())
        .unwrap();
    let parts: Vec<u32> = version
        .split('.')
        .map(|part| part.parse().unwrap())
        .collect();
    assert_eq!(
        parts.len(),
        3,
        "npm must be an exact version, not `{version}`"
    );
    assert!(parts >= vec![11, 5, 1], "npm {version} is too old");
}

/// An action a workflow uses, from `uses: name@commit # version`.
struct Action {
    name: String,
    commit: String,
    version: String,
}

/// Every action a workflow uses; a local workflow has no commit and is left out.
fn actions(workflow: &str) -> Vec<Action> {
    workflow
        .lines()
        .filter_map(|line| line.trim().trim_start_matches("- ").strip_prefix("uses: "))
        .filter(|used| !used.starts_with("./"))
        .map(|used| {
            let (action, version) = used.split_once(" # ").unwrap_or((used, ""));
            let (name, commit) = action.split_once('@').unwrap_or((action, ""));
            Action {
                name: name.to_owned(),
                commit: commit.trim().to_owned(),
                version: version.to_owned(),
            }
        })
        .collect()
}

#[test]
fn every_action_is_pinned_to_a_commit_and_names_its_version() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(".github/workflows");
    let mut seen = 0;
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        for action in actions(&fs::read_to_string(&path).unwrap()) {
            seen += 1;
            assert!(
                action.commit.len() == 40 && action.commit.chars().all(|c| c.is_ascii_hexdigit()),
                "{}: `{}@{}` must name a full commit",
                path.display(),
                action.name,
                action.commit
            );
            assert!(
                action.version.starts_with('v'),
                "{}: `{}` needs its version as a comment, such as `# v6`; Renovate reads it",
                path.display(),
                action.name
            );
        }
    }
    assert!(seen > 0, "no action found");
}

#[test]
fn dist_generates_the_commits_release_yml_uses() {
    let config: toml::Table = toml::from_str(&read("dist-workspace.toml").unwrap()).unwrap();
    let commits = config["dist"]["github-action-commits"].as_table().unwrap();
    for action in actions(&read(".github/workflows/release.yml").unwrap()) {
        assert_eq!(
            commits.get(&action.name).and_then(toml::Value::as_str),
            Some(action.commit.as_str()),
            "dist-workspace.toml and release.yml name different commits for {}",
            action.name
        );
    }
}
