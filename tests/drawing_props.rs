//! Properties of the drawing over many generated contracts (see "Drawing" in `docs/DESIGN.md`).

// why: clippy's allow-*-in-tests covers only cfg(test) code, and these helpers are not #[test] fns.
#[cfg(test)]
mod support {
    use std::fmt::Write as _;

    use driftwall::contract::Contract;
    use driftwall::diagram;
    pub use driftwall::drawing::{DrawOptions, layout};

    /// A small deterministic generator (xorshift).
    pub struct Rng(pub u64);

    impl Rng {
        pub fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        pub fn below(&mut self, n: u64) -> u64 {
            self.next() % n.max(1)
        }
    }

    fn emit(
        rng: &mut Rng,
        out: &mut String,
        boundaries: &mut Vec<String>,
        nodes: &mut Vec<String>,
        depth: usize,
        max_depth: usize,
    ) {
        let kids = 1 + rng.below(5);
        for _ in 0..kids {
            if depth < max_depth && rng.below(3) == 0 {
                let id = format!("b{}", boundaries.len());
                boundaries.push(id.clone());
                let _ = writeln!(out, "{}subgraph {id}[\"B {id}\"]", "  ".repeat(depth + 1));
                emit(rng, out, boundaries, nodes, depth + 1, max_depth);
                let _ = writeln!(out, "{}end", "  ".repeat(depth + 1));
            } else {
                let id = format!("n{}", nodes.len());
                nodes.push(id.clone());
                let _ = writeln!(out, "{}{id}[\"{id} label\"]", "  ".repeat(depth + 1));
            }
        }
    }

    pub fn generate(seed: u64, max_depth: usize, edges: u64) -> String {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut out = String::from("flowchart LR\n");
        let (mut boundaries, mut nodes) = (Vec::new(), Vec::new());
        emit(
            &mut rng,
            &mut out,
            &mut boundaries,
            &mut nodes,
            0,
            max_depth,
        );
        let all: Vec<String> = nodes.iter().chain(boundaries.iter()).cloned().collect();
        for _ in 0..rng.below(edges + 1) {
            let a = &all
                [usize::try_from(rng.below(u64::try_from(all.len()).unwrap_or(1))).unwrap_or(0)];
            let b = &all
                [usize::try_from(rng.below(u64::try_from(all.len()).unwrap_or(1))).unwrap_or(0)];
            let arrow = ["-->", "-.->", "-->|test|", "-->|type|"]
                [usize::try_from(rng.below(4)).unwrap_or(0)];
            if a != b {
                let _ = writeln!(out, "  {a} {arrow} {b}");
            }
        }
        out
    }

    pub fn parse(text: &str) -> Option<Contract> {
        diagram::parse(text).ok()
    }

    pub fn segments(edge: &driftwall::drawing::DrawnEdge) -> Vec<((f64, f64), (f64, f64))> {
        edge.points
            .windows(2)
            .map(|w| ((w[0].x, w[0].y), (w[1].x, w[1].y)))
            .collect()
    }

    pub fn check(text: &str, opts: &DrawOptions, tag: &str) {
        let Some(contract) = parse(text) else { return };
        let d = layout(&contract, opts);
        let again = layout(&contract, opts);
        assert_eq!(d, again, "{tag}: not deterministic\n{text}");
        let finite = |v: f64| v.is_finite();
        for c in &d.containers {
            assert!(
                [c.x, c.y, c.w, c.h].iter().all(|v| finite(*v)),
                "{tag}: {} not finite",
                c.id
            );
            assert!(
                c.x >= -0.01
                    && c.y >= -0.01
                    && c.x + c.w <= d.width + 0.01
                    && c.y + c.h <= d.height + 0.01,
                "{tag}: container {} outside the page\n{text}",
                c.id
            );
        }
        for n in &d.nodes {
            assert!(
                n.x >= -0.01
                    && n.y >= -0.01
                    && n.x + n.w <= d.width + 0.01
                    && n.y + n.h <= d.height + 0.01,
                "{tag}: node {} outside the page\n{text}",
                n.id
            );
        }
        // every node inside the open containers around it: its container is the smallest holding it
        for i in 0..d.nodes.len() {
            for j in (i + 1)..d.nodes.len() {
                let (a, b) = (&d.nodes[i], &d.nodes[j]);
                let overlap = a.x < b.x + b.w - 0.01
                    && b.x < a.x + a.w - 0.01
                    && a.y < b.y + b.h - 0.01
                    && b.y < a.y + a.h - 0.01;
                assert!(
                    !overlap,
                    "{tag}: nodes {} and {} overlap\n{text}",
                    a.id, b.id
                );
            }
        }
        for n in &d.nodes {
            let Some(info) = contract
                .nodes
                .iter()
                .find(|(k, _)| k.as_str() == n.id)
                .map(|(_, v)| v)
            else {
                continue;
            };
            for b in info.boundaries() {
                if let Some(c) = d.containers.iter().find(|c| c.id == b) {
                    assert!(
                        n.x >= c.x - 0.01
                            && n.y >= c.y - 0.01
                            && n.x + n.w <= c.x + c.w + 0.01
                            && n.y + n.h <= c.y + c.h + 0.01,
                        "{tag}: node {} outside container {b}\n{text}",
                        n.id
                    );
                }
            }
        }
        for i in 0..d.containers.len() {
            for j in (i + 1)..d.containers.len() {
                let (a, b) = (&d.containers[i], &d.containers[j]);
                let overlap = a.x < b.x + b.w - 0.01
                    && b.x < a.x + a.w - 0.01
                    && a.y < b.y + b.h - 0.01
                    && b.y < a.y + a.h - 0.01;
                let nested = (a.x <= b.x + 0.01
                    && a.y <= b.y + 0.01
                    && a.x + a.w >= b.x + b.w - 0.01
                    && a.y + a.h >= b.y + b.h - 0.01)
                    || (b.x <= a.x + 0.01
                        && b.y <= a.y + 0.01
                        && b.x + b.w >= a.x + a.w - 0.01
                        && b.y + b.h >= a.y + a.h - 0.01);
                assert!(
                    !overlap || nested,
                    "{tag}: containers {} and {} partly overlap\n{text}",
                    a.id,
                    b.id
                );
            }
        }
        check_edges(&d, text, tag);
        let svg = driftwall::drawing::svg(&d);
        assert!(
            !svg.contains("NaN") && !svg.contains("inf"),
            "{tag}: bad number in svg"
        );
    }

    fn check_edges(d: &driftwall::drawing::Drawing, text: &str, tag: &str) {
        let finite = |v: f64| v.is_finite();
        for e in &d.edges {
            assert!(
                e.points.iter().all(|p| finite(p.x) && finite(p.y)),
                "{tag}: edge not finite"
            );
            assert!(
                e.points.iter().all(|p| p.x >= -1.0
                    && p.y >= -1.0
                    && p.x <= d.width + 1.0
                    && p.y <= d.height + 1.0),
                "{tag}: edge {}->{} leaves the page\n{text}",
                e.from,
                e.to
            );
            assert!(finite(e.label.x) && finite(e.label.y) && finite(e.stroke_width));
            let obstacles = d.nodes.iter().map(|n| (&n.id, n.x, n.y, n.w, n.h)).chain(
                d.containers
                    .iter()
                    .filter(|c| c.collapsed)
                    .map(|c| (&c.id, c.x, c.y, c.w, c.h)),
            );
            for ((x1, y1), (x2, y2)) in segments(e) {
                let (tlx, thx, tly, thy) = (x1.min(x2), x1.max(x2), y1.min(y2), y1.max(y2));
                for c in d.containers.iter().filter(|c| !c.collapsed) {
                    if c.id == e.from || c.id == e.to {
                        continue;
                    }
                    let widest = c
                        .lines
                        .iter()
                        .map(|line| title_width(line))
                        .fold(0.0, f64::max)
                        .ceil();
                    let (left, top) = (c.x + 12.0, c.y + 5.0);
                    let bottom = top + c.lines.iter().map(|_| 15.0).sum::<f64>();
                    let hit = tlx < left + widest - 0.01
                        && thx > left + 0.01
                        && tly < bottom - 0.01
                        && thy > top + 0.01;
                    assert!(
                        !hit,
                        "{tag}: {}->{} crosses the title of {}\n{text}",
                        e.from, e.to, c.id
                    );
                }
                assert!(
                    (x1 - x2).abs() < 0.06 || (y1 - y2).abs() < 0.06,
                    "{tag}: {}->{} has a slanted segment ({x1},{y1})-({x2},{y2})\n{text}",
                    e.from,
                    e.to
                );
                let (lx, hx, ly, hy) = (x1.min(x2), x1.max(x2), y1.min(y2), y1.max(y2));
                for (id, nx, ny, nw, nh) in obstacles.clone() {
                    if *id == e.from || *id == e.to {
                        continue;
                    }
                    let inside = lx < nx + nw - 0.01
                        && hx > nx + 0.01
                        && ly < ny + nh - 0.01
                        && hy > ny + 0.01;
                    assert!(!inside, "{tag}: {}->{} crosses {id}\n{text}", e.from, e.to);
                }
            }
        }
    }

    pub fn with_order(seed: u64) -> String {
        let mut text = generate(seed + 5000, 3, 20);
        let tops: Vec<String> = text
            .lines()
            .filter(|l| l.starts_with("  subgraph "))
            .filter_map(|l| {
                l.split_whitespace()
                    .nth(1)
                    .and_then(|w| w.split('[').next())
                    .map(str::to_owned)
            })
            .collect();
        if tops.len() >= 2 {
            let _ = writeln!(text, "  %% order: {}", tops.join(" > "));
        }
        text
    }

    /// The width in px of a boundary title line: 12 px bold, 7 % wider than regular.
    pub fn title_width(text: &str) -> f64 {
        note_width(text) / 11.0 * 12.0 * 1.07
    }

    /// The width in px of `text` at 11 px: Helvetica for ASCII, 1 em for the rest, as the drawing measures.
    pub fn note_width(text: &str) -> f64 {
        const ADV: &str = "278 278 355 556 556 889 667 191 333 333 389 584 278 333 278 278 556 556 556 556 556 556 556 556 556 556 278 278 584 584 584 556 1015 667 667 722 722 667 611 778 722 278 500 667 556 833 722 778 667 778 722 667 611 722 667 944 667 667 611 278 278 278 469 556 333 556 556 500 556 556 278 556 556 222 222 500 222 833 556 556 556 556 333 500 278 556 500 722 500 500 500 334 260 334 584";
        let table: Vec<f64> = ADV.split(' ').map(|w| w.parse().unwrap()).collect();
        text.chars()
            .map(|c| match (u32::from(c).checked_sub(32), c.is_ascii()) {
                (Some(at), true) => {
                    table
                        .get(usize::try_from(at).unwrap_or(0))
                        .copied()
                        .unwrap_or(0.0)
                        / 1000.0
                        * 11.0
                }
                _ => 11.0,
            })
            .sum()
    }
}

#[cfg(test)]
use std::collections::BTreeSet;
#[cfg(test)]
use std::fmt::Write as _;
#[cfg(test)]
use support::*;

#[test]
fn generated_contracts_keep_the_drawings_promises() {
    for seed in 1..=300u64 {
        let text = generate(seed, 4, 14);
        check(&text, &DrawOptions::default(), &format!("seed {seed}"));
    }
}

#[test]
fn generated_contracts_collapsed_keep_the_promises() {
    for seed in 1..=150u64 {
        let text = generate(seed + 1000, 4, 14);
        let Some(c) = parse(&text) else { continue };
        let collapsed = c
            .nodes
            .values()
            .filter_map(|n| n.boundary.clone())
            .take(2)
            .collect();
        check(
            &text,
            &DrawOptions {
                collapsed,
                overlay: None,
            },
            &format!("seed {seed}"),
        );
    }
}

#[test]
fn generated_contracts_with_order_keep_the_promises() {
    let mut parsed = 0;
    for seed in 1..=150u64 {
        let text = with_order(seed);
        if parse(&text).is_some() {
            parsed += 1;
        }
        check(
            &text,
            &DrawOptions::default(),
            &format!("order seed {seed}"),
        );
        if let Some(c) = parse(&text) {
            let d = layout(&c, &DrawOptions::default());
            for w in d.layers.windows(2) {
                assert!(w[0].y + w[0].h <= w[1].y + 0.01, "bands overlap\n{text}");
            }
            let order = text.lines().find(|l| l.contains("%% order")).map(|l| {
                l.split(':')
                    .nth(1)
                    .unwrap()
                    .split('>')
                    .map(|s| s.trim().to_owned())
                    .collect::<Vec<_>>()
            });
            for pair in order.iter().flat_map(|o| o.windows(2)) {
                let top = |id: &str| d.containers.iter().find(|c| c.id == id).map(|c| (c.y, c.h));
                if let (Some(a), Some(b)) = (top(&pair[0]), top(&pair[1])) {
                    assert!(
                        a.0 + a.1 <= b.0 + 0.01,
                        "{} is not above {}\n{text}",
                        pair[0],
                        pair[1]
                    );
                }
            }
        }
    }
    assert!(parsed > 50, "only {parsed} parsed");
}

#[test]
fn deep_self_loops_and_parallel_arrows() {
    let mut text = String::from("flowchart LR\n");
    for i in 0..6 {
        let _ = writeln!(text, "{}subgraph d{i}[\"D{i}\"]", "  ".repeat(i + 1));
    }
    text.push_str("      leaf\n      other\n");
    for i in (0..6).rev() {
        let _ = writeln!(text, "{}end", "  ".repeat(i + 1));
    }
    text.push_str("  loose\n  leaf --> leaf\n  leaf --> other\n  other --> leaf\n  loose --> leaf\n  loose -.-> leaf\n  d0 --> d0\n  d2 --> loose\n");
    check(&text, &DrawOptions::default(), "deep");
}

#[test]
fn two_thousand_nodes_finish() {
    let mut text = String::from("flowchart LR\n");
    for b in 0..40 {
        let _ = writeln!(text, "  subgraph g{b}[\"G{b}\"]");
        for n in 0..50 {
            let _ = writeln!(text, "    n{b}x{n}");
        }
        text.push_str("  end\n");
    }
    for b in 1..40 {
        let _ = writeln!(text, "  n{b}x1 --> n{}x2", b - 1);
    }
    let c = parse(&text).unwrap();
    let start = std::time::Instant::now();
    let d = layout(&c, &DrawOptions::default());
    assert_eq!(d.nodes.len(), 2000);
    assert!(start.elapsed().as_secs() < 20, "took {:?}", start.elapsed());
}

#[test]
fn dense_contracts_keep_the_promises() {
    for seed in 1..=120u64 {
        let text = generate(seed + 9000, 3, 150);
        check(
            &text,
            &DrawOptions::default(),
            &format!("dense seed {seed}"),
        );
    }
}

#[test]
fn count_labels_do_not_sit_on_a_node() {
    use driftwall::drawing::{EdgeOverlay, Overlay};
    for seed in 1..=200u64 {
        let text = generate(seed + 20000, 3, 25);
        let Some(c) = parse(&text) else { continue };
        let mut overlay = Overlay::default();
        for e in c.edges.keys() {
            overlay.edges.insert(
                (e.from.to_string(), e.to.to_string()),
                EdgeOverlay {
                    status: "ok".into(),
                    count: 123,
                },
            );
        }
        let d = layout(
            &c,
            &DrawOptions {
                collapsed: BTreeSet::new(),
                overlay: Some(overlay),
            },
        );
        let svg = driftwall::drawing::svg(&d);
        for line in svg.lines().filter(|l| l.contains("class=\"cnt\"")) {
            let num = |key: &str| -> f64 {
                let at = line.find(key).unwrap() + key.len();
                line.get(at..)
                    .unwrap_or("")
                    .split('"')
                    .next()
                    .unwrap()
                    .parse()
                    .unwrap()
            };
            // the ink of "123": 3 digits of 6.2 px, baseline y, 8 px high
            let (x, y) = (num("x=\""), num("y=\""));
            let (x0, x1, y0, y1) = (x - 9.4, x + 9.4, y - 8.0, y);
            for n in &d.nodes {
                let hit = x0 < n.x + n.w && x1 > n.x && y0 < n.y + n.h && y1 > n.y;
                assert!(
                    !hit,
                    "seed {seed}: a count at ({x},{y}) sits on node {}\n{text}",
                    n.id
                );
            }
        }
    }
}

#[test]
fn a_tile_note_stays_inside_its_tile() {
    use driftwall::drawing::{Meter, NodeOverlay, Overlay, atlas, atlas_svg};
    let c = parse("flowchart LR\n  subgraph s[\"S\"]\n    a_rather_long_node_identifier\n  end\n  subgraph t[\"T\"]\n    x\n  end\n  x --> a_rather_long_node_identifier\n").unwrap();
    let mut o = Overlay::default();
    o.nodes.insert(
        "a_rather_long_node_identifier".into(),
        NodeOverlay {
            meters: vec![Meter {
                name: "interface".into(),
                actual: 120,
                limit: 100,
            }],
            findings: 5,
            files: 3,
        },
    );
    let a = atlas(&c, Some(&o));
    let svg = atlas_svg(&a, 0);
    for g in svg.split("<g class=\"container\"").skip(1) {
        let g = g.split("</g>").next().unwrap();
        let attr = |from: &str, key: &str| -> f64 {
            let at = g.find(from).unwrap();
            let at = g.get(at..).unwrap_or("").find(key).unwrap() + at + key.len();
            g.get(at..)
                .unwrap_or("")
                .split('"')
                .next()
                .unwrap()
                .parse()
                .unwrap()
        };
        let width = attr("<rect", "width=\"");
        for note in g.split("class=\"note\"").skip(1) {
            let body = note.split('>').nth(1).unwrap().split('<').next().unwrap();
            assert!(
                note_width(body) <= width,
                "note `{body}` is {}px in a {width}px tile",
                note_width(body)
            );
        }
    }
}

#[test]
fn edge_declaration_order_does_not_change_the_svg() {
    for seed in 1..=150u64 {
        let text = with_order(seed);
        let Some(c) = parse(&text) else { continue };
        let (body, rest): (Vec<&str>, Vec<&str>) = text
            .lines()
            .partition(|l| l.contains(" --") || l.contains(" -."));
        let mut rev = rest.clone();
        rev.extend(body.iter().rev());
        let again = parse(&(rev.join("\n") + "\n")).unwrap();
        let (a, b) = (
            driftwall::drawing::svg(&layout(&c, &DrawOptions::default())),
            driftwall::drawing::svg(&layout(&again, &DrawOptions::default())),
        );
        assert_eq!(a, b, "seed {seed}\n{text}");
    }
}

#[test]
fn geometry_is_whole_px() {
    for seed in 1..=200u64 {
        let text = with_order(seed);
        let Some(c) = parse(&text) else { continue };
        let d = layout(&c, &DrawOptions::default());
        let whole = |v: f64| (v - v.round()).abs() < 1e-9;
        assert!(
            whole(d.width) && whole(d.height),
            "seed {seed}: page {}x{}\n{text}",
            d.width,
            d.height
        );
        for k in &d.containers {
            assert!(
                [k.x, k.y, k.w, k.h].iter().all(|v| whole(*v)),
                "seed {seed}: container {} {:?}\n{text}",
                k.id,
                (k.x, k.y, k.w, k.h)
            );
        }
        for n in &d.nodes {
            assert!(
                [n.x, n.y, n.w, n.h].iter().all(|v| whole(*v)),
                "seed {seed}: node {} {:?}\n{text}",
                n.id,
                (n.x, n.y, n.w, n.h)
            );
        }
        for l in &d.layers {
            assert!(
                whole(l.y) && whole(l.h),
                "seed {seed}: layer {} {} {}",
                l.boundary,
                l.y,
                l.h
            );
        }
    }
}

#[test]
fn the_worst_meter_is_judged_on_the_exact_share_not_the_rounded_one() {
    use driftwall::drawing::{Meter, NodeOverlay, Overlay, atlas};
    let c = parse("flowchart LR\n  subgraph s[\"S\"]\n    a\n    b\n  end\n").unwrap();
    let meter = |actual| NodeOverlay {
        meters: vec![Meter {
            name: "lines".into(),
            actual,
            limit: 10_000,
        }],
        findings: 0,
        files: 1,
    };
    let mut o = Overlay::default();
    o.nodes.insert("a".into(), meter(10_001));
    o.nodes.insert("b".into(), meter(10_004));
    let a = atlas(&c, Some(&o));
    let tile = a.containers.iter().find(|k| k.id == "s").unwrap();
    assert_eq!(tile.summary.worst_meter.as_ref().unwrap().node, "b");
}

#[test]
fn generated_atlases_conserve_counts_and_end_on_what_layout_draws() {
    use driftwall::drawing::{EdgeOverlay, Overlay, atlas};
    for seed in 1..=120u64 {
        let text = with_order(seed + 40000);
        let Some(c) = parse(&text) else { continue };
        let mut overlay = Overlay::default();
        for (i, e) in c.edges.keys().enumerate() {
            let status = [
                "ok",
                "undeclared",
                "stale",
                "planned",
                "denied",
                "test-only",
            ][i % 6];
            overlay.edges.insert(
                (e.from.to_string(), e.to.to_string()),
                EdgeOverlay {
                    status: status.into(),
                    count: 1 + i % 4,
                },
            );
        }
        let a = atlas(&c, Some(&overlay));
        let total = |l: &driftwall::drawing::Level| -> usize {
            l.edges.iter().map(|e| e.edge.count).sum::<usize>() + l.internal
        };
        let last = total(a.levels.last().unwrap());
        for l in &a.levels {
            assert_eq!(total(l), last, "seed {seed} level {}\n{text}", l.level);
            for e in &l.edges {
                assert!(e.members >= 1);
                assert!(
                    e.edge
                        .points
                        .iter()
                        .all(|p| p.x.is_finite() && p.y.is_finite())
                );
            }
        }
        let full = layout(
            &c,
            &DrawOptions {
                collapsed: BTreeSet::new(),
                overlay: Some(overlay.clone()),
            },
        );
        let top = &a.levels.last().unwrap().edges;
        assert_eq!(
            top.len(),
            full.edges.len(),
            "seed {seed}: last level has the edges of layout\n{text}"
        );
        for (x, y) in top.iter().zip(&full.edges) {
            assert_eq!(
                (&x.edge.from, &x.edge.to, x.edge.count, &x.edge.status),
                (&y.from, &y.to, y.count, &y.status),
                "seed {seed}"
            );
        }
        for k in &a.containers {
            let inside = a
                .nodes
                .iter()
                .filter(|n| {
                    let mut p = n.parent.clone();
                    while let Some(id) = p {
                        if id == k.id {
                            return true;
                        }
                        p = a
                            .containers
                            .iter()
                            .find(|c| c.id == id)
                            .and_then(|c| c.parent.clone());
                    }
                    false
                })
                .count();
            assert_eq!(k.summary.nodes, inside, "seed {seed}: summary of {}", k.id);
        }
    }
}
