//! The SVG drawing of a dense graph takes time that grows gently with its size.

// why: clippy's allow-*-in-tests covers only cfg(test) code, and these helpers are not #[test] fns.
#[cfg(test)]
mod support {
    use std::collections::BTreeSet;
    use std::fmt::Write as _;

    /// A contract of `nodes` nodes and `edges` distinct edges, picked by a fixed pseudo-random walk.
    pub fn dense(nodes: usize, edges: usize) -> String {
        let mut text = String::from("flowchart LR\n");
        for node in 0..nodes {
            writeln!(text, "  n{node}[\"n{node}\"]").unwrap();
        }
        let mut seen = BTreeSet::new();
        let mut state: u64 = 12345;
        let mut next = |bound: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(state >> 33).unwrap() % bound
        };
        while seen.len() < edges {
            let (from, to) = (next(nodes), next(nodes));
            if from != to {
                seen.insert((from, to));
            }
        }
        for (from, to) in seen {
            writeln!(text, "  n{from} --> n{to}").unwrap();
        }
        text
    }
}

use std::process::Command;
use std::time::{Duration, Instant};

#[test]
fn a_dense_graph_is_drawn_in_bounded_time() {
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("architecture.mmd"),
        support::dense(120, 1000),
    )
    .unwrap();
    let started = Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_driftwall"))
        .args(["render", "--format", "svg"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.starts_with(b"<svg"));
    // why: the exact router took minutes on this graph; the bound is generous for a debug build.
    assert!(
        started.elapsed() < Duration::from_secs(40),
        "{:?}",
        started.elapsed()
    );
}
