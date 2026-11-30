//! `include_str!` and its kin with a raw string literal, which names a file as a plain one does.

use super::fixtures::{pairs, repo};
use crate::code::SkipReason;

#[test]
fn a_raw_string_literal_embeds_a_file_like_a_plain_one() {
    let repo = repo(&[
        (
            "src/lib.rs",
            "const A: &str = include_str!(r\"x.txt\");\nconst B: &[u8] = include_bytes!(r#\"x.txt\"#);\nconst C: &str = include_str!(\"x.txt\");\n",
        ),
        ("src/x.txt", ""),
    ]);
    assert_eq!(
        repo.edges("src/lib.rs"),
        pairs(&[(1, "src/x.txt"), (2, "src/x.txt"), (3, "src/x.txt")])
    );
}

#[test]
fn a_computed_embed_path_is_a_dynamic_skip() {
    let repo = repo(&[
        (
            "src/lib.rs",
            "const A: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/x.txt\"));\nconst B: &[u8] = include_bytes!(path_of!());\ninclude!(concat!(\"a\", \".rs\"));\nconst C: &str = include_str!(\"x.txt\");\n",
        ),
        ("src/x.txt", ""),
    ]);
    assert_eq!(repo.edges("src/lib.rs"), pairs(&[(4, "src/x.txt")]));
    let skipped = repo.imports("src/lib.rs").skipped;
    let lines: Vec<(u32, SkipReason)> = skipped.iter().map(|s| (s.at.line, s.reason)).collect();
    assert_eq!(
        lines,
        [
            (1, SkipReason::DynamicSpecifier),
            (2, SkipReason::DynamicSpecifier),
            (3, SkipReason::DynamicSpecifier)
        ]
    );
}
