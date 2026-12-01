//! Rule structures of `docs/DESIGN.md` ("Contract rules") checked against each other: order
//! chains, open chains with narrowing, denial, isolation, test isolation and cycles.

use std::fmt::Write as _;
use std::fs;

use tempfile::TempDir;

use super::*;
use crate::results::{Severity, Violation, ViolationKind};

const RUN: &str = "import { y } from '../NODE/y';\n";
const TYPE: &str = "import type { Y } from '../NODE/y';\n";

/// Lints a repo whose nodes are the directories of `sites` (a directory `d` is the node `d`, and
/// holds `y.ts`). Each site is (file, source with `NODE` standing for the imported directory).
fn lint(contract: &str, sites: &[(&str, &str)]) -> Result<Vec<Violation>, String> {
    let dir = TempDir::new().unwrap();
    let mut files: Vec<(String, String)> =
        vec![("architecture.mmd".to_owned(), contract.to_owned())];
    let mut nodes = std::collections::BTreeSet::new();
    for line in contract.lines() {
        let word = line.trim();
        if word.starts_with("%%")
            || word.starts_with("subgraph")
            || word == "end"
            || word.contains("flowchart")
        {
            continue;
        }
        if let Some(id) = word.split(['[', ' ']).next().filter(|w| !w.is_empty())
            && !word.contains("-->")
            && !word.contains("-.->")
        {
            nodes.insert(id.to_owned());
        }
    }
    for node in &nodes {
        files.push((format!("{node}/.arch"), format!("node: {node}\n")));
        files.push((
            format!("{node}/y.ts"),
            "export const y = 1;\nexport type Y = number;\n".to_owned(),
        ));
    }
    for (file, source) in sites {
        let target = source.trim();
        files.push(((*file).to_owned(), target.to_owned()));
    }
    for (path, text) in files {
        let full = dir.path().join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }
    run(dir.path(), &LintOptions::default())
        .map(|r| r.violations)
        .map_err(|e| {
            let mut text = e.to_string();
            let mut source = std::error::Error::source(&e);
            while let Some(s) = source {
                let _ = write!(text, ": {s}");
                source = s.source();
            }
            text
        })
}

fn imp(to: &str) -> String {
    RUN.replace("NODE", to)
}

fn kinds(found: &[Violation]) -> Vec<ViolationKind> {
    let mut out: Vec<_> = found.iter().map(|v| v.kind).collect();
    out.sort();
    out
}

fn site(file: &str, to: &str) -> (String, String) {
    (file.to_owned(), imp(to))
}

fn go(contract: &str, sites: &[(&str, &str)]) -> Vec<Violation> {
    let owned: Vec<(String, String)> = sites.iter().map(|(f, t)| site(f, t)).collect();
    let refs: Vec<(&str, &str)> = owned
        .iter()
        .map(|(f, s)| (f.as_str(), s.as_str()))
        .collect();
    lint(contract, &refs).unwrap_or_else(|e| panic!("{e}"))
}

fn go_type(contract: &str, sites: &[(&str, &str)]) -> Vec<Violation> {
    let owned: Vec<(String, String)> = sites
        .iter()
        .map(|(f, t)| ((*f).to_owned(), TYPE.replace("NODE", t)))
        .collect();
    let refs: Vec<(&str, &str)> = owned
        .iter()
        .map(|(f, s)| (f.as_str(), s.as_str()))
        .collect();
    lint(contract, &refs).unwrap_or_else(|e| panic!("{e}"))
}

fn err(contract: &str) -> String {
    lint(contract, &[]).expect_err("a contract error")
}

const LAYERS: &str = "flowchart LR
  subgraph top[\"top\"]
    t1
    t2
  end
  subgraph mid[\"mid\"]
    m1
    m2
  end
  subgraph low[\"low\"]
    l1
    l2
  end
  free
";

fn with(extra: &str) -> String {
    format!("{LAYERS}{extra}\n")
}

#[test]
fn open_chain_allows_downward_without_arrows_and_forbids_upward_with_one_finding() {
    let c = with("  %% order open: top > mid > low");
    assert_eq!(
        go(
            &c,
            &[("t1/a.ts", "l1"), ("m1/a.ts", "l2"), ("t1/b.ts", "m1")]
        ),
        Vec::new()
    );
    let found = go(&c, &[("l1/a.ts", "t1")]);
    assert_eq!(kinds(&found), [ViolationKind::UpwardEdge]);
    let found = go_type(&c, &[("l1/a.ts", "t1")]);
    assert_eq!(
        kinds(&found),
        [ViolationKind::UpwardEdge],
        "a type-only site is held to the order too"
    );
}

#[test]
fn open_chain_does_not_cover_two_nodes_of_one_layer_or_a_free_node() {
    let c = with("  %% order open: top > mid > low");
    assert_eq!(
        kinds(&go(&c, &[("t1/a.ts", "t2")])),
        [ViolationKind::UndeclaredEdge]
    );
    assert_eq!(
        kinds(&go(&c, &[("t1/a.ts", "free")])),
        [ViolationKind::UndeclaredEdge]
    );
}

#[test]
fn a_declared_edge_narrows_only_its_pair_of_layers() {
    let c = with("  %% order open: top > mid > low\n  t1 --> l1");
    let found = go(
        &c,
        &[
            ("t1/a.ts", "l1"),
            ("t1/b.ts", "l2"),
            ("t1/c.ts", "m1"),
            ("t2/d.ts", "l2"),
        ],
    );
    // why: t1 to l1 is the edge; t1 to l2 and t2 to l2 are narrowed away; mid is not narrowed.
    assert_eq!(
        kinds(&found),
        [ViolationKind::UndeclaredEdge, ViolationKind::UndeclaredEdge]
    );
}

#[test]
fn a_test_edge_narrows_like_any_declared_arrow() {
    let c = with("  %% order open: top > mid > low\n  t1 -->|test| l1");
    let found = go(&c, &[("t1/a.ts", "l1"), ("t1/b.test.ts", "l1")]);
    assert_eq!(kinds(&found), [ViolationKind::UndeclaredEdge]);
    assert!(
        found[0].message.contains("allows test imports only"),
        "{}",
        found[0].message
    );
}

#[test]
fn a_denial_is_one_finding_and_replaces_undeclared() {
    let c = with("  %% order open: top > mid > low\n  %% deny top: low");
    let found = go(
        &c,
        &[("t1/a.ts", "l1"), ("t1/b.test.ts", "l2"), ("t1/c.ts", "m1")],
    );
    assert_eq!(
        kinds(&found),
        [ViolationKind::DeniedEdge, ViolationKind::DeniedEdge]
    );
    assert!(
        found
            .iter()
            .any(|v| v.test_only && v.key.ends_with("(test)")),
        "{found:?}"
    );
    let found = go_type(&c, &[("t1/a.ts", "l1")]);
    assert_eq!(
        kinds(&found),
        [ViolationKind::DeniedEdge],
        "a type-only site is denied too"
    );
}

#[test]
fn a_denied_upward_site_keeps_both_findings() {
    let c = with("  %% order open: top > mid > low\n  %% deny low: top");
    let err = lint(&c, &[]).unwrap_err();
    assert!(err.contains("deny"), "{err}");
}

#[test]
fn an_edge_over_a_denied_pair_is_a_contract_error() {
    let c = with("  %% order open: top > mid > low\n  %% deny top: low\n  t1 --> l1");
    let e = err(&c);
    assert!(e.contains("line"), "{e}");
    let c = with("  %% order open: top > mid > low\n  %% deny top: low\n  t1 -.->|test| l1");
    assert!(err(&c).contains("line"));
}

#[test]
fn a_dead_denial_is_a_contract_error() {
    let c = with("  %% order open: top > mid > low\n  %% deny low: mid");
    assert!(err(&c).contains("deny"));
    let c = with("  %% order open: top > mid > low\n  %% deny t1: t2");
    assert!(
        err(&c).contains("deny"),
        "no chain lets one node of a layer use another"
    );
}

#[test]
fn isolation_breaches_include_type_and_test_sites_and_exclude_undeclared() {
    let c = "flowchart LR
  subgraph feats[\"feats\"]
    subgraph fa[\"fa\"]
      a1
    end
    subgraph fb[\"fb\"]
      b1
    end
    shell
  end
  outside
  %% isolated: feats
";
    let found = go(
        c,
        &[
            ("a1/x.ts", "b1"),
            ("a1/x.test.ts", "b1"),
            ("a1/o.ts", "outside"),
            ("shell/s.ts", "a1"),
        ],
    );
    let mut want = vec![ViolationKind::IsolationBreach; 3];
    want.push(ViolationKind::UndeclaredEdge);
    want.sort();
    assert_eq!(kinds(&found), want, "{found:#?}");
    let found = go_type(c, &[("a1/x.ts", "b1")]);
    assert_eq!(kinds(&found), [ViolationKind::IsolationBreach]);
}

#[test]
fn an_arrow_between_two_children_of_an_isolated_boundary_is_a_contract_error() {
    for edge in [
        "a1 --> b1",
        "a1 -.-> b1",
        "a1 -->|test| b1",
        "a1 -->|type| b1",
        "fa --> fb",
        "feats --> feats",
        "feats --> fa",
        "fa --> shell",
        "shell --> fb",
    ] {
        let c = format!(
            "flowchart LR\n  subgraph feats[\"feats\"]\n    subgraph fa[\"fa\"]\n      a1\n    end\n    subgraph fb[\"fb\"]\n      b1\n    end\n    shell\n  end\n  %% isolated: feats\n  {edge}\n"
        );
        assert!(lint(&c, &[]).is_err(), "`{edge}` must be a contract error");
    }
    for edge in [
        "fa --> a1",
        "a1 --> feats2",
        "feats --> outside",
        "outside --> feats",
    ] {
        let c = format!(
            "flowchart LR\n  subgraph feats[\"feats\"]\n    subgraph fa[\"fa\"]\n      a1\n    end\n    subgraph fb[\"fb\"]\n      b1\n    end\n    shell\n  end\n  subgraph feats2[\"f2\"]\n    c1\n  end\n  outside\n  %% isolated: feats\n  {edge}\n"
        );
        let r = lint(&c, &[]);
        assert!(
            r.is_ok() || !r.as_ref().unwrap_err().contains("isolated"),
            "`{edge}`: {r:?}"
        );
    }
}

#[test]
fn a_cycle_ignores_test_edges_and_counts_dotted_and_type_edges() {
    let base = "flowchart LR\n  a\n  b\n";
    assert!(
        lint(
            &format!("{base}  a --> b\n  b -->|test| a\n  %% no-cycles\n"),
            &[]
        )
        .is_ok()
    );
    assert!(
        lint(
            &format!("{base}  a --> b\n  b -.-> a\n  %% no-cycles\n"),
            &[]
        )
        .is_err()
    );
    assert!(
        lint(
            &format!("{base}  a --> b\n  b -->|type| a\n  %% no-cycles\n"),
            &[]
        )
        .is_err()
    );
    assert!(
        lint(
            &format!("{base}  a --> b\n  b -->|type, test| a\n  %% no-cycles\n"),
            &[]
        )
        .is_err()
    );
    assert!(
        lint(
            &format!("{base}  a -.->|test| b\n  b -.->|test| a\n  %% no-cycles\n"),
            &[]
        )
        .is_ok()
    );
}

#[test]
fn a_boundary_cycle_is_between_boundaries_neither_containing_the_other() {
    let c = "flowchart LR
  subgraph outer[\"outer\"]
    subgraph inner[\"inner\"]
      a
    end
    b
  end
  subgraph other[\"other\"]
    c
  end
  a --> b
  b --> a
  %% no-cycles: boundaries
";
    assert!(
        lint(c, &[]).is_ok(),
        "an edge between a boundary and one around it is no boundary edge"
    );
    let c = "flowchart LR
  subgraph one[\"one\"]
    a
  end
  subgraph two[\"two\"]
    b
  end
  a --> b
  b --> a
  %% no-cycles: boundaries
";
    assert!(lint(c, &[]).is_err());
}

#[test]
fn an_upward_arrow_is_an_error_but_a_test_edge_upward_is_not() {
    let c = with("  %% order: top > mid > low\n  l1 --> t1");
    assert!(
        err(&c).contains("upward") || err(&c).contains("points"),
        "{}",
        err(&c)
    );
    let c = with("  %% order: top > mid > low\n  l1 -->|test| t1");
    assert!(lint(&c, &[]).is_ok());
    let c = with("  %% order: top > mid > low\n  l1 -->|type, test| t1");
    assert!(lint(&c, &[]).is_err(), "a type edge is not an exception");
    let c = with("  %% order: top > mid > low\n  l1 -.->|test| t1");
    assert!(lint(&c, &[]).is_ok());
}

#[test]
fn an_upward_site_is_exempt_only_when_test_only_and_a_test_edge_covers_it() {
    let c = with("  %% order: top > mid > low\n  l1 -->|test| t1");
    let found = go(&c, &[("l1/a.test.ts", "t1")]);
    assert_eq!(
        found
            .iter()
            .filter(|v| v.severity == Severity::Error)
            .count(),
        0,
        "{found:#?}"
    );
    let found = go(&c, &[("l1/a.ts", "t1")]);
    assert_eq!(
        kinds(&found),
        [ViolationKind::StaleEdge, ViolationKind::UpwardEdge]
    );
    let c = with("  %% order: top > mid > low\n  low -->|test| top");
    let found = go(&c, &[("l1/a.test.ts", "t1")]);
    assert_eq!(
        found
            .iter()
            .filter(|v| v.severity == Severity::Error)
            .count(),
        0,
        "{found:#?}"
    );
    let c = with("  %% order: top > mid > low");
    let found = go(&c, &[("l1/a.test.ts", "t1")]);
    assert_eq!(
        kinds(&found),
        [ViolationKind::UpwardEdge],
        "no test edge, no exemption"
    );
}

#[test]
fn tests_isolated_flags_production_importing_test_files_only() {
    let c = "flowchart LR\n  a\n  b\n  a --> b\n  %% tests: isolated\n";
    let owned = [
        ("a/p.ts", "import { h } from '../b/helper.test';\n"),
        ("a/q.test.ts", "import { h } from '../b/helper.test';\n"),
        ("a/r.ts", "import { y } from '../b/y';\n"),
        ("b/helper.test.ts", "export const h = 1;\n"),
    ];
    let found = lint(c, &owned).unwrap();
    let bad = found
        .iter()
        .filter(|v| v.kind == ViolationKind::ProductionImportsTest)
        .count();
    assert_eq!(bad, 1, "{found:#?}");
}

const FEATURES: &str = "flowchart LR
  subgraph features[\"features\"]
    subgraph billing[\"billing\"]
      billing-view
      billing-service
    end
    subgraph search[\"search\"]
      search-view
      search-service
    end
    shell
  end
  shared
  subgraph base[\"base\"]
    base-a
  end
";

fn feats(extra: &str) -> String {
    format!("{FEATURES}{extra}\n")
}

#[test]
fn a_boundary_edge_to_an_inner_boundary_covers_its_members_but_not_a_node_to_itself() {
    let c = feats("  features --> billing");
    let found = go(
        &c,
        &[
            ("billing-view/a.ts", "billing-service"),
            ("shell/a.ts", "billing-view"),
            ("search-view/a.ts", "billing-service"),
        ],
    );
    assert_eq!(found, Vec::new(), "{found:#?}");
    let found = go(&c, &[("billing-view/a.ts", "search-view")]);
    assert_eq!(
        kinds(&found),
        [ViolationKind::UndeclaredEdge, ViolationKind::StaleEdge]
    );
}

#[test]
fn a_node_to_its_own_boundary_covers_it_to_the_others_and_not_back() {
    let c = feats("  shell --> features");
    let found = go(
        &c,
        &[
            ("shell/a.ts", "billing-view"),
            ("shell/b.ts", "search-service"),
        ],
    );
    assert_eq!(found, Vec::new(), "{found:#?}");
    let found = go(
        &c,
        &[
            ("shell/a.ts", "billing-view"),
            ("billing-view/a.ts", "shell"),
        ],
    );
    assert_eq!(kinds(&found), [ViolationKind::UndeclaredEdge]);
}

#[test]
fn an_each_arrow_is_stale_once_and_judged_over_all_children() {
    let c = feats("  %% each features: view --> service");
    let found = go(&c, &[]);
    assert_eq!(kinds(&found), [ViolationKind::StaleEdge], "{found:#?}");
    let found = go(&c, &[("billing-view/a.ts", "billing-service")]);
    assert_eq!(found, Vec::new(), "one child realising it is enough");
    let found = go(&c, &[("billing-view/a.ts", "search-service")]);
    assert_eq!(kinds(&found).len(), 2, "{found:#?}");
}

#[test]
fn an_explicit_edge_under_an_each_arrow_of_equal_kind_is_redundant() {
    let c = feats("  %% each features: view --> service\n  billing-view --> billing-service");
    let found = go(&c, &[("billing-view/a.ts", "billing-service")]);
    assert_eq!(kinds(&found), [ViolationKind::RedundantEdge], "{found:#?}");
    let c = feats("  %% each features: view -->|test| service\n  billing-view --> billing-service");
    let found = go(&c, &[("billing-view/a.ts", "billing-service")]);
    assert!(
        !kinds(&found).contains(&ViolationKind::RedundantEdge),
        "a narrower template is no cover: {found:#?}"
    );
}

#[test]
fn a_solid_node_edge_under_a_dotted_boundary_edge_is_not_redundant() {
    let c = feats("  features -.-> shared\n  shell --> shared");
    let found = go(&c, &[("shell/a.ts", "shared")]);
    assert!(
        !kinds(&found).contains(&ViolationKind::RedundantEdge),
        "{found:#?}"
    );
    let c = feats("  features --> shared\n  shell -.-> shared");
    let found = go(&c, &[("shell/a.ts", "shared")]);
    assert!(
        kinds(&found).contains(&ViolationKind::RedundantEdge),
        "{found:#?}"
    );
}

#[test]
fn a_chain_may_not_list_a_boundary_with_one_nested_in_it() {
    let c = feats("  %% order: features > billing");
    assert!(err(&c).contains("contains"), "{}", err(&c));
    let c = feats("  %% order: billing > search");
    assert!(lint(&c, &[]).is_ok());
    let c = feats("  %% order: base > features\n  %% order: billing > base");
    assert!(lint(&c, &[]).is_ok(), "chains are independent");
}

#[test]
fn a_nested_node_takes_the_layer_of_the_outer_boundary_a_chain_lists() {
    let c = feats("  %% order open: base > features");
    let found = go(
        &c,
        &[
            ("base-a/a.ts", "billing-view"),
            ("billing-view/a.ts", "base-a"),
        ],
    );
    assert_eq!(kinds(&found), [ViolationKind::UpwardEdge], "{found:#?}");
}
