//! Go: imports of the packages of the modules that `go.mod` files declare, resolved to the files
//! of the package directory.

use super::fixtures::{Repo, repo};
use crate::code::SkipReason;

const MOD: (&str, &str) = ("go.mod", "module example.com/shop\n\ngo 1.22\n");

/// (line, target, symbols, `test_only`) of every resolved import of `file`.
fn found(r: &Repo, file: &str) -> Vec<(u32, String, Vec<String>, bool)> {
    r.imports(file)
        .resolved
        .iter()
        .map(|i| {
            (
                i.at.line,
                i.target.display().to_string(),
                i.symbols.iter().map(ToString::to_string).collect(),
                i.test_only,
            )
        })
        .collect()
}

/// (line, name, kind, `test_only`) of every package use of `file`.
fn packages(r: &Repo, file: &str) -> Vec<(u32, String, &'static str, bool)> {
    r.imports(file)
        .packages
        .iter()
        .map(|p| (p.at.line, p.name.clone(), p.kind.as_str(), p.test_only))
        .collect()
}

fn targets(r: &Repo, file: &str) -> Vec<String> {
    r.edges(file)
        .into_iter()
        .map(|(_, target)| target)
        .collect()
}

#[test]
fn an_import_of_a_package_of_the_module_resolves_to_every_file_of_its_directory() {
    let r = repo(&[
        MOD,
        ("internal/store/a.go", "package store\n"),
        ("internal/store/b.go", "package store\n"),
        ("internal/store/b_test.go", "package store\n"),
        ("internal/store/sub/c.go", "package sub\n"),
        (
            "cmd/app/main.go",
            "package main\n\nimport \"example.com/shop/internal/store\"\n",
        ),
    ]);
    assert_eq!(
        found(&r, "cmd/app/main.go"),
        [
            (3, "internal/store/a.go".to_owned(), vec![], false),
            (3, "internal/store/b.go".to_owned(), vec![], false),
        ],
        "no test file, no subdirectory"
    );
}

#[test]
fn every_import_form_is_read_at_the_line_of_its_own_spec() {
    let r = repo(&[
        MOD,
        ("a/a.go", "package a\n"),
        ("b/b.go", "package b\n"),
        ("c/c.go", "package c\n"),
        ("d/d.go", "package d\n"),
        ("e/e.go", "package e\n"),
        (
            "main.go",
            "package main\n\nimport \"example.com/shop/a\"\nimport x \"example.com/shop/b\"\n\nimport (\n\t. \"example.com/shop/c\"\n\t_ \"example.com/shop/d\"\n\t`example.com/shop/e`\n)\n",
        ),
    ]);
    assert_eq!(
        r.edges("main.go"),
        [
            (3, "a/a.go".to_owned()),
            (4, "b/b.go".to_owned()),
            (7, "c/c.go".to_owned()),
            (8, "d/d.go".to_owned()),
            (9, "e/e.go".to_owned()),
        ]
    );
}

#[test]
fn the_module_path_is_read_quoted_and_with_comments() {
    let r = repo(&[
        (
            "go.mod",
            "// the shop\nmodule \"example.com/shop\" // main module\n",
        ),
        ("store/s.go", "package store\n"),
        (
            "main.go",
            "package main\nimport \"example.com/shop/store\"\n",
        ),
    ]);
    assert_eq!(targets(&r, "main.go"), ["store/s.go"]);
}

#[test]
fn the_longest_module_path_wins_and_the_root_of_a_module_is_its_directory() {
    let r = repo(&[
        MOD,
        ("store/s.go", "package store\n"),
        ("tools/go.mod", "module example.com/shop/tools\n"),
        ("tools/store/t.go", "package store\n"),
        ("tools/main.go", "package main\n"),
        (
            "main.go",
            "package main\nimport (\n\t\"example.com/shop/store\"\n\t\"example.com/shop/tools/store\"\n)\n",
        ),
    ]);
    assert_eq!(
        r.edges("main.go"),
        [
            (3, "store/s.go".to_owned()),
            (4, "tools/store/t.go".to_owned())
        ]
    );
}

#[test]
fn the_module_path_alone_is_the_package_in_the_module_root() {
    let r = repo(&[
        MOD,
        ("shop.go", "package shop\n"),
        (
            "cmd/app/main.go",
            "package main\nimport \"example.com/shop\"\n",
        ),
    ]);
    assert_eq!(targets(&r, "cmd/app/main.go"), ["shop.go"]);
}

#[test]
fn a_nested_module_resolves_below_its_own_directory() {
    let r = repo(&[
        ("svc/go.mod", "module example.com/svc\n"),
        ("svc/api/a.go", "package api\n"),
        (
            "svc/main.go",
            "package main\nimport \"example.com/svc/api\"\n",
        ),
    ]);
    assert_eq!(targets(&r, "svc/main.go"), ["svc/api/a.go"]);
}

#[test]
fn a_directory_without_a_non_test_file_is_an_unresolved_import() {
    let r = repo(&[
        MOD,
        ("only/o_test.go", "package only\n"),
        ("sub/deep/d.go", "package deep\n"),
        (
            "main.go",
            "package main\nimport (\n\t\"example.com/shop/only\"\n\t\"example.com/shop/sub\"\n\t\"example.com/shop/missing\"\n)\n",
        ),
    ]);
    assert_eq!(
        r.unresolved("main.go"),
        [
            (3, "example.com/shop/only".to_owned()),
            (4, "example.com/shop/sub".to_owned()),
            (5, "example.com/shop/missing".to_owned()),
        ]
    );
    assert_eq!(packages(&r, "main.go"), []);
}

#[test]
fn an_import_that_lands_on_the_importing_file_is_dropped() {
    let r = repo(&[
        MOD,
        ("lib/a.go", "package lib\nimport \"example.com/shop/lib\"\n"),
        ("lib/b.go", "package lib\n"),
    ]);
    assert_eq!(targets(&r, "lib/a.go"), ["lib/b.go"]);
    let alone = repo(&[
        MOD,
        ("lib/a.go", "package lib\nimport \"example.com/shop/lib\"\n"),
    ]);
    assert_eq!(targets(&alone, "lib/a.go"), Vec::<String>::new());
    assert_eq!(alone.unresolved("lib/a.go"), []);
}

#[test]
fn a_replace_to_a_local_module_directory_resolves_below_it() {
    let r = repo(&[
        (
            "go.mod",
            "module example.com/shop\n\nrequire example.com/kit v0.0.0\n\nreplace example.com/kit => ./third/kit\n",
        ),
        ("third/kit/go.mod", "module example.org/other\n"),
        ("third/kit/log/l.go", "package log\n"),
        ("main.go", "package main\nimport \"example.com/kit/log\"\n"),
    ]);
    assert_eq!(targets(&r, "main.go"), ["third/kit/log/l.go"]);
    assert_eq!(packages(&r, "main.go"), []);
}

#[test]
fn replaces_in_a_block_with_versions_and_parent_directories_are_followed() {
    let r = repo(&[
        (
            "app/go.mod",
            "module example.com/app\n\nreplace (\n\texample.com/kit v1.2.3 => ../kit // local\n\texample.com/far => github.com/x/far v1.0.0\n)\n",
        ),
        ("kit/go.mod", "module example.org/kit\n"),
        ("kit/k.go", "package kit\n"),
        (
            "app/main.go",
            "package main\nimport (\n\t\"example.com/kit\"\n\t\"example.com/far\"\n)\n",
        ),
    ]);
    assert_eq!(r.edges("app/main.go"), [(3, "kit/k.go".to_owned())]);
    assert_eq!(
        packages(&r, "app/main.go"),
        [(4, "example.com/far".to_owned(), "third-party", false)]
    );
}

#[test]
fn a_replace_whose_directory_holds_no_module_of_the_repository_is_not_followed() {
    let r = repo(&[
        (
            "go.mod",
            "module example.com/shop\nreplace example.com/kit => ./kit\n",
        ),
        ("kit/k.go", "package kit\n"),
        ("main.go", "package main\nimport \"example.com/kit\"\n"),
    ]);
    assert_eq!(r.edges("main.go"), []);
    assert_eq!(
        packages(&r, "main.go"),
        [(2, "example.com/kit".to_owned(), "third-party", false)]
    );
}

#[test]
fn a_relative_import_is_relative_to_the_importing_file() {
    let r = repo(&[
        (
            "legacy/main.go",
            "package main\nimport (\n\t\"./util\"\n\t\"../shared\"\n\t\"../../out\"\n\t\"./none\"\n)\n",
        ),
        ("legacy/util/u.go", "package util\n"),
        ("shared/s.go", "package shared\n"),
    ]);
    assert_eq!(
        r.edges("legacy/main.go"),
        [
            (3, "legacy/util/u.go".to_owned()),
            (4, "shared/s.go".to_owned())
        ]
    );
    assert_eq!(r.unresolved("legacy/main.go"), [(6, "./none".to_owned())]);
}

#[test]
fn cgo_is_neither_an_edge_nor_a_package() {
    let r = repo(&[
        MOD,
        ("c.go", "package c\n\n// #include <stdio.h>\nimport \"C\"\n"),
    ]);
    let imports = r.imports("c.go");
    assert!(imports.resolved.is_empty() && imports.packages.is_empty());
    assert!(imports.unresolved.is_empty() && imports.skipped.is_empty());
}

#[test]
fn a_path_whose_first_element_has_no_dot_is_the_standard_library_named_by_that_element() {
    let r = repo(&[
        MOD,
        (
            "main.go",
            "package main\nimport (\n\t\"fmt\"\n\t\"net/http\"\n\t\"net/url\"\n\t\"encoding/json\"\n)\n",
        ),
    ]);
    assert_eq!(
        packages(&r, "main.go"),
        [
            (3, "fmt".to_owned(), "stdlib", false),
            (4, "net".to_owned(), "stdlib", false),
            (5, "net".to_owned(), "stdlib", false),
            (6, "encoding".to_owned(), "stdlib", false),
        ]
    );
}

#[test]
fn a_third_party_package_is_the_longest_required_module_of_the_importing_files_module() {
    let r = repo(&[
        (
            "go.mod",
            "module example.com/shop\n\nrequire github.com/acme/kit v1.0.0 // indirect\n\nrequire (\n\tgithub.com/acme/kit/v2 v2.1.0\n\tgolang.org/x/text v0.3.0\n)\n",
        ),
        (
            "svc/go.mod",
            "module example.com/svc\nrequire github.com/other/lib v1.0.0\n",
        ),
        (
            "main.go",
            "package main\nimport (\n\t\"github.com/acme/kit/v2/log\"\n\t\"github.com/acme/kit/db\"\n\t\"golang.org/x/text/language\"\n\t\"github.com/unknown/thing/sub\"\n\t\"github.com/other/lib\"\n)\n",
        ),
        (
            "svc/main.go",
            "package main\nimport \"github.com/other/lib/x\"\n",
        ),
    ]);
    assert_eq!(
        packages(&r, "main.go"),
        [
            (3, "github.com/acme/kit/v2".to_owned(), "third-party", false),
            (4, "github.com/acme/kit".to_owned(), "third-party", false),
            (5, "golang.org/x/text".to_owned(), "third-party", false),
            (
                6,
                "github.com/unknown/thing/sub".to_owned(),
                "third-party",
                false
            ),
            (7, "github.com/other/lib".to_owned(), "third-party", false),
        ],
        "the root module does not require github.com/other/lib"
    );
    assert_eq!(
        packages(&r, "svc/main.go"),
        [(2, "github.com/other/lib".to_owned(), "third-party", false)]
    );
}

#[test]
fn the_symbols_of_an_import_are_what_the_file_selects_from_its_local_name() {
    let r = repo(&[
        MOD,
        ("store/s.go", "package store\n"),
        ("api/a.go", "package api\n"),
        (
            "main.go",
            "package main\n\nimport (\n\t\"example.com/shop/store\"\n\tweb \"example.com/shop/api\"\n)\n\nvar c store.Client\n\nfunc main() {\n\tstore.Open()\n\tstore.Open()\n\tweb.Serve(store.Close)\n\tother.Thing()\n}\n",
        ),
    ]);
    assert_eq!(
        found(&r, "main.go"),
        [
            (
                4,
                "store/s.go".to_owned(),
                vec!["Client".to_owned(), "Close".to_owned(), "Open".to_owned()],
                false
            ),
            (5, "api/a.go".to_owned(), vec!["Serve".to_owned()], false),
        ]
    );
}

#[test]
fn a_major_version_suffix_is_not_the_local_name() {
    let r = repo(&[
        ("go.mod", "module example.com/kit/v2\n"),
        ("log/l.go", "package log\n"),
        (
            "main.go",
            "package main\nimport \"example.com/kit/v2/log\"\nimport \"example.com/kit/v2\"\nvar _ = log.New\n",
        ),
        ("kit.go", "package kit\n"),
    ]);
    assert_eq!(
        found(&r, "main.go"),
        [
            (2, "log/l.go".to_owned(), vec!["New".to_owned()], false),
            (3, "kit.go".to_owned(), vec![], false),
        ]
    );
    let versioned = repo(&[
        ("go.mod", "module example.com/kit/v3\n"),
        ("kit.go", "package kit\n"),
        (
            "main.go",
            "package main\nimport \"example.com/kit/v3\"\nvar _ = kit.New\nvar _ = v3.Nope\n",
        ),
    ]);
    assert_eq!(
        found(&versioned, "main.go"),
        [(2, "kit.go".to_owned(), vec!["New".to_owned()], false)]
    );
}

#[test]
fn a_dot_import_uses_the_whole_package_and_a_blank_import_nothing() {
    let r = repo(&[
        MOD,
        ("a/a.go", "package a\n"),
        ("b/b.go", "package b\n"),
        (
            "main.go",
            "package main\nimport (\n\t. \"example.com/shop/a\"\n\t_ \"example.com/shop/b\"\n)\nvar _ = b.X\n",
        ),
    ]);
    assert_eq!(
        found(&r, "main.go"),
        [
            (3, "a/a.go".to_owned(), vec!["*".to_owned()], false),
            (4, "b/b.go".to_owned(), vec![], false),
        ]
    );
}

#[test]
fn imports_in_a_test_file_are_test_only_and_the_file_is_a_test_file() {
    let r = repo(&[
        MOD,
        ("store/s.go", "package store\n"),
        (
            "store/s_test.go",
            "package store\nimport (\n\t\"testing\"\n\t\"example.com/shop/store\"\n)\n",
        ),
        ("store/tests.go", "package store\nimport \"testing\"\n"),
    ]);
    assert!(r.imports("store/s_test.go").test_file);
    assert_eq!(
        packages(&r, "store/s_test.go"),
        [(3, "testing".to_owned(), "stdlib", true)]
    );
    assert_eq!(
        found(&r, "store/s_test.go"),
        [
            (4, "store/s.go".to_owned(), vec![], true),
            (4, "store/tests.go".to_owned(), vec![], true)
        ]
    );
    assert!(!r.imports("store/tests.go").test_file);
    assert_eq!(
        packages(&r, "store/tests.go"),
        [(2, "testing".to_owned(), "stdlib", false)]
    );
}

#[test]
fn a_file_the_grammar_cannot_read_is_reported_as_unparsed() {
    let r = repo(&[MOD, ("bad.go", "package bad\nimport \"fmt\"\nfunc ( {{{\n")]);
    let imports = r.imports("bad.go");
    assert_eq!(
        imports
            .skipped
            .iter()
            .map(|s| (s.at.line, s.reason))
            .collect::<Vec<_>>(),
        [(3, SkipReason::Unparsed)]
    );
    assert_eq!(
        packages(&r, "bad.go"),
        [(2, "fmt".to_owned(), "stdlib", false)]
    );
}

#[test]
fn a_go_mod_with_a_byte_order_mark_still_declares_its_module() {
    let r = repo(&[
        ("go.mod", "\u{feff}module example.com/shop\n\ngo 1.22\n"),
        ("store/s.go", "package store\n"),
        (
            "main.go",
            "package main\nimport \"example.com/shop/store\"\n",
        ),
    ]);
    assert_eq!(r.edges("main.go"), [(2, "store/s.go".to_owned())]);
}

#[test]
fn a_go_mod_without_a_module_line_declares_nothing() {
    let r = repo(&[
        ("go.mod", "go 1.22\n"),
        ("store/s.go", "package store\n"),
        (
            "main.go",
            "package main\nimport \"example.com/shop/store\"\n",
        ),
    ]);
    assert_eq!(r.edges("main.go"), []);
    assert_eq!(
        packages(&r, "main.go"),
        [(2, "example.com/shop/store".to_owned(), "third-party", false)]
    );
}
