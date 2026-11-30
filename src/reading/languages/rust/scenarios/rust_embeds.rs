//! `include_str!` and its kin with a raw string literal, which names a file as a plain one does.

use super::fixtures::{pairs, repo};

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
