//! Tests of the outline: every statement of a contract with its line.

use super::{outline, parse};
use crate::contract::EdgeKind;

const SRC: &str = "%% shop
flowchart LR

  subgraph core[\"Core\"]
    subgraph inner
      a[\"A\"]
    end
    b
  end

  top
  a -->|uses| b
  b -.-> top
  a -->|type, test| top
  core --> top

  %% budget a: files 3
  %% map a: src/a/
  %% packages b:
  %% forbid-packages a: x
  %% exports a: A, B
  %% budget top: lines 5
  %% facade a
  %% no-cycles
  %% no-cycles: boundaries
  %% tests: isolated
  %% just a note
";

#[test]
fn nodes_and_boundaries_carry_labels_parents_and_lines() {
    let found = outline(SRC).unwrap();
    assert_eq!(found.header_line, 2);
    let boundaries: Vec<_> = found
        .boundaries
        .iter()
        .map(|b| {
            (
                b.id.as_str(),
                b.label.as_deref(),
                b.parent.as_deref(),
                b.line,
                b.end_line,
            )
        })
        .collect();
    assert_eq!(
        boundaries,
        [
            ("core", Some("Core"), None, 4, 9),
            ("inner", None, Some("core"), 5, 7)
        ]
    );
    let nodes: Vec<_> = found
        .nodes
        .iter()
        .map(|n| {
            (
                n.id.as_str(),
                n.label.as_deref(),
                n.parent.as_deref(),
                n.line,
            )
        })
        .collect();
    assert_eq!(
        nodes,
        [
            ("a", Some("A"), Some("inner"), 6),
            ("b", None, Some("core"), 8),
            ("top", None, None, 11)
        ]
    );
}

#[test]
fn edges_carry_their_kind_and_display_label() {
    let found = outline(SRC).unwrap();
    let edges: Vec<_> = found
        .edges
        .iter()
        .map(|e| {
            (
                e.from.as_str(),
                e.to.as_str(),
                e.kind,
                e.label.as_deref(),
                e.line,
            )
        })
        .collect();
    assert_eq!(
        edges,
        [
            ("a", "b", EdgeKind::Implemented, Some("uses"), 12),
            ("b", "top", EdgeKind::Planned, None, 13),
            ("a", "top", EdgeKind::TypeTest, None, 14),
            ("core", "top", EdgeKind::Implemented, None, 15),
        ]
    );
}

#[test]
fn directives_carry_kind_subject_text_and_line_and_plain_comments_are_left_out() {
    let found = outline(SRC).unwrap();
    let directives: Vec<_> = found
        .directives
        .iter()
        .map(|d| {
            (
                d.kind.as_str(),
                d.subject.as_deref(),
                d.text.as_str(),
                d.line,
            )
        })
        .collect();
    assert_eq!(
        directives,
        [
            ("budget", Some("a"), "budget a: files 3", 17),
            ("map", Some("a"), "map a: src/a/", 18),
            ("packages", Some("b"), "packages b:", 19),
            ("forbid-packages", Some("a"), "forbid-packages a: x", 20),
            ("exports", Some("a"), "exports a: A, B", 21),
            ("budget", Some("top"), "budget top: lines 5", 22),
            ("facade", Some("a"), "facade a", 23),
            ("no-cycles", None, "no-cycles", 24),
            ("no-cycles", None, "no-cycles: boundaries", 25),
            ("tests", None, "tests: isolated", 26),
        ]
    );
}

#[test]
fn the_kinds_of_the_other_rule_directives_are_named() {
    let src = "flowchart LR
  subgraph app
    ui
  end
  subgraph core
    db
  end
  %% order open: app > core
  %% deny ui: db
  %% isolated: app
";
    let kinds: Vec<_> = outline(src)
        .unwrap()
        .directives
        .iter()
        .map(|d| (d.kind.clone(), d.subject.clone()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("order-open".to_owned(), None),
            ("deny".to_owned(), Some("ui".to_owned())),
            ("isolated".to_owned(), None)
        ]
    );
}

#[test]
fn a_facade_with_several_nodes_has_no_subject() {
    let found = outline("flowchart LR\n  a\n  b\n  %% facade a, b\n").unwrap();
    assert_eq!(found.directives[0].subject, None);
}

#[test]
fn an_outline_of_a_contract_that_does_not_parse_is_the_parse_error() {
    let src = "flowchart LR\n  a --> b\n";
    assert_eq!(outline(src).unwrap_err(), parse(src).unwrap_err());
}

#[test]
fn crlf_and_a_byte_order_mark_give_the_same_lines() {
    let found =
        outline("\u{feff}%% top\r\nflowchart LR\r\n  a\r\n  %% budget a: files 1\r\n").unwrap();
    assert_eq!(found.header_line, 2);
    assert_eq!((found.nodes[0].line, found.directives[0].line), (3, 4));
}
