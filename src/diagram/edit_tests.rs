//! Tests of the contract editor: each op, each failure, and the text it must not touch.

use super::{EditOp, apply, outline, parse};
use crate::contract::EdgeKind;

const SHOP: &str = "%% shop
flowchart LR

  subgraph core[\"Core\"]
    a[\"A\"]
    b
  end

  subgraph edge
    store
  end

  top
  a --> b
  b -.-> store
  store -->|test| a

  %% budget a: files 3, lines 100
  %% map a: src/a/
  %% packages a: serde
  %% order: core > edge
";

fn s(text: &str) -> String {
    text.to_owned()
}

/// The lines of `before` that are not in `after` and the lines of `after` not in `before`, by the
/// longest common run of lines, both sorted.
fn diff(before: &str, after: &str) -> (Vec<String>, Vec<String>) {
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    let mut table = vec![vec![0_usize; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            table[i][j] = if old[i] == new[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let (mut removed, mut added) = (Vec::new(), Vec::new());
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            i += 1;
            j += 1;
        } else if j == new.len() || (i < old.len() && table[i + 1][j] >= table[i][j + 1]) {
            removed.push(old[i].to_owned());
            i += 1;
        } else {
            added.push(new[j].to_owned());
            j += 1;
        }
    }
    removed.sort();
    added.sort();
    (removed, added)
}

/// Asserts the only lines that differ are `removed` (gone from `before`) and `added` (new in
/// `after`), and that the line ends and the final newline are as they were.
fn assert_touches(before: &str, after: &str, removed: &[&str], added: &[&str]) {
    let (got_removed, got_added) = diff(before, after);
    let mut want_removed: Vec<String> = removed.iter().map(|l| (*l).to_owned()).collect();
    let mut want_added: Vec<String> = added.iter().map(|l| (*l).to_owned()).collect();
    want_removed.sort();
    want_added.sort();
    assert_eq!(got_removed, want_removed, "removed lines\n{after}");
    assert_eq!(got_added, want_added, "added lines\n{after}");
    assert_eq!(
        before.ends_with('\n'),
        after.ends_with('\n'),
        "final newline"
    );
    if before.contains("\r\n") {
        assert_eq!(
            after.matches('\n').count(),
            after.matches("\r\n").count(),
            "line ends"
        );
    } else {
        assert!(!after.contains('\r'), "line ends");
    }
}

fn run(source: &str, op: EditOp) -> String {
    apply(source, &[op]).unwrap()
}

fn fail(source: &str, op: EditOp) -> String {
    let err = apply(source, &[op]).unwrap_err();
    assert_eq!(err.index, 0);
    err.reason
}

fn add_node(id: &str, label: Option<&str>, parent: Option<&str>) -> EditOp {
    EditOp::AddNode {
        id: s(id),
        label: label.map(s),
        parent: parent.map(s),
    }
}

fn add_boundary(id: &str, label: Option<&str>, parent: Option<&str>) -> EditOp {
    EditOp::AddBoundary {
        id: s(id),
        label: label.map(s),
        parent: parent.map(s),
    }
}

fn set_label(id: &str, label: Option<&str>) -> EditOp {
    EditOp::SetLabel {
        id: s(id),
        label: label.map(s),
    }
}

fn move_node(id: &str, parent: Option<&str>) -> EditOp {
    EditOp::MoveNode {
        id: s(id),
        parent: parent.map(s),
    }
}

fn delete_node(id: &str) -> EditOp {
    EditOp::DeleteNode { id: s(id) }
}

fn delete_boundary(id: &str) -> EditOp {
    EditOp::DeleteBoundary { id: s(id) }
}

fn add_edge(from: &str, to: &str, kind: EdgeKind) -> EditOp {
    EditOp::AddEdge {
        from: s(from),
        to: s(to),
        kind,
    }
}

fn edge_kind(from: &str, to: &str, kind: EdgeKind) -> EditOp {
    EditOp::SetEdgeKind {
        from: s(from),
        to: s(to),
        kind,
    }
}

fn directive(kind: &str, subject: &str, value: Option<&str>) -> EditOp {
    EditOp::SetDirective {
        kind: s(kind),
        subject: s(subject),
        value: value.map(s),
    }
}

fn rename(from: &str, to: &str) -> EditOp {
    EditOp::RenameId {
        from: s(from),
        to: s(to),
    }
}

fn line_of(text: &str, wanted: &str) -> usize {
    text.lines().position(|line| line == wanted).unwrap() + 1
}

#[test]
fn add_node_goes_after_the_last_top_level_node_with_its_indentation() {
    let after = run(SHOP, add_node("extra", Some("Extra"), None));
    assert_touches(SHOP, &after, &[], &["  extra[\"Extra\"]"]);
    assert_eq!(
        line_of(&after, "  extra[\"Extra\"]"),
        line_of(&after, "  top") + 1
    );
}

#[test]
fn add_node_goes_after_the_last_node_of_its_boundary() {
    let after = run(SHOP, add_node("c", None, Some("core")));
    assert_touches(SHOP, &after, &[], &["    c"]);
    assert_eq!(line_of(&after, "    c"), line_of(&after, "    b") + 1);
}

#[test]
fn add_node_into_an_empty_boundary_follows_the_subgraph_line_one_step_deeper() {
    let source = "flowchart LR\n  subgraph g\n  end\n";
    let after = run(source, add_node("x", None, Some("g")));
    assert_eq!(after, "flowchart LR\n  subgraph g\n    x\n  end\n");
}

#[test]
fn add_node_into_an_empty_file_follows_the_header_one_step_deeper() {
    assert_eq!(
        run("flowchart LR\n", add_node("x", Some("X"), None)),
        "flowchart LR\n  x[\"X\"]\n"
    );
}

#[test]
fn add_node_with_no_top_level_node_goes_after_the_header() {
    let source = "flowchart LR\n  subgraph g\n    x\n  end\n";
    let after = run(source, add_node("y", None, None));
    assert_eq!(after, "flowchart LR\n  y\n  subgraph g\n    x\n  end\n");
}

#[test]
fn add_node_detects_the_indent_step_of_the_file() {
    let four = "flowchart LR\n    subgraph g\n    end\n";
    assert_eq!(
        run(four, add_node("x", None, Some("g"))),
        "flowchart LR\n    subgraph g\n        x\n    end\n"
    );
    let tabs = "flowchart LR\n\tsubgraph g\n\tend\n";
    assert_eq!(
        run(tabs, add_node("x", None, Some("g"))),
        "flowchart LR\n\tsubgraph g\n\t\tx\n\tend\n"
    );
}

#[test]
fn add_node_failures_say_why() {
    assert!(fail(SHOP, add_node("1x", None, None)).contains("not a valid id"));
    assert!(fail(SHOP, add_node("a", None, None)).contains("already declared on line 5"));
    assert!(fail(SHOP, add_node("core", None, None)).contains("already declared on line 4"));
    assert!(fail(SHOP, add_node("x", None, Some("nope"))).contains("not a declared boundary"));
    assert!(fail(SHOP, add_node("x", None, Some("a"))).contains("not a declared boundary"));
    assert!(fail(SHOP, add_node("x", Some("say \"hi\""), None)).contains("no escape"));
    assert!(fail(SHOP, add_node("x", Some(""), None)).contains("empty label"));
    assert!(fail(SHOP, add_node("x", Some("   "), None)).contains("empty label"));
    assert!(fail(SHOP, set_label("a", Some(" \t "))).contains("empty label"));
    assert!(fail(SHOP, add_node("x", Some("a\nb"), None)).contains("line break"));
    assert!(fail(SHOP, add_node("end", None, None)).contains("end"));
}

#[test]
fn set_label_sets_replaces_and_removes_a_node_label() {
    let set = run(SHOP, set_label("b", Some("Bee")));
    assert_touches(SHOP, &set, &["    b"], &["    b[\"Bee\"]"]);
    let replaced = run(SHOP, set_label("a", Some("Ay")));
    assert_touches(SHOP, &replaced, &["    a[\"A\"]"], &["    a[\"Ay\"]"]);
    let removed = run(SHOP, set_label("a", None));
    assert_touches(SHOP, &removed, &["    a[\"A\"]"], &["    a"]);
}

#[test]
fn set_label_works_on_a_boundary() {
    let set = run(SHOP, set_label("edge", Some("Edge")));
    assert_touches(
        SHOP,
        &set,
        &["  subgraph edge"],
        &["  subgraph edge[\"Edge\"]"],
    );
    let removed = run(SHOP, set_label("core", None));
    assert_touches(
        SHOP,
        &removed,
        &["  subgraph core[\"Core\"]"],
        &["  subgraph core"],
    );
}

#[test]
fn set_label_failures_say_why() {
    assert!(fail(SHOP, set_label("zzz", None)).contains("not a declared node or boundary"));
    assert!(fail(SHOP, set_label("a", Some("x\"y"))).contains("no escape"));
}

#[test]
fn move_node_into_another_boundary_is_reindented_after_its_last_node() {
    let after = run(SHOP, move_node("top", Some("edge")));
    assert_touches(SHOP, &after, &["  top"], &["    top"]);
    assert_eq!(line_of(&after, "    top"), line_of(&after, "    store") + 1);
}

#[test]
fn move_node_to_the_top_level_is_reindented() {
    let after = run(SHOP, move_node("a", None));
    assert_touches(SHOP, &after, &["    a[\"A\"]"], &["  a[\"A\"]"]);
    assert_eq!(line_of(&after, "  a[\"A\"]"), line_of(&after, "  top") + 1);
}

#[test]
fn move_node_to_where_it_already_is_changes_nothing() {
    assert_eq!(run(SHOP, move_node("a", Some("core"))), SHOP);
}

#[test]
fn move_node_failures_say_why() {
    assert!(fail(SHOP, move_node("core", None)).contains("not a declared node"));
    assert!(fail(SHOP, move_node("a", Some("zzz"))).contains("not a declared boundary"));
    let boundary_edge = "flowchart LR\n  subgraph g\n    x\n  end\n  y\n  g --> y\n";
    assert!(fail(boundary_edge, move_node("x", None)).contains('g'));
}

#[test]
fn delete_node_removes_its_edges_and_subject_directives() {
    let after = run(SHOP, delete_node("a"));
    assert_touches(
        SHOP,
        &after,
        &[
            "    a[\"A\"]",
            "  a --> b",
            "  store -->|test| a",
            "  %% budget a: files 3, lines 100",
            "  %% map a: src/a/",
            "  %% packages a: serde",
        ],
        &[],
    );
}

#[test]
fn delete_node_keeps_the_comment_above_it() {
    let source = "flowchart LR\n  %% about x\n  x\n  y\n";
    assert_eq!(
        run(source, delete_node("x")),
        "flowchart LR\n  %% about x\n  y\n"
    );
}

#[test]
fn delete_node_removes_a_facade_line_that_names_only_it() {
    let source = "flowchart LR\n  a\n  b\n  %% facade a\n";
    assert_eq!(run(source, delete_node("a")), "flowchart LR\n  b\n");
}

#[test]
fn delete_node_fails_while_another_rule_still_names_it() {
    let deny = "flowchart LR\n  subgraph ui\n    view\n  end\n  subgraph core\n    db\n  end\n  %% order open: ui > core\n  %% deny view: db\n";
    parse(deny).unwrap();
    let reason = fail(deny, delete_node("view"));
    assert!(reason.contains("still named on line 9"), "{reason}");
    assert!(reason.contains("%% deny view: db"), "{reason}");
    assert!(fail(deny, delete_node("db")).contains("still named on line 9"));
    let shared = "flowchart LR\n  a\n  b\n  %% facade a, b\n";
    assert!(fail(shared, delete_node("a")).contains("%% facade a, b"));
    let each = "flowchart LR\n  subgraph f\n    subgraph x\n      x-m\n    end\n  end\n  shared\n  %% each f: m --> shared\n";
    parse(each).unwrap();
    assert!(fail(each, delete_node("shared")).contains("%% each f: m --> shared"));
    let ordered =
        "flowchart LR\n  subgraph u\n    a\n  end\n  subgraph v\n    b\n  end\n  %% order: u > v\n";
    assert!(fail(ordered, delete_boundary("u")).contains("still holds"));
}

#[test]
fn delete_node_fails_for_an_unknown_node_and_for_a_boundary() {
    assert!(fail(SHOP, delete_node("zzz")).contains("not a declared node"));
    assert!(fail(SHOP, delete_node("core")).contains("not a declared node"));
}

#[test]
fn delete_node_fails_when_it_empties_a_boundary_with_an_edge() {
    let source = "flowchart LR\n  subgraph g\n    x\n  end\n  y\n  g --> y\n";
    let err = apply(source, &[delete_node("x")]).unwrap_err();
    assert_eq!(err.index, 0);
    assert!(err.reason.contains("declares no node"), "{err}");
}

#[test]
fn add_boundary_goes_after_the_last_top_level_end() {
    let after = run(SHOP, add_boundary("more", Some("More"), None));
    assert_touches(SHOP, &after, &[], &["  subgraph more[\"More\"]", "  end"]);
    assert_eq!(
        line_of(&after, "  subgraph more[\"More\"]"),
        line_of(&after, "    store") + 2
    );
}

#[test]
fn add_boundary_inside_a_boundary_follows_its_last_boundary_or_node() {
    let nested = run(SHOP, add_boundary("inner", None, Some("core")));
    assert_touches(SHOP, &nested, &[], &["    subgraph inner", "    end"]);
    assert_eq!(
        line_of(&nested, "    subgraph inner"),
        line_of(&nested, "    b") + 1
    );
    let second = run(&nested, add_boundary("other", Some("O"), Some("core")));
    assert_touches(
        &nested,
        &second,
        &[],
        &["    subgraph other[\"O\"]", "    end"],
    );
    assert_eq!(
        line_of(&second, "    subgraph other[\"O\"]"),
        line_of(&second, "    subgraph inner") + 2
    );
}

#[test]
fn add_boundary_with_no_boundary_goes_after_the_last_top_level_node() {
    let source = "flowchart LR\n  a\n  b\n\n  a --> b\n";
    assert_eq!(
        run(source, add_boundary("g", None, None)),
        "flowchart LR\n  a\n  b\n  subgraph g\n  end\n\n  a --> b\n"
    );
    assert_eq!(
        run("flowchart LR\n", add_boundary("g", None, None)),
        "flowchart LR\n  subgraph g\n  end\n"
    );
}

#[test]
fn add_boundary_failures_say_why() {
    assert!(fail(SHOP, add_boundary("core", None, None)).contains("already declared"));
    assert!(fail(SHOP, add_boundary("a", None, None)).contains("already declared"));
    assert!(fail(SHOP, add_boundary("x y", None, None)).contains("not a valid id"));
    assert!(fail(SHOP, add_boundary("x", None, Some("zzz"))).contains("not a declared boundary"));
    assert!(fail(SHOP, add_boundary("x", Some("\""), None)).contains("no escape"));
}

#[test]
fn delete_boundary_removes_an_empty_one() {
    let source = "flowchart LR\n  subgraph hollow\n  end\n  a\n";
    assert_eq!(
        run(source, delete_boundary("hollow")),
        "flowchart LR\n  a\n"
    );
}

#[test]
fn delete_boundary_fails_while_it_holds_something_or_is_named() {
    assert!(fail(SHOP, delete_boundary("core")).contains("still holds line 5"));
    assert!(fail(SHOP, delete_boundary("zzz")).contains("not a declared boundary"));
    let nested = "flowchart LR\n  subgraph g\n    subgraph h\n    end\n  end\n";
    assert!(fail(nested, delete_boundary("g")).contains("still holds line 3"));
    let named =
        "flowchart LR\n  subgraph u\n  end\n  subgraph v\n    b\n  end\n  %% order: u > v\n";
    assert!(fail(named, delete_boundary("u")).contains("%% order: u > v"));
    let edged = "flowchart LR\n  subgraph g\n    x\n  end\n  y\n  y --> g\n";
    assert!(fail(edged, delete_boundary("g")).contains("still holds"));
}

#[test]
fn add_edge_goes_after_the_last_edge_line() {
    let after = run(SHOP, add_edge("top", "b", EdgeKind::Implemented));
    assert_touches(SHOP, &after, &[], &["  top --> b"]);
    assert_eq!(
        line_of(&after, "  top --> b"),
        line_of(&after, "  store -->|test| a") + 1
    );
}

#[test]
fn add_edge_writes_every_kind_with_its_arrow() {
    let kinds = [
        (EdgeKind::Implemented, "-->"),
        (EdgeKind::Planned, "-.->"),
        (EdgeKind::Test, "-->|test|"),
        (EdgeKind::PlannedTest, "-.->|test|"),
        (EdgeKind::Type, "-->|type|"),
        (EdgeKind::PlannedType, "-.->|type|"),
        (EdgeKind::TypeTest, "-->|type, test|"),
        (EdgeKind::PlannedTypeTest, "-.->|type, test|"),
    ];
    for (kind, arrow) in kinds {
        let line = format!("  top {arrow} b");
        let after = run(SHOP, add_edge("top", "b", kind));
        assert_touches(SHOP, &after, &[], &[line.as_str()]);
        let edge = outline(&after).unwrap().edges.pop_if(|e| e.from == "top");
        assert_eq!(edge.unwrap().kind, kind);
    }
}

#[test]
fn add_edge_with_no_edges_goes_after_the_last_top_level_node_or_boundary() {
    let node_last = "flowchart LR\n  subgraph g\n    x\n  end\n  y\n  z\n";
    assert_eq!(
        run(node_last, add_edge("y", "z", EdgeKind::Planned)),
        format!("{node_last}  y -.-> z\n")
    );
    let boundary_last = "flowchart LR\n  y\n  subgraph g\n    x\n  end\n";
    assert_eq!(
        run(boundary_last, add_edge("y", "g", EdgeKind::Implemented)),
        format!("{boundary_last}  y --> g\n")
    );
    assert_eq!(
        run(
            "flowchart LR\n  subgraph g\n    x\n  end\n  subgraph h\n    y\n  end\n",
            add_edge("g", "h", EdgeKind::Type)
        ),
        "flowchart LR\n  subgraph g\n    x\n  end\n  subgraph h\n    y\n  end\n  g -->|type| h\n"
    );
}

#[test]
fn add_edge_failures_say_why() {
    assert!(
        fail(SHOP, add_edge("a", "b", EdgeKind::Planned))
            .contains("already has an edge on line 14")
    );
    assert!(
        fail(SHOP, add_edge("a", "zzz", EdgeKind::Planned))
            .contains("not a declared node or boundary")
    );
    assert!(fail(SHOP, add_edge("x y", "a", EdgeKind::Planned)).contains("not a valid id"));
    assert!(fail(SHOP, add_edge("a", "a", EdgeKind::Planned)).contains('a'));
    let reverse = run(SHOP, add_edge("b", "a", EdgeKind::Planned));
    assert!(reverse.contains("  b -.-> a"));
}

#[test]
fn delete_edge_removes_its_line() {
    let after = run(
        SHOP,
        EditOp::DeleteEdge {
            from: s("b"),
            to: s("store"),
        },
    );
    assert_touches(SHOP, &after, &["  b -.-> store"], &[]);
    let err = fail(
        SHOP,
        EditOp::DeleteEdge {
            from: s("store"),
            to: s("b"),
        },
    );
    assert!(err.contains("no edge from `store` to `b`"));
}

#[test]
fn set_edge_kind_rewrites_only_that_line() {
    let after = run(SHOP, edge_kind("a", "b", EdgeKind::TypeTest));
    assert_touches(SHOP, &after, &["  a --> b"], &["  a -->|type, test| b"]);
    let planned = run(SHOP, edge_kind("a", "b", EdgeKind::Planned));
    assert_touches(SHOP, &planned, &["  a --> b"], &["  a -.-> b"]);
}

#[test]
fn set_edge_kind_keeps_a_display_label_only_for_a_plain_kind() {
    let source = "flowchart LR\n  a\n  b\n  a -->|uses| b\n";
    assert_eq!(
        run(source, edge_kind("a", "b", EdgeKind::Planned)),
        "flowchart LR\n  a\n  b\n  a -.->|uses| b\n"
    );
    assert_eq!(
        run(source, edge_kind("a", "b", EdgeKind::Test)),
        "flowchart LR\n  a\n  b\n  a -->|test| b\n"
    );
    assert_eq!(
        run(source, edge_kind("a", "b", EdgeKind::Implemented)),
        source
    );
}

#[test]
fn set_edge_kind_failures_say_why() {
    assert!(fail(SHOP, edge_kind("b", "a", EdgeKind::Test)).contains("no edge from `b` to `a`"));
}

#[test]
fn set_directive_replaces_the_line_in_place() {
    let after = run(SHOP, directive("budget", "a", Some("files 4")));
    assert_touches(
        SHOP,
        &after,
        &["  %% budget a: files 3, lines 100"],
        &["  %% budget a: files 4"],
    );
    assert_eq!(line_of(&after, "  %% budget a: files 4"), 18);
}

#[test]
fn set_directive_keeps_the_first_line_and_removes_the_others() {
    let source =
        "flowchart LR\n  a\n  %% map a: src/a/\n  b\n  %% map a: src/b/\n  %% map b: src/c/\n";
    assert_eq!(
        run(source, directive("map", "a", Some("src/x/"))),
        "flowchart LR\n  a\n  %% map a: src/x/\n  b\n  %% map b: src/c/\n"
    );
    assert_eq!(
        run(source, directive("map", "a", None)),
        "flowchart LR\n  a\n  b\n  %% map b: src/c/\n"
    );
}

#[test]
fn set_directive_adds_after_the_last_line_of_its_kind() {
    let after = run(SHOP, directive("budget", "b", Some("lines 50")));
    assert_touches(SHOP, &after, &[], &["  %% budget b: lines 50"]);
    assert_eq!(line_of(&after, "  %% budget b: lines 50"), 19);
}

#[test]
fn set_directive_with_no_line_of_its_kind_goes_to_the_end_of_the_file() {
    let after = run(SHOP, directive("exports", "a", Some("A, B")));
    assert_touches(SHOP, &after, &[], &["  %% exports a: A, B"]);
    assert!(after.ends_with("  %% order: core > edge\n  %% exports a: A, B\n"));
    let bare = "flowchart LR\n  a\n\n\n";
    assert_eq!(
        run(bare, directive("packages", "a", Some(""))),
        "flowchart LR\n  a\n  %% packages a:\n\n\n"
    );
}

#[test]
fn set_directive_writes_an_empty_packages_list_and_removes_a_line() {
    let after = run(SHOP, directive("packages", "a", Some("")));
    assert_touches(
        SHOP,
        &after,
        &["  %% packages a: serde"],
        &["  %% packages a:"],
    );
    let gone = run(SHOP, directive("map", "a", None));
    assert_touches(SHOP, &gone, &["  %% map a: src/a/"], &[]);
    assert_eq!(run(SHOP, directive("map", "b", None)), SHOP);
}

#[test]
fn set_directive_does_not_rewrite_a_line_that_is_already_right() {
    assert_eq!(run(SHOP, directive("packages", "a", Some("serde"))), SHOP);
}

#[test]
fn set_directive_failures_say_why() {
    assert!(fail(SHOP, directive("order", "a", Some("b"))).contains("not a subject directive"));
    assert!(fail(SHOP, directive("budget", "a b", Some("files 1"))).contains("not a valid id"));
    assert!(fail(SHOP, directive("budget", "a", Some("files 1\n%% x"))).contains("line break"));
    assert!(fail(SHOP, directive("budget", "zzz", Some("files 1"))).contains("zzz"));
    assert!(fail(SHOP, directive("budget", "a", Some("speed 1"))).contains("budget"));
}

#[test]
fn rename_id_rewrites_a_node_everywhere_it_is_named() {
    let after = run(SHOP, rename("a", "alpha"));
    assert_touches(
        SHOP,
        &after,
        &[
            "    a[\"A\"]",
            "  a --> b",
            "  store -->|test| a",
            "  %% budget a: files 3, lines 100",
            "  %% map a: src/a/",
            "  %% packages a: serde",
        ],
        &[
            "    alpha[\"A\"]",
            "  alpha --> b",
            "  store -->|test| alpha",
            "  %% budget alpha: files 3, lines 100",
            "  %% map alpha: src/a/",
            "  %% packages alpha: serde",
        ],
    );
}

#[test]
fn rename_id_rewrites_a_boundary_and_its_directive_bodies() {
    let after = run(SHOP, rename("core", "domain"));
    assert_touches(
        SHOP,
        &after,
        &["  subgraph core[\"Core\"]", "  %% order: core > edge"],
        &["  subgraph domain[\"Core\"]", "  %% order: domain > edge"],
    );
}

#[test]
fn rename_id_matches_whole_ids_only() {
    let source = "flowchart LR
  subgraph x
    n-x
  end
  subgraph xy
    xy-n
  end
  p
  q
  p-->x
  x -->|test| xy
  q --> p
  %% order: x > xy
  %% facade p, q
";
    parse(source).unwrap();
    let after = run(source, rename("x", "w"));
    assert_touches(
        source,
        &after,
        &[
            "  subgraph x",
            "  p-->x",
            "  x -->|test| xy",
            "  %% order: x > xy",
        ],
        &[
            "  subgraph w",
            "  p-->w",
            "  w -->|test| xy",
            "  %% order: w > xy",
        ],
    );
    let after = run(source, rename("p", "r"));
    assert_touches(
        source,
        &after,
        &["  p", "  p-->x", "  q --> p", "  %% facade p, q"],
        &["  r", "  r-->x", "  q --> r", "  %% facade r, q"],
    );
}

#[test]
fn rename_id_rewrites_a_deny_line_and_the_subject_of_an_each_line() {
    let source = "flowchart LR
  subgraph app
    ui
  end
  subgraph core
    db
  end
  %% order open: app > core
  %% deny ui: db
";
    let after = run(source, rename("ui", "view"));
    assert_touches(
        source,
        &after,
        &["    ui", "  %% deny ui: db"],
        &["    view", "  %% deny view: db"],
    );
    let each = "flowchart LR
  subgraph f
    subgraph x
      x-m
    end
  end
  shared
  %% each f: m --> shared
";
    let after = run(each, rename("f", "feats"));
    assert_touches(
        each,
        &after,
        &["  subgraph f", "  %% each f: m --> shared"],
        &["  subgraph feats", "  %% each feats: m --> shared"],
    );
    assert!(fail(each, rename("shared", "common")).contains("%% each f: m --> shared"));
}

#[test]
fn rename_id_fixes_an_undrawable_id() {
    let source = "flowchart LR\n  class\n  b\n  class --> b\n";
    assert_eq!(parse(source).unwrap().undrawable_ids.len(), 1);
    let after = run(source, rename("class", "klass"));
    assert_eq!(after, "flowchart LR\n  klass\n  b\n  klass --> b\n");
    assert_eq!(parse(&after).unwrap().undrawable_ids.len(), 0);
}

#[test]
fn rename_id_failures_say_why() {
    assert!(fail(SHOP, rename("a", "b")).contains("already declared on line 6"));
    assert!(fail(SHOP, rename("a", "core")).contains("already declared on line 4"));
    assert!(fail(SHOP, rename("zzz", "q")).contains("not a declared node or boundary"));
    assert!(fail(SHOP, rename("a", "9")).contains("not a valid id"));
    assert_eq!(run(SHOP, rename("a", "a")), SHOP);
}

#[test]
fn remove_line_removes_a_bare_comment_before_the_header_and_blank_lines() {
    let source = "%% top\n%%\nflowchart LR\n  a\n\n  b\n";
    assert_eq!(
        run(source, EditOp::RemoveLine { line: 2 }),
        "%% top\nflowchart LR\n  a\n\n  b\n"
    );
    assert_eq!(
        run(source, EditOp::RemoveLine { line: 5 }),
        "%% top\n%%\nflowchart LR\n  a\n  b\n"
    );
    let crlf = "%%\r\nflowchart LR\r\n  a\r\n";
    assert_eq!(
        run(crlf, EditOp::RemoveLine { line: 1 }),
        "flowchart LR\r\n  a\r\n"
    );
}

#[test]
fn remove_line_fails_on_anything_else() {
    let source = "%% top\n%%\nflowchart LR\n  a\n  %%\n";
    for line in [1, 3, 4, 5] {
        assert!(
            fail(source, EditOp::RemoveLine { line }).contains("not a blank line"),
            "{line}"
        );
    }
    assert!(fail(source, EditOp::RemoveLine { line: 0 }).contains("no line 0"));
    assert!(fail(source, EditOp::RemoveLine { line: 9 }).contains("no line 9"));
}

#[test]
fn set_source_replaces_the_text_when_it_parses() {
    assert_eq!(
        run(
            SHOP,
            EditOp::SetSource {
                text: s("flowchart TB\n  q\n")
            }
        ),
        "flowchart TB\n  q\n"
    );
    let repaired = apply(
        "not a contract",
        &[EditOp::SetSource {
            text: s("flowchart LR\n"),
        }],
    );
    assert_eq!(repaired.unwrap(), "flowchart LR\n");
    let reason = fail(
        SHOP,
        EditOp::SetSource {
            text: s("flowchart LR\n  a -->\n"),
        },
    );
    assert!(reason.contains("line 2"), "{reason}");
}

#[test]
fn ops_apply_in_order_and_atomically() {
    let ops = [
        add_node("x", None, None),
        add_edge("x", "top", EdgeKind::Planned),
        add_node("x", None, None),
        delete_node("a"),
    ];
    let err = apply(SHOP, &ops).unwrap_err();
    assert_eq!(err.index, 2);
    assert!(err.reason.contains("already declared on line 14"), "{err}");
    let done = apply(SHOP, &ops[..2]).unwrap();
    assert!(done.contains("  x -.-> top"));
    assert_eq!(apply(SHOP, &[]).unwrap(), SHOP);
}

#[test]
fn a_source_that_does_not_parse_fails_every_op_but_set_source() {
    let err = apply("garbage\n", &[add_node("x", None, None)]).unwrap_err();
    assert_eq!(err.index, 0);
    assert!(err.reason.contains("flowchart"), "{err}");
}

#[test]
fn an_edit_that_breaks_the_contract_fails_with_the_parse_error() {
    let source = "flowchart LR\n  subgraph g\n    x\n  end\n  y\n  g --> y\n";
    let err = apply(source, &[move_node("x", None)]).unwrap_err();
    assert!(err.reason.contains("line"), "{err}");
}

#[test]
fn a_crlf_file_stays_crlf() {
    let crlf = SHOP.replace('\n', "\r\n");
    let ops = [
        add_node("x", None, Some("core")),
        add_boundary("g", None, None),
        add_edge("x", "top", EdgeKind::Test),
        directive("exports", "a", Some("A")),
        delete_node("store"),
    ];
    let after = apply(&crlf, &ops).unwrap();
    assert_eq!(after.matches('\n').count(), after.matches("\r\n").count());
    assert!(after.ends_with("\r\n"));
    assert_eq!(after.replace("\r\n", "\n"), apply(SHOP, &ops).unwrap());
}

#[test]
fn a_missing_final_newline_stays_missing() {
    let bare = SHOP.trim_end_matches('\n');
    let added = run(bare, directive("exports", "a", Some("A")));
    assert_eq!(added, format!("{bare}\n  %% exports a: A"));
    let removed = run(&added, directive("exports", "a", None));
    assert_eq!(removed, bare);
    let node = run("flowchart LR\n  a", add_node("b", None, None));
    assert_eq!(node, "flowchart LR\n  a\n  b");
    let boundary = run("flowchart LR\n  a", add_boundary("g", None, None));
    assert_eq!(boundary, "flowchart LR\n  a\n  subgraph g\n  end");
}

#[test]
fn a_byte_order_mark_stays() {
    let source = "\u{feff}flowchart LR\n  a\n";
    assert_eq!(
        run(source, add_node("b", None, None)),
        "\u{feff}flowchart LR\n  a\n  b\n"
    );
    let bare = "\u{feff}%%\nflowchart LR\n  a\n";
    assert_eq!(
        run(bare, EditOp::RemoveLine { line: 1 }),
        "flowchart LR\n  a\n"
    );
}
