//! The Go entry of the language table.

use std::path::Path;

use super::statement;
use crate::code::Language;
use crate::reading::syntax::queries;
use crate::reading::syntax::spec::{Grammar, LanguageSpec, Scan, whole_file};

/// The grammar of Go files.
pub static GRAMMAR: Grammar = Grammar {
    name: "go",
    language: || tree_sitter_go::LANGUAGE.into(),
    query: queries::GO,
};

/// How Go files are scanned, located and flagged.
pub static SPEC: LanguageSpec = LanguageSpec {
    language: Language::Go,
    scan,
    anchor: statement::anchor,
    flags: statement::flags,
    loads: None,
    docs: None,
    known_gap: None,
};

fn scan(_source: &str, _file: &Path) -> Scan {
    whole_file(&GRAMMAR)
}
