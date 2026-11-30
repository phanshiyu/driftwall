//! Regressions of the contract editor: each test failed before the fix it names.

use super::{EditOp, apply};

fn directive(kind: &str, subject: &str, value: Option<&str>) -> EditOp {
    EditOp::SetDirective {
        kind: kind.to_owned(),
        subject: subject.to_owned(),
        value: value.map(str::to_owned),
    }
}

const MODULES: &str = "flowchart LR\n  a\n  %% map a: src/a/\n  %% map feat-*: src/feat/\n";

#[test]
fn a_module_form_map_is_replaced_in_place() {
    let after = apply(MODULES, &[directive("map", "feat-*", Some("src/f2/"))]).unwrap();
    assert_eq!(
        after,
        "flowchart LR\n  a\n  %% map a: src/a/\n  %% map feat-*: src/f2/\n"
    );
}

#[test]
fn a_module_form_map_is_removed() {
    let after = apply(MODULES, &[directive("map", "feat-*", None)]).unwrap();
    assert_eq!(after, "flowchart LR\n  a\n  %% map a: src/a/\n");
}
