//! Helpers shared by all three renderers, so they agree on spelling and counting.

use std::path::Path;

use crate::code::{Location, SkipReason};
use crate::contract::EdgeKind;
use crate::results::{LintReport, Severity, ViolationKind};

/// The kebab-case name of a kind, as `results` spells it.
pub(super) const fn kind_str(kind: ViolationKind) -> &'static str {
    kind.name()
}

/// The kebab-case name of a severity. Also the SARIF `level`, which uses the same words.
pub(super) const fn severity_str(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    }
}

/// The kebab-case name of a skip reason, as `results` serialises it. Exhaustive like [`kind_str`].
pub(super) const fn skip_reason_str(reason: SkipReason) -> &'static str {
    match reason {
        SkipReason::UndeclaredPackage => "undeclared-package",
        SkipReason::DynamicSpecifier => "dynamic-specifier",
        SkipReason::EmbedNonSource => "embed-non-source",
        SkipReason::UnreachableModule => "unreachable-module",
        SkipReason::UnresolvedRootPath => "unresolved-root-path",
        SkipReason::UndeclaredOwner => "undeclared-owner",
        SkipReason::AliasTargetMissing => "alias-target-missing",
        SkipReason::FileReferenceMissing => "file-reference-missing",
        SkipReason::Unparsed => "unparsed",
        SkipReason::WorkspaceEntryMissing => "workspace-entry-missing",
        SkipReason::IgnoredTarget => "ignored-target",
    }
}

/// The kebab-case name of an edge kind, as `results` serialises it.
pub(super) const fn edge_kind_str(kind: EdgeKind) -> &'static str {
    match kind {
        EdgeKind::Implemented => "implemented",
        EdgeKind::Planned => "planned",
        EdgeKind::Test => "test",
        EdgeKind::PlannedTest => "planned-test",
        EdgeKind::Type => "type",
        EdgeKind::PlannedType => "planned-type",
        EdgeKind::TypeTest => "type-test",
        EdgeKind::PlannedTypeTest => "planned-type-test",
    }
}

/// The contract arrow of an edge kind. An edge the contract does not declare (`None`) is drawn
/// solid, because code does use it.
pub(super) const fn arrow(kind: Option<EdgeKind>) -> &'static str {
    match kind {
        Some(kind) => kind.arrow(),
        None => "-->",
    }
}

/// `1 import`, `2 imports`: `noun` with an `s` unless `n` is one.
pub(super) fn plural(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("{n} {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

/// How many names a one-line list shows before it says `+N more`.
pub(super) const MAX_LISTED: usize = 6;

/// `a, b, c`, or the first [`MAX_LISTED`] names followed by ` +N more` when there are more.
pub(super) fn capped<'a>(names: impl ExactSizeIterator<Item = &'a str>) -> String {
    let total = names.len();
    let shown: Vec<&str> = names.take(MAX_LISTED).collect();
    let listed = shown.join(", ");
    if total > MAX_LISTED {
        format!("{listed} +{} more", total - MAX_LISTED)
    } else {
        listed
    }
}

/// `file:line` with `/` separators.
pub(super) fn site_str(at: &Location) -> String {
    format!("{}:{}", slash_path(&at.file), at.line)
}

/// Counts of error and warning findings, in that order.
pub(super) fn counts(report: &LintReport) -> (usize, usize) {
    report.counts()
}

/// A path with `/` separators regardless of platform.
pub(super) fn slash_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if std::path::MAIN_SEPARATOR == '/' {
        raw.into_owned()
    } else {
        raw.replace(std::path::MAIN_SEPARATOR, "/")
    }
}

/// `text` for one line of text output: a backslash, a line break and a tab are written as `\\`,
/// `\n`, `\r` and `\t`, as baseline keys are, so a file name cannot split a line.
pub(super) fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

/// A path as text output prints it: `/` separators, and [`one_line`] escapes.
pub(super) fn text_path(path: &Path) -> String {
    one_line(&slash_path(path))
}

/// `message` for text output: line breaks escaped, so a file name inside it cannot split a line.
pub(super) fn one_line_message(message: &str) -> String {
    message.replace('\n', "\\n").replace('\r', "\\r")
}

#[cfg(test)]
mod tests {
    use super::{
        arrow, capped, edge_kind_str, kind_str, plural, severity_str, site_str, skip_reason_str,
    };
    use crate::code::{Location, SkipReason};
    use crate::contract::EdgeKind;
    use crate::results::Severity;

    #[test]
    fn edge_kind_names_match_the_models_serde_names() {
        for kind in [
            EdgeKind::Implemented,
            EdgeKind::Planned,
            EdgeKind::Test,
            EdgeKind::PlannedTest,
        ] {
            let serde_name = serde_json::to_string(&kind).unwrap();
            assert_eq!(serde_name, format!("\"{}\"", edge_kind_str(kind)));
        }
    }

    #[test]
    fn skip_reason_names_match_the_models_serde_names() {
        for reason in [
            SkipReason::UndeclaredPackage,
            SkipReason::DynamicSpecifier,
            SkipReason::EmbedNonSource,
            SkipReason::UnreachableModule,
            SkipReason::UnresolvedRootPath,
            SkipReason::UndeclaredOwner,
            SkipReason::AliasTargetMissing,
            SkipReason::FileReferenceMissing,
            SkipReason::Unparsed,
            SkipReason::WorkspaceEntryMissing,
            SkipReason::IgnoredTarget,
        ] {
            let serde_name = serde_json::to_string(&reason).unwrap();
            assert_eq!(serde_name, format!("\"{}\"", skip_reason_str(reason)));
        }
    }

    #[test]
    fn arrows_follow_the_contract_syntax() {
        assert_eq!(arrow(Some(EdgeKind::Implemented)), "-->");
        assert_eq!(arrow(Some(EdgeKind::Planned)), "-.->");
        assert_eq!(arrow(Some(EdgeKind::Test)), "-->|test|");
        assert_eq!(arrow(Some(EdgeKind::PlannedTest)), "-.->|test|");
        assert_eq!(arrow(None), "-->");
    }

    #[test]
    fn plural_only_leaves_one_alone() {
        assert_eq!(plural(0, "import"), "0 imports");
        assert_eq!(plural(1, "import"), "1 import");
        assert_eq!(plural(2, "import"), "2 imports");
    }

    #[test]
    fn capped_lists_show_six_names_then_count_the_rest() {
        let list = |n: usize| {
            let names: Vec<String> = (0..n).map(|i| format!("n{i}")).collect();
            capped(names.iter().map(String::as_str))
        };
        assert_eq!(list(0), "");
        assert_eq!(list(1), "n0");
        assert_eq!(list(6), "n0, n1, n2, n3, n4, n5");
        assert_eq!(list(7), "n0, n1, n2, n3, n4, n5 +1 more");
        assert_eq!(list(10), "n0, n1, n2, n3, n4, n5 +4 more");
    }

    #[test]
    fn sites_read_file_colon_line() {
        let at = Location {
            file: "src/a.ts".into(),
            line: 7,
        };
        assert_eq!(site_str(&at), "src/a.ts:7");
    }
    use crate::report::fixtures::ALL_KINDS;

    #[test]
    fn labels_match_the_models_serde_names() {
        for kind in ALL_KINDS {
            let serde_name = serde_json::to_string(&kind).unwrap();
            assert_eq!(serde_name, format!("\"{}\"", kind_str(kind)));
        }
        for severity in [Severity::Error, Severity::Warning] {
            let serde_name = serde_json::to_string(&severity).unwrap();
            assert_eq!(serde_name, format!("\"{}\"", severity_str(severity)));
        }
    }
}
