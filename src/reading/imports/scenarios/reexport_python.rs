//! Python `__all__` additions and names re-exported twice.

use super::reexport::{site, sites};

#[test]
fn all_additions_with_literals_extend_what_a_star_exports() {
    for addition in [
        "__all__ += ['two']",
        "__all__ += ('two',)",
        "__all__.extend(['two'])",
        "__all__.append('two')",
    ] {
        let module = format!(
            "__all__ = ['one']\n{addition}\ndef one(): pass\ndef two(): pass\ndef three(): pass\n"
        );
        let files = [
            ("pkg/__init__.py", "from .a import *\n"),
            ("pkg/a.py", module.as_str()),
            ("main.py", "from pkg import two, three\n"),
        ];
        assert_eq!(
            sites(&files, "main.py"),
            [
                site(1, "pkg/__init__.py", "three"),
                site(1, "pkg/a.py", "two")
            ],
            "{addition}"
        );
    }
}

#[test]
fn a_name_reexported_from_two_files_is_ambiguous() {
    let files = [
        (
            "pkg/__init__.py",
            "try:\n    from .fast import f\nexcept ImportError:\n    from .slow import f\n",
        ),
        ("pkg/fast.py", "def f(): pass\n"),
        ("pkg/slow.py", "def f(): pass\n"),
        ("main.py", "from pkg import f\n"),
    ];
    assert_eq!(sites(&files, "main.py"), [site(1, "pkg/__init__.py", "f")]);
}

#[test]
fn a_name_reexported_twice_from_one_file_is_followed() {
    let files = [
        (
            "pkg/__init__.py",
            "from .fast import f\nfrom .fast import f as f\n",
        ),
        ("pkg/fast.py", "def f(): pass\n"),
        ("main.py", "from pkg import f\n"),
    ];
    assert_eq!(sites(&files, "main.py"), [site(1, "pkg/fast.py", "f")]);
}

#[test]
fn a_non_literal_all_addition_makes_the_names_of_a_star_source_unknown() {
    for addition in [
        "__all__ += other",
        "__all__.extend(other)",
        "__all__.append(other)",
    ] {
        let module = format!("__all__ = [\"one\"]\n{addition}\ndef one(): pass\ndef two(): pass\n");
        let files = [
            ("pkg/__init__.py", "from .a import *\n"),
            ("pkg/a.py", module.as_str()),
            ("main.py", "from pkg import one, two\n"),
        ];
        assert_eq!(
            sites(&files, "main.py"),
            [site(1, "pkg/__init__.py", "one,two")],
            "{addition}"
        );
    }
}
