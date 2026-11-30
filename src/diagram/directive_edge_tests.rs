//! Directive lines at the edge of their grammar: a bare keyword and numbers that are not whole.

use super::{DiagramError, parse};

fn with(extra: &str) -> String {
    format!("flowchart LR\n  a\n  b\n{extra}")
}

#[test]
fn a_bare_each_comment_is_a_contract_error_not_a_plain_comment() {
    // why: a comment whose first word is `each` and is not a template is an error (Edge templates).
    for line in ["%% each\n", "%% each   \n", "%%each\n"] {
        let error = parse(&with(line)).unwrap_err();
        assert!(
            matches!(&error, DiagramError::MalformedRule { rule, line: 4, .. } if rule == "each"),
            "{line:?}: {error:?}"
        );
    }
}

#[test]
fn a_comment_that_only_starts_with_each_stays_plain() {
    assert!(parse(&with("%% eachother is a word\n%% each: not a template\n")).is_ok());
}

#[test]
fn a_render_marker_depth_with_a_plus_sign_is_a_bad_marker() {
    let contract = parse(&with("")).unwrap();
    let block = |depth: &str| {
        format!("<!-- driftwall render --depth {depth} -->\n<!-- driftwall render end -->\n")
    };
    assert!(super::sync(&block("1"), &contract, None, "architecture.mmd").is_ok());
    assert!(matches!(
        super::sync(&block("+1"), &contract, None, "architecture.mmd"),
        Err(super::PictureError::BadMarker { line: 1, .. })
    ));
}

#[test]
fn a_budget_limit_with_a_plus_sign_is_not_a_whole_number() {
    let error = parse(&with("%% budget a: files +1\n")).unwrap_err();
    assert!(
        matches!(&error, DiagramError::MalformedRule { rule, .. } if rule == "budget"),
        "{error:?}"
    );
    assert!(parse(&with("%% budget a: files 1\n")).is_ok());
}
