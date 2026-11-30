//! The crate roots Cargo finds on its own besides `lib.rs` and `main.rs`: a file of `src/bin`, of
//! `tests`, `examples` and `benches`, and `build.rs`. Each is a crate of its own.

use super::fixtures::{pairs, repo};

const MANIFEST: &str = "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";

#[test]
fn a_file_of_src_bin_is_its_own_crate_root() {
    let repo = repo(&[
        ("Cargo.toml", MANIFEST),
        ("src/lib.rs", "pub struct L;\n"),
        (
            "src/bin/tool.rs",
            "mod helper;\nuse crate::helper::H;\nuse helper::H as G;\n",
        ),
        ("src/bin/helper.rs", "pub struct H;\n"),
    ]);
    assert_eq!(
        repo.edges("src/bin/tool.rs"),
        pairs(&[(2, "src/bin/helper.rs"), (3, "src/bin/helper.rs")])
    );
}

#[test]
fn a_test_example_or_bench_file_is_its_own_crate_root() {
    for dir in ["tests", "examples", "benches"] {
        let entry = format!("{dir}/it.rs");
        let helper = format!("{dir}/common/mod.rs");
        let repo = repo(&[
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", ""),
            (
                &entry,
                "mod common;\nuse common::help;\nuse crate::common::help as h;\n",
            ),
            (&helper, "pub fn help() {}\n"),
        ]);
        assert_eq!(
            repo.edges(&entry),
            pairs(&[(2, &helper), (3, &helper)]),
            "{dir}"
        );
    }
}

#[test]
fn build_rs_is_its_own_crate_root() {
    let repo = repo(&[
        ("Cargo.toml", MANIFEST),
        ("src/lib.rs", ""),
        ("build.rs", "mod gen;\nuse crate::gen::make;\n"),
        ("gen.rs", "pub fn make() {}\n"),
    ]);
    assert_eq!(repo.edges("build.rs"), pairs(&[(2, "gen.rs")]));
}

#[test]
fn a_directory_named_tests_inside_src_is_a_module_of_the_library() {
    let repo = repo(&[
        ("Cargo.toml", MANIFEST),
        ("src/lib.rs", "mod tests;\npub mod a;\n"),
        ("src/a.rs", "pub struct A;\n"),
        ("src/tests/case.rs", "use crate::a::A;\n"),
    ]);
    assert_eq!(repo.edges("src/tests/case.rs"), pairs(&[(1, "src/a.rs")]));
}
