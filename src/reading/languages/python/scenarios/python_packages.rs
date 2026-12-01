//! Python namespace directories and the package-over-module order, through [`collect`].

use super::fixtures::{pairs, repo};

#[test]
fn a_relative_import_of_a_namespace_directory_is_ignored() {
    let repo = repo(&[
        ("pkg/sub/mod.py", ""),
        ("pkg/main.py", "from . import sub\nfrom .sub import mod\n"),
    ]);
    assert_eq!(repo.unresolved("pkg/main.py"), Vec::new());
    assert_eq!(repo.edges("pkg/main.py"), pairs(&[(2, "pkg/sub/mod.py")]));
}

#[test]
fn a_name_imported_from_a_relative_namespace_directory_is_ignored() {
    let repo = repo(&[
        ("pkg/sub/mod.py", ""),
        (
            "pkg/main.py",
            "from .sub import x\nfrom .nothing import y\n",
        ),
    ]);
    assert_eq!(repo.unresolved("pkg/main.py"), pairs(&[(2, ".nothing")]));
}

#[test]
fn a_relative_import_of_nothing_is_still_unresolved() {
    let repo = repo(&[("pkg/main.py", "from . import sub\n")]);
    assert_eq!(repo.unresolved("pkg/main.py"), pairs(&[(1, ".")]));
}

#[test]
fn a_package_directory_beats_a_module_file_of_the_same_name() {
    let repo = repo(&[
        ("a/b.py", ""),
        ("a/b/__init__.py", ""),
        ("a/__init__.py", ""),
        ("main.py", "import a.b\nfrom a import b\n"),
    ]);
    assert_eq!(
        repo.edges("main.py"),
        pairs(&[(1, "a/b/__init__.py"), (2, "a/b/__init__.py")])
    );
}
