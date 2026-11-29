//! Where the statement around a Go import path starts, and what kind it is.

use std::path::Path;

use tree_sitter::Node;

use crate::reading::syntax::statement::{Flags, enclosing};

/// The suffix of the file name of a Go test file.
const TEST_SUFFIX: &str = "_test.go";

/// The import spec around a path: in a grouped import it is the line of the spec, not of `import`.
pub fn anchor(specifier: Node<'_>) -> Node<'_> {
    enclosing(specifier, &["import_spec"])
}

/// The flags of the Go import written in `file`: always runtime. Test code: a `*_test.go` file.
pub fn flags(_anchor: Node<'_>, _source: &str, file: &Path) -> Flags {
    Flags::new(false, test_file(file))
}

/// Whether `file` is a Go test file, a name that ends in `_test.go`.
pub fn test_file(file: &Path) -> bool {
    file.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(TEST_SUFFIX))
}
