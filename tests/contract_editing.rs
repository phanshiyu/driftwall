//! The wire shape of the contract editor: ops in as tagged `snake_case` JSON, the outline out.

use driftwall::diagram::{EditOp, apply, outline};

const SRC: &str = "flowchart LR\n  subgraph g[\"G\"]\n    a\n  end\n  b\n  a -->|uses| b\n  %% budget a: files 2\n";

#[test]
fn ops_read_from_tagged_snake_case_json() {
    let ops: Vec<EditOp> = serde_json::from_str(
        r#"[
            {"op": "add_node", "id": "c", "label": "See", "parent": "g"},
            {"op": "add_edge", "from": "c", "to": "b", "kind": "planned-type-test"},
            {"op": "set_directive", "kind": "budget", "subject": "c", "value": "files 1"},
            {"op": "set_edge_kind", "from": "a", "to": "b", "kind": "type"},
            {"op": "delete_edge", "from": "c", "to": "b"},
            {"op": "move_node", "id": "c"},
            {"op": "rename_id", "from": "c", "to": "d"}
        ]"#,
    )
    .unwrap();
    let after = apply(SRC, &ops).unwrap();
    assert_eq!(
        after,
        "flowchart LR\n  subgraph g[\"G\"]\n    a\n  end\n  b\n  d[\"See\"]\n  a -->|type| b\n  %% budget a: files 2\n  %% budget d: files 1\n"
    );
    let back: Vec<EditOp> = serde_json::from_str(&serde_json::to_string(&ops).unwrap()).unwrap();
    assert_eq!(back, ops);
}

#[test]
fn an_unknown_op_or_kind_is_a_json_error() {
    assert!(serde_json::from_str::<EditOp>(r#"{"op": "explode"}"#).is_err());
    let bad = r#"{"op": "add_edge", "from": "a", "to": "b", "kind": "sideways"}"#;
    assert!(serde_json::from_str::<EditOp>(bad).is_err());
}

#[test]
fn a_failure_serialises_with_its_index_and_reason() {
    let ops = [
        EditOp::AddNode {
            id: "c".to_owned(),
            label: None,
            parent: None,
        },
        EditOp::DeleteNode {
            id: "zzz".to_owned(),
        },
    ];
    let err = apply(SRC, &ops).unwrap_err();
    let json = serde_json::to_value(&err).unwrap();
    assert_eq!(json["index"], 1);
    assert!(json["reason"].as_str().unwrap().contains("zzz"));
}

#[test]
fn the_outline_serialises_with_snake_case_fields_and_kebab_kinds() {
    let json = serde_json::to_value(outline(SRC).unwrap()).unwrap();
    assert_eq!(json["header_line"], 1);
    assert_eq!(json["boundaries"][0]["end_line"], 4);
    assert_eq!(json["nodes"][0]["parent"], "g");
    assert_eq!(json["edges"][0]["kind"], "implemented");
    assert_eq!(json["edges"][0]["label"], "uses");
    assert_eq!(json["directives"][0]["subject"], "a");
    assert_eq!(json["directives"][0]["text"], "budget a: files 2");
}
