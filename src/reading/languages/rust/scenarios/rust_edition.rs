//! Rust 2015 crates: a `use` path and a leading `::` start at the crate root, unless the first name
//! is a dependency.

use super::fixtures::{Repo, pairs, repo};

fn manifest(edition: &str, dependencies: &str) -> String {
    format!(
        "[package]\nname = \"shop\"\nversion = \"0.1.0\"\n{edition}\n[dependencies]\n{dependencies}\n"
    )
}

/// A crate with the module `a`, and the module `b` that holds `body`.
fn crate_with(edition: &str, body: &str) -> Repo {
    repo(&[
        ("Cargo.toml", &manifest(edition, "")),
        ("src/lib.rs", "pub mod a;\npub mod b;\n"),
        ("src/a.rs", "pub struct Thing;\npub fn f() {}\n"),
        ("src/b.rs", body),
    ])
}

const A: &str = "src/a.rs";

#[test]
fn a_missing_or_2015_edition_reads_a_use_path_from_the_crate_root() {
    for edition in ["", "edition = \"2015\""] {
        let repo = crate_with(edition, "use a::Thing;\npub use a::{Thing as T, f};\n");
        assert_eq!(repo.edges("src/b.rs"), pairs(&[(1, A), (2, A)]));
    }
}

#[test]
fn later_editions_keep_a_bare_use_path_unfollowed() {
    for edition in ["2018", "2021", "2024", "2030"] {
        let repo = crate_with(&format!("edition = \"{edition}\""), "use a::Thing;\n");
        assert_eq!(repo.edges("src/b.rs"), Vec::new(), "edition {edition}");
    }
}

#[test]
fn a_workspace_member_inherits_its_edition() {
    let member = "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition.workspace = true\n";
    let edges = |workspace: &str| {
        repo(&[
            ("Cargo.toml", workspace),
            ("m/Cargo.toml", member),
            ("m/src/lib.rs", "pub mod a;\npub mod b;\n"),
            ("m/src/a.rs", "pub struct Thing;\n"),
            ("m/src/b.rs", "use a::Thing;\n"),
        ])
        .edges("m/src/b.rs")
    };
    let head = "[workspace]\nmembers = [\"m\"]\n[workspace.package]\n";
    assert_eq!(
        edges(&format!("{head}edition = \"2015\"\n")),
        pairs(&[(1, "m/src/a.rs")])
    );
    assert_eq!(edges(&format!("{head}edition = \"2021\"\n")), Vec::new());
    // why: a workspace that sets no edition leaves the member at Cargo's default, 2015.
    assert_eq!(
        edges(&format!("{head}version = \"1\"\n")),
        pairs(&[(1, "m/src/a.rs")])
    );
    // why: so does a workspace with no `[workspace.package]` table at all.
    assert_eq!(
        edges("[workspace]\nmembers = [\"m\"]\n"),
        pairs(&[(1, "m/src/a.rs")])
    );
}

#[test]
fn a_dependency_is_the_extern_crate_in_a_use_path() {
    let repo = repo(&[
        ("a_lib/Cargo.toml", "[package]\nname = \"a-lib\"\n"),
        ("a_lib/src/lib.rs", "pub struct Thing;\n"),
        (
            "Cargo.toml",
            &manifest(
                "",
                "alpha = { path = \"a_lib\", package = \"a-lib\" }\na-lib = \"1\"",
            ),
        ),
        (
            "src/lib.rs",
            "pub mod a;\nuse a_lib::Thing;\nuse alpha::Thing as T;\nuse a::X;\n",
        ),
        ("src/a.rs", "pub struct X;\n"),
    ]);
    let lib = "a_lib/src/lib.rs";
    assert_eq!(
        repo.edges("src/lib.rs"),
        pairs(&[(2, lib), (3, lib), (4, A)])
    );
}

#[test]
fn a_leading_double_colon_is_the_crate_root_in_use_code_and_macros() {
    let repo = crate_with(
        "",
        "use ::a::Thing;\nfn f() { ::a::f(); }\nfn g() { println!(\"{}\", ::a::f()); }\n",
    );
    assert_eq!(repo.edges("src/b.rs"), pairs(&[(1, A), (2, A), (3, A)]));
}

#[test]
fn a_leading_double_colon_names_a_dependency_as_the_extern_crate() {
    let repo = repo(&[
        ("a_lib/Cargo.toml", "[package]\nname = \"a-lib\"\n"),
        ("a_lib/src/lib.rs", "pub fn g() {}\n"),
        ("Cargo.toml", &manifest("", "a-lib = \"1\"")),
        (
            "src/lib.rs",
            "pub mod a;\nuse ::a_lib::g;\nfn f() { ::a_lib::g(); }\n",
        ),
        ("src/a.rs", ""),
    ]);
    let lib = "a_lib/src/lib.rs";
    assert_eq!(repo.edges("src/lib.rs"), pairs(&[(2, lib), (3, lib)]));
}

#[test]
fn std_is_never_the_crate_root() {
    let repo = crate_with("", "use std::fmt;\nuse ::std::io;\n");
    assert_eq!(repo.edges("src/b.rs"), Vec::new());
}

#[test]
fn a_path_in_code_without_a_leading_double_colon_stays_relative() {
    let repo = crate_with("", "fn f() { a::f(); }\n");
    assert_eq!(repo.edges("src/b.rs"), Vec::new());
    // why: the `use` binds `a` to the root module, so the call is read through it and the `use` is the edge.
    let repo = crate_with("", "use a;\nfn f() { a::f(); }\n");
    assert_eq!(repo.edges("src/b.rs"), pairs(&[(1, A)]));
}

#[test]
fn a_reexport_through_a_2015_path_is_followed() {
    let repo = repo(&[
        ("Cargo.toml", &manifest("", "")),
        (
            "src/lib.rs",
            "pub mod a;\npub mod b;\npub mod c;\npub use a::Thing;\npub use b::*;\n",
        ),
        ("src/a.rs", "pub struct Thing;\n"),
        ("src/b.rs", "pub struct Other;\n"),
        ("src/c.rs", "use crate::Thing;\nuse crate::Other;\n"),
    ]);
    assert_eq!(repo.edges("src/c.rs"), pairs(&[(1, A), (2, "src/b.rs")]));
}

#[test]
fn a_test_module_and_a_path_module_still_see_the_crate_root() {
    let repo = repo(&[
        ("Cargo.toml", &manifest("", "")),
        (
            "src/lib.rs",
            "pub mod a;\n#[path = \"x/impl.rs\"]\npub mod b;\n",
        ),
        ("src/a.rs", "pub struct Thing;\n"),
        (
            "src/x/impl.rs",
            "use a::Thing;\n#[cfg(test)]\nmod tests {\n    use a::Thing;\n}\n",
        ),
    ]);
    assert_eq!(repo.edges("src/x/impl.rs"), pairs(&[(1, A), (4, A)]));
}

#[test]
fn a_binary_reaches_its_own_library_crate_in_2015() {
    let repo = repo(&[
        ("Cargo.toml", &manifest("", "")),
        ("src/lib.rs", "pub mod lint;\n"),
        ("src/lint.rs", "pub fn run() {}\n"),
        (
            "src/main.rs",
            "extern crate shop;\nuse shop::lint;\nfn main() { lint::run(); }\n",
        ),
    ]);
    assert!(
        repo.edges("src/main.rs")
            .iter()
            .any(|(line, target)| *line == 2 && target == "src/lint.rs")
    );
}

#[test]
fn a_crate_root_module_named_like_a_dependency_wins_in_every_file() {
    let repo = repo(&[
        ("a_lib/Cargo.toml", "[package]\nname = \"a-lib\"\n"),
        ("a_lib/src/lib.rs", "pub struct A;\n"),
        ("Cargo.toml", &manifest("", "a-lib = \"1\"")),
        ("src/lib.rs", "pub mod a_lib;\npub mod b;\nuse a_lib::A;\n"),
        ("src/a_lib.rs", "pub struct A;\n"),
        ("src/b.rs", "use a_lib::A;\nfn f() { ::a_lib::A; }\n"),
    ]);
    assert_eq!(repo.edges("src/lib.rs"), pairs(&[(3, "src/a_lib.rs")]));
    // why: a 2015 `use` path and a leading `::` start at the crate root, whatever file holds them.
    assert_eq!(
        repo.edges("src/b.rs"),
        pairs(&[(1, "src/a_lib.rs"), (2, "src/a_lib.rs")])
    );
}
