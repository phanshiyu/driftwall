//! The edge-kind rule matrix of `docs/DESIGN.md`, checked end to end: every arrow, at node and at
//! boundary level and both together, against every set of import kinds, with the verdict
//! computed here from the text of "Test edges", "Type edges", "Boundary edges" and "Edge status".

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use tempfile::TempDir;

use super::*;
use crate::results::{Severity, ViolationKind};

/// An arrow: dotted or not, and which sites it allows: (test, type).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Arrow {
    dotted: bool,
    kind: (bool, bool),
}

impl Arrow {
    const fn test(self) -> bool {
        self.kind.0
    }

    const fn ty(self) -> bool {
        self.kind.1
    }

    fn text(self) -> String {
        let line = if self.dotted { "-.->" } else { "-->" };
        match self.kind {
            (false, false) => line.to_owned(),
            (true, false) => format!("{line}|test|"),
            (false, true) => format!("{line}|type|"),
            (true, true) => format!("{line}|type, test|"),
        }
    }

    const fn restricted(self) -> bool {
        self.test() || self.ty()
    }
}

/// A site: bit 0 production runtime, 1 production type-only, 2 test runtime, 3 test type-only.
const FILES: [(&str, &str); 4] = [
    ("a/p_run.ts", "import { y } from '../b/y';\n"),
    ("a/p_type.ts", "import type { Y } from '../b/y';\n"),
    ("a/t_run.test.ts", "import { y } from '../b/y';\n"),
    ("a/t_type.test.ts", "import type { Y } from '../b/y';\n"),
];

fn site_test(bit: usize) -> bool {
    bit >= 2
}

fn site_type(bit: usize) -> bool {
    bit % 2 == 1
}

fn allows(arrow: Arrow, bit: usize) -> bool {
    !arrow.restricted() || (arrow.test() && site_test(bit)) || (arrow.ty() && site_type(bit))
}

fn wide_enough(cover: Arrow, node: Arrow) -> bool {
    let kind_covers = match cover.kind {
        (false, false) => true,
        (true, true) => node.restricted(),
        kind => node.kind == kind,
    };
    kind_covers && (!cover.dotted || node.dotted)
}

type Finding = (ViolationKind, Severity, bool);

fn bits(mask: u8) -> Vec<usize> {
    (0..4).filter(|b| mask >> b & 1 == 1).collect()
}

/// What the spec says one edge alone reports about the sites in `mask`.
fn edge_finding(arrow: Arrow, mask: u8) -> Option<ViolationKind> {
    let sites = bits(mask);
    let allowed = sites.iter().any(|&b| allows(arrow, b));
    let production = sites.iter().any(|&b| !site_test(b));
    match (arrow.dotted, arrow.restricted()) {
        (false, false) if sites.is_empty() => Some(ViolationKind::StaleEdge),
        (false, false) if !production => Some(ViolationKind::TestOnlyEdge),
        (false, false) => None,
        (false, true) => (!allowed).then_some(ViolationKind::StaleEdge),
        (true, false) if sites.is_empty() => None,
        (true, false) if !production => Some(ViolationKind::TestOnlyEdge),
        (true, false) => Some(ViolationKind::PlannedRealized),
        (true, true) => allowed.then_some(ViolationKind::PlannedRealized),
    }
}

fn expected(node: Option<Arrow>, boundary: Option<Arrow>, mask: u8) -> Vec<Finding> {
    let mut out = Vec::new();
    for bit in bits(mask) {
        if ![node, boundary]
            .into_iter()
            .flatten()
            .any(|e| allows(e, bit))
        {
            out.push((
                ViolationKind::UndeclaredEdge,
                Severity::Error,
                site_test(bit),
            ));
        }
    }
    for arrow in [node, boundary].into_iter().flatten() {
        if let Some(kind) = edge_finding(arrow, mask) {
            out.push((kind, Severity::Warning, false));
        }
    }
    if let (Some(n), Some(b)) = (node, boundary)
        && wide_enough(b, n)
    {
        out.push((ViolationKind::RedundantEdge, Severity::Warning, false));
    }
    out.sort();
    out
}

fn arrows() -> Vec<Arrow> {
    let mut all = Vec::new();
    for dotted in [false, true] {
        for kind in [(false, false), (true, false), (false, true), (true, true)] {
            all.push(Arrow { dotted, kind });
        }
    }
    all
}

fn actual(dir: &Path, node: Option<Arrow>, boundary: Option<Arrow>, mask: u8) -> Vec<Finding> {
    let mut contract = String::from(
        "flowchart LR\n  subgraph A[\"A\"]\n    a[\"a\"]\n  end\n  subgraph B[\"B\"]\n    b[\"b\"]\n  end\n",
    );
    if let Some(arrow) = node {
        let _ = writeln!(contract, "  a {} b", arrow.text());
    }
    if let Some(arrow) = boundary {
        let _ = writeln!(contract, "  A {} B", arrow.text());
    }
    fs::write(dir.join("architecture.mmd"), contract).unwrap();
    for (bit, (file, source)) in FILES.iter().enumerate() {
        let path = dir.join(file);
        if mask >> bit & 1 == 1 {
            fs::write(path, source).unwrap();
        } else {
            let _ = fs::remove_file(path);
        }
    }
    let mut found: Vec<Finding> = run(dir, &LintOptions::default())
        .unwrap()
        .violations
        .iter()
        .map(|v| (v.kind, v.severity, v.test_only))
        .collect();
    found.sort();
    found
}

#[test]
fn every_arrow_at_node_and_boundary_level_gives_the_verdict_the_design_states() {
    let dir = TempDir::new().unwrap();
    for (path, text) in [
        ("a/.arch", "node: a\n"),
        ("b/.arch", "node: b\n"),
        ("b/y.ts", "export const y = 1;\nexport type Y = number;\n"),
    ] {
        let full = dir.path().join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }
    let mut wrong = Vec::new();
    let mut check = |node: Option<Arrow>, boundary: Option<Arrow>, mask: u8| {
        let want = expected(node, boundary, mask);
        let got = actual(dir.path(), node, boundary, mask);
        if want != got {
            let text = |a: Option<Arrow>| a.map(Arrow::text).unwrap_or_default();
            wrong.push(format!(
                "node `{}` boundary `{}` sites {mask:04b}: want {want:?}, got {got:?}",
                text(node),
                text(boundary)
            ));
        }
    };
    for mask in 0..16u8 {
        check(None, None, mask);
        for arrow in arrows() {
            check(Some(arrow), None, mask);
            check(None, Some(arrow), mask);
        }
    }
    for node in arrows() {
        for boundary in arrows() {
            for mask in [0b0001, 0b0010, 0b0100, 0b1000, 0b1111, 0b1100, 0] {
                check(Some(node), Some(boundary), mask);
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} cells differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
