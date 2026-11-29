//! The editor on driftwall's own contract: every op leaves a contract that parses and every line
//! it was not asked to touch as it was.

use super::{EditOp, apply, outline, parse};
use crate::contract::EdgeKind;

const OWN: &str = include_str!("../../architecture.mmd");

fn s(text: &str) -> String {
    text.to_owned()
}

/// The lines of `before` that `after` does not have, and the other way, as multisets.
fn changed(before: &str, after: &str) -> (Vec<String>, Vec<String>) {
    let mut removed: Vec<String> = before.lines().map(str::to_owned).collect();
    let mut added = Vec::new();
    for line in after.lines() {
        match removed.iter().position(|old| old == line) {
            Some(at) => {
                removed.remove(at);
            }
            None => added.push(line.to_owned()),
        }
    }
    removed.sort();
    added.sort();
    (removed, added)
}

fn run(op: EditOp) -> String {
    let after = apply(OWN, &[op]).unwrap();
    parse(&after).unwrap();
    after
}

fn check(after: &str, removed: &[&str], added: &[&str]) {
    let mut removed: Vec<String> = removed.iter().map(|l| (*l).to_owned()).collect();
    let mut added: Vec<String> = added.iter().map(|l| (*l).to_owned()).collect();
    removed.sort();
    added.sort();
    assert_eq!(changed(OWN, after), (removed, added));
}

/// The line of the contract that starts with `prefix`, so a test does not break when the contract's
/// own budgets or packages change.
fn own_line(prefix: &str) -> &'static str {
    OWN.lines().find(|l| l.starts_with(prefix)).unwrap()
}

fn position(text: &str, line: &str) -> usize {
    text.lines().position(|l| l == line).unwrap()
}

#[test]
fn add_boundary_node_and_edge() {
    let after = run(EditOp::AddBoundary {
        id: s("atelier"),
        label: Some(s("Atelier")),
        parent: None,
    });
    check(&after, &[], &["  subgraph atelier[\"Atelier\"]", "  end"]);
    let after = run(EditOp::AddNode {
        id: s("edit"),
        label: Some(s("edit: contract edits")),
        parent: Some(s("engine")),
    });
    check(&after, &[], &["    edit[\"edit: contract edits\"]"]);
    assert_eq!(
        position(&after, "    edit[\"edit: contract edits\"]"),
        position(
            &after,
            "    views[\"views: brief, neighbors, where, diff\"]"
        ) + 1
    );
    let after = run(EditOp::AddNode {
        id: s("extra"),
        label: None,
        parent: Some(s("languages")),
    });
    check(&after, &[], &["        extra"]);
    let after = run(EditOp::AddEdge {
        from: s("report"),
        to: s("diagram"),
        kind: EdgeKind::Planned,
    });
    check(&after, &[], &["  report -.-> diagram"]);
    assert_eq!(
        position(&after, "  report -.-> diagram"),
        position(&after, "  languages --> syntax") + 1
    );
}

#[test]
fn set_label_move_and_delete_a_node() {
    let after = run(EditOp::SetLabel {
        id: s("shell"),
        label: None,
    });
    check(
        &after,
        &["        shell[\"shell: source and script references\"]"],
        &["        shell"],
    );
    let after = run(EditOp::MoveNode {
        id: s("markup"),
        parent: None,
    });
    check(
        &after,
        &["    markup[\"markup: HTML and Svelte script scanner\"]"],
        &["  markup[\"markup: HTML and Svelte script scanner\"]"],
    );
    let after = run(EditOp::DeleteNode { id: s("markup") });
    check(
        &after,
        &[
            "    markup[\"markup: HTML and Svelte script scanner\"]",
            "  ownership --> markup",
            "  web --> markup",
            "  %% budget markup: lines 700, interface 3",
            "  %% packages markup:",
            "  %% map markup: src/markup/",
        ],
        &[],
    );
}

#[test]
fn delete_boundary_delete_edge_and_set_edge_kind() {
    let added = apply(
        OWN,
        &[EditOp::AddBoundary {
            id: s("hollow"),
            label: None,
            parent: Some(s("shared")),
        }],
    )
    .unwrap();
    let after = apply(&added, &[EditOp::DeleteBoundary { id: s("hollow") }]).unwrap();
    assert_eq!(after, OWN);
    let after = run(EditOp::DeleteEdge {
        from: s("cli"),
        to: s("views"),
    });
    check(&after, &["  cli --> views"], &[]);
    let after = run(EditOp::SetEdgeKind {
        from: s("tests"),
        to: s("views"),
        kind: EdgeKind::PlannedTest,
    });
    check(
        &after,
        &["  tests -->|test| views"],
        &["  tests -.->|test| views"],
    );
}

#[test]
fn set_directive_replaces_adds_and_removes() {
    let after = run(EditOp::SetDirective {
        kind: s("packages"),
        subject: s("diagram"),
        value: Some(s("serde, thiserror, toml")),
    });
    check(
        &after,
        &[own_line("  %% packages diagram:")],
        &["  %% packages diagram: serde, thiserror, toml"],
    );
    let after = run(EditOp::SetDirective {
        kind: s("budget"),
        subject: s("diagram"),
        value: Some(s("fan-out 2, files 30, lines 12000, interface 20")),
    });
    check(
        &after,
        &[own_line("  %% budget diagram:")],
        &["  %% budget diagram: fan-out 2, files 30, lines 12000, interface 20"],
    );
    let after = run(EditOp::SetDirective {
        kind: s("map"),
        subject: s("syntax"),
        value: None,
    });
    check(&after, &["  %% map syntax: src/reading/syntax/"], &[]);
    let after = run(EditOp::SetDirective {
        kind: s("forbid-packages"),
        subject: s("web"),
        value: Some(s("regex")),
    });
    check(&after, &[], &["  %% forbid-packages web: regex"]);
    assert!(after.ends_with("  %% forbid-packages web: regex\n"));
}

#[test]
fn rename_id_rewrites_a_node_named_in_maps_budgets_packages_and_edges() {
    let after = run(EditOp::RenameId {
        from: s("diagram"),
        to: s("drafting"),
    });
    // why: `drafting` is not in the contract, so naming it back restores every byte only if the rename touched exactly the ids.
    assert_eq!(after.replace("drafting", "diagram"), OWN);
    for line in [
        "    drafting[\"diagram: parse + render contract\"]",
        "  cli --> drafting",
        "  drafting --> contract",
        "  drafting --> results",
        "  init --> drafting",
        "  lint --> drafting",
        "  views --> drafting",
        "  tests -->|test| drafting",
    ] {
        assert!(after.lines().any(|l| l == line), "{line}");
    }
    for prefix in [
        "  %% budget drafting:",
        "  %% packages drafting:",
        "  %% map drafting:",
    ] {
        assert!(after.lines().any(|l| l.starts_with(prefix)), "{prefix}");
    }
    // why: a label that only mentions the word is not an id.
    assert!(after.contains("reconcile code graph vs diagram"));
    let outlined = outline(&after).unwrap();
    assert!(outlined.nodes.iter().any(|n| n.id == "drafting"));
    assert!(!outlined.nodes.iter().any(|n| n.id == "diagram"));
}

#[test]
fn rename_id_rewrites_a_boundary_and_a_node_named_in_exports_and_facade_lines() {
    let after = run(EditOp::RenameId {
        from: s("languages"),
        to: s("tongues"),
    });
    assert_eq!(after.replace("tongues", "languages"), OWN);
    assert!(after.contains("  %% isolated: tongues"));
    let after = run(EditOp::RenameId {
        from: s("imports"),
        to: s("collect"),
    });
    assert!(after.contains("  %% exports collect: Facades"));
    assert!(after.contains("  %% facade collect"));
    assert!(after.contains("  %% map collect: src/reading/imports/"));
    assert!(after.contains("  collect --> code"));
}

#[test]
fn remove_line_and_set_source() {
    let source = format!("%%\n{OWN}");
    let after = apply(&source, &[EditOp::RemoveLine { line: 1 }]).unwrap();
    assert_eq!(after, OWN);
    let blanks = apply(OWN, &[EditOp::RemoveLine { line: 5 }]).unwrap();
    check(&blanks, &[""], &[]);
    assert_eq!(
        apply("x", &[EditOp::SetSource { text: s(OWN) }]).unwrap(),
        OWN
    );
}
