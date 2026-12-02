//! `driftwall::drawing`: the layout and the SVG of a contract (see "Drawing" in `docs/DESIGN.md`).

#[path = "drawing/xml.rs"]
mod xml;

// why: clippy's allow-*-in-tests covers only cfg(test) code, and these helpers are not #[test] fns.
#[cfg(test)]
mod support {
    use std::collections::{BTreeMap, BTreeSet};

    use driftwall::contract::Contract;
    use driftwall::diagram;
    pub use driftwall::drawing::{DrawOptions, layout};
    use driftwall::drawing::{Drawing, EdgeOverlay, Meter, NodeOverlay, Overlay};

    /// Layers, nesting, every arrow kind, a boundary edge and a node outside any boundary.
    pub const SHOP: &str = "flowchart LR
  subgraph entry[\"Entry\"]
    storefront[\"storefront: pages and forms\"]
  end
  subgraph features[\"Features\"]
    subgraph billing[\"Billing\"]
      invoices
      payments[\"payments: charges, refunds and a very long description that has to wrap\"]
    end
    subgraph search[\"Search\"]
      index
      ranking
    end
    catalogue
  end
  subgraph shared[\"Shared\"]
    kernel
    store
    metrics
    logging
    tracing
    clock
  end
  gateway
  storefront --> invoices
  storefront --> index
  invoices --> payments
  payments -.-> kernel
  index --> ranking
  ranking -->|type| kernel
  catalogue -->|test| store
  features --> shared
  gateway --> storefront
  kernel --> store
  store --> kernel
  %% order: entry > features > shared
";

    pub const OWN: &str = include_str!("../architecture.mmd");

    pub fn parse(text: &str) -> Contract {
        diagram::parse(text).unwrap()
    }

    pub fn draw(text: &str) -> Drawing {
        layout(&parse(text), &DrawOptions::default())
    }

    pub fn fixtures() -> Vec<(&'static str, String)> {
        let nested = "flowchart LR
  subgraph a[\"A\"]
    subgraph b[\"B\"]
      subgraph c[\"C\"]
        deep
        deeper
      end
      mid
    end
    top
  end
  deep --> top
  mid --> deeper
";
        let loose = "flowchart LR
  one
  two
  one --> two
  two --> one
";
        let grid = "flowchart LR
  subgraph g[\"G\"]
    a1
    a2
    a3
    a4
    a5
    a6
    a7
  end
  a1 --> a2
";
        vec![
            ("shop", SHOP.to_owned()),
            ("nested", nested.to_owned()),
            ("loose", loose.to_owned()),
            ("grid", grid.to_owned()),
            ("own", OWN.to_owned()),
        ]
    }

    pub fn overlay(edges: &[(&str, &str, &str, usize)]) -> Overlay {
        Overlay {
            edges: edges
                .iter()
                .map(|(from, to, status, count)| {
                    (
                        ((*from).to_owned(), (*to).to_owned()),
                        EdgeOverlay {
                            status: (*status).to_owned(),
                            count: *count,
                        },
                    )
                })
                .collect::<BTreeMap<_, _>>(),
            nodes: BTreeMap::from([(
                "kernel".to_owned(),
                NodeOverlay {
                    meters: vec![
                        Meter {
                            name: "lines".to_owned(),
                            actual: 90,
                            limit: 100,
                        },
                        Meter {
                            name: "files".to_owned(),
                            actual: 12,
                            limit: 10,
                        },
                    ],
                    findings: 3,
                    files: 12,
                },
            )]),
        }
    }

    pub fn collapsed(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    pub use driftwall::drawing::svg as write;

    /// The straight segments of a path: its corners, which the rounded `d` cuts short.
    pub fn segments(edge: &driftwall::drawing::DrawnEdge) -> Vec<((f64, f64), (f64, f64))> {
        edge.points
            .windows(2)
            .map(|pair| ((pair[0].x, pair[0].y), (pair[1].x, pair[1].y)))
            .collect()
    }

    /// Helvetica advance widths per 1000 em for ASCII space to `~`, written out again here.
    pub const HELVETICA: &str = "278 278 355 556 556 889 667 191 333 333 389 584 278 333 278 278 556 556 556 556 556 556 556 556 556 556 278 278 584 584 584 556 1015 667 667 722 722 667 611 778 722 278 500 667 556 833 722 778 667 778 722 667 611 722 667 944 667 667 611 278 278 278 469 556 333 556 556 500 556 556 278 556 556 222 222 500 222 833 556 556 556 556 333 500 278 556 500 722 500 500 500 334 260 334 584";

    pub fn line_width(line: &str, size: f64) -> f64 {
        let table: Vec<f64> = HELVETICA.split(' ').map(|w| w.parse().unwrap()).collect();
        line.chars()
            .map(|c| {
                match u32::from(c)
                    .checked_sub(32)
                    .and_then(|at| table.get(usize::try_from(at).unwrap()))
                {
                    Some(units) if c.is_ascii() => units / 1000.0 * size,
                    _ => size,
                }
            })
            .sum()
    }
}

use support::*;

const EPS: f64 = 0.11;

#[test]
fn no_two_nodes_overlap() {
    for (name, text) in fixtures() {
        let drawing = draw(&text);
        for (at, a) in drawing.nodes.iter().enumerate() {
            for b in drawing.nodes.iter().skip(at + 1) {
                let apart =
                    a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(apart, "{name}: {} overlaps {}", a.id, b.id);
            }
        }
    }
}

#[test]
fn every_child_is_inside_its_container_with_padding() {
    for (name, text) in fixtures() {
        let contract = parse(&text);
        let drawing = draw(&text);
        for node in &drawing.nodes {
            let info = contract
                .nodes
                .iter()
                .find(|(id, _)| id.as_str() == node.id)
                .unwrap()
                .1;
            let boundaries: Vec<&str> = info.boundaries().collect();
            for boundary in boundaries {
                let c = drawing
                    .containers
                    .iter()
                    .find(|c| c.id == boundary)
                    .unwrap();
                assert!(
                    node.x >= c.x + 8.0
                        && node.y >= c.y + 20.0
                        && node.x + node.w <= c.x + c.w - 8.0
                        && node.y + node.h <= c.y + c.h - 8.0,
                    "{name}: {} escapes {boundary}",
                    node.id
                );
            }
        }
        for inner in &drawing.containers {
            let Some(outer) = contract.nodes.values().find_map(|info| {
                let chain: Vec<&str> = info.boundaries().collect();
                let at = chain.iter().position(|id| *id == inner.id)?;
                at.checked_sub(1).map(|before| chain[before].to_owned())
            }) else {
                continue;
            };
            let o = drawing.containers.iter().find(|c| c.id == outer).unwrap();
            assert!(
                inner.x >= o.x + 8.0
                    && inner.x + inner.w <= o.x + o.w - 8.0
                    && inner.y >= o.y + 20.0,
                "{name}: {} escapes {outer}",
                inner.id
            );
        }
    }
}

#[test]
fn sibling_containers_do_not_overlap() {
    for (name, text) in fixtures() {
        let contract = parse(&text);
        let drawing = draw(&text);
        let parent_of = |id: &str| -> Option<String> {
            contract.nodes.values().find_map(|info| {
                let chain: Vec<&str> = info.boundaries().collect();
                let at = chain.iter().position(|b| *b == id)?;
                Some(
                    at.checked_sub(1)
                        .map_or(String::new(), |b| chain[b].to_owned()),
                )
            })
        };
        for (at, a) in drawing.containers.iter().enumerate() {
            for b in drawing.containers.iter().skip(at + 1) {
                if parent_of(&a.id) != parent_of(&b.id) {
                    continue;
                }
                let apart =
                    a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(apart, "{name}: {} overlaps {}", a.id, b.id);
            }
        }
    }
}

#[test]
fn order_bands_run_top_to_bottom() {
    for (text, chain) in [
        (SHOP, vec!["entry", "features", "shared"]),
        (OWN, vec!["entry", "output", "engine", "sources", "shared"]),
    ] {
        let drawing = draw(text);
        let ys: Vec<f64> = chain
            .iter()
            .map(|id| drawing.containers.iter().find(|c| c.id == *id).unwrap())
            .map(|c| c.y)
            .collect();
        assert!(
            ys.windows(2).all(|pair| pair[0] < pair[1]),
            "{chain:?}: {ys:?}"
        );
        let layers: Vec<&str> = drawing.layers.iter().map(|l| l.boundary.as_str()).collect();
        assert_eq!(layers, chain);
        let bands: Vec<(f64, f64)> = drawing.layers.iter().map(|l| (l.y, l.h)).collect();
        assert!(
            bands.windows(2).all(|p| p[0].0 + p[0].1 <= p[1].0),
            "{bands:?}"
        );
    }
}

#[test]
fn every_edge_path_starts_and_ends_on_its_borders() {
    for (name, text) in fixtures() {
        let drawing = draw(&text);
        let boxes: Vec<(&str, f64, f64, f64, f64)> = drawing
            .nodes
            .iter()
            .map(|n| (n.id.as_str(), n.x, n.y, n.w, n.h))
            .chain(
                drawing
                    .containers
                    .iter()
                    .map(|c| (c.id.as_str(), c.x, c.y, c.w, c.h)),
            )
            .collect();
        let on_border = |id: &str, px: f64, py: f64| {
            let (_, x, y, w, h) = boxes.iter().find(|b| b.0 == id).unwrap();
            let vertical = ((px - x).abs() < EPS || (px - (x + w)).abs() < EPS)
                && py >= y - EPS
                && py <= y + h + EPS;
            let horizontal = ((py - y).abs() < EPS || (py - (y + h)).abs() < EPS)
                && px >= x - EPS
                && px <= x + w + EPS;
            vertical || horizontal
        };
        assert!(!drawing.edges.is_empty(), "{name}");
        for edge in &drawing.edges {
            let first = edge.points.first().unwrap();
            let last = edge.points.last().unwrap();
            assert!(
                on_border(&edge.from, first.x, first.y),
                "{name}: {} starts off {}",
                edge.d,
                edge.from
            );
            assert!(
                on_border(&edge.to, last.x, last.y),
                "{name}: {} ends off {}",
                edge.d,
                edge.to
            );
        }
    }
}

#[test]
fn no_label_is_wider_than_its_box() {
    for (name, text) in fixtures() {
        let drawing = draw(&text);
        for node in &drawing.nodes {
            for line in &node.lines {
                assert!(
                    line_width(line, 13.0) <= node.w - 24.0 + EPS,
                    "{name}: {line}"
                );
            }
        }
        for c in &drawing.containers {
            for line in &c.lines {
                assert!(
                    line_width(line, 12.0) * 1.07 <= c.w - 24.0 + EPS,
                    "{name}: {line}"
                );
            }
        }
    }
}

#[test]
fn layout_is_deterministic() {
    for (name, text) in fixtures() {
        assert_eq!(draw(&text), draw(&text), "{name}");
    }
}

#[test]
fn declaring_the_same_contract_in_another_line_order_gives_the_same_svg() {
    let forward = SHOP;
    let mut lines: Vec<&str> = forward.lines().collect();
    // why: only the arrows and the directive are free of nesting, so reverse those lines.
    let start = lines
        .iter()
        .position(|l| l.starts_with("  storefront -->"))
        .unwrap();
    lines[start..].reverse();
    let reversed = format!("{}\n", lines.join("\n"));
    let reordered = reversed.replace("  %% order: entry > features > shared\n", "");
    let reordered = format!("{reordered}  %% order: entry > features > shared\n");
    let opts = DrawOptions::default();
    assert_eq!(
        write(&layout(&parse(forward), &opts)),
        write(&layout(&parse(&reordered), &opts))
    );
}

#[test]
fn what_mermaid_cannot_draw_lays_out_and_is_escaped() {
    let text = "flowchart LR
  class
  end-user
  a--b
  default
  quoted[\"uses (x)\"]
  braced[\"x[1]\"]
  curly[\"{x}\"]
  apostrophe[\"it's <&> done\"]
  class --> end-user
  a--b --> default
  quoted --> braced
  curly --> apostrophe
";
    let drawing = draw(text);
    let ids: Vec<&str> = drawing.nodes.iter().map(|n| n.id.as_str()).collect();
    for id in [
        "class",
        "end-user",
        "a--b",
        "default",
        "quoted",
        "braced",
        "curly",
        "apostrophe",
    ] {
        assert!(ids.contains(&id), "{id}");
    }
    assert_eq!(drawing.edges.len(), 4);
    let out = write(&drawing);
    xml::well_formed(&out).unwrap();
    for shown in ["uses (x)", "x[1]", "{x}", "it&apos;s &lt;&amp;&gt; done"] {
        assert!(out.contains(shown), "{shown}");
    }
}

#[test]
fn a_collapsed_boundary_merges_its_arrows_and_adds_their_counts() {
    let contract = parse(SHOP);
    let sites = overlay(&[
        ("storefront", "invoices", "ok", 4),
        ("storefront", "index", "ok", 3),
        ("invoices", "payments", "ok", 2),
    ]);
    let options = DrawOptions {
        collapsed: collapsed(&["features"]),
        overlay: Some(sites),
    };
    let drawing = layout(&contract, &options);
    let features = drawing
        .containers
        .iter()
        .find(|c| c.id == "features")
        .unwrap();
    assert!(features.collapsed);
    assert!(!drawing.nodes.iter().any(|n| n.id == "invoices"));
    let merged: Vec<_> = drawing
        .edges
        .iter()
        .filter(|e| e.from == "storefront" && e.to == "features")
        .collect();
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].count, 7);
    assert!(drawing.edges.iter().all(|e| e.from != e.to));
    let mut targets: Vec<&str> = drawing
        .edges
        .iter()
        .filter(|e| e.from == "features")
        .map(|e| e.to.as_str())
        .collect();
    targets.sort_unstable();
    // why: payments and ranking both use kernel, so the two arrows are one.
    assert_eq!(targets, ["kernel", "shared", "store"]);
}

#[test]
fn the_overlay_draws_undeclared_edges_and_maps_statuses_to_styles() {
    let contract = parse(SHOP);
    let sites = overlay(&[
        ("gateway", "kernel", "undeclared", 5),
        ("storefront", "invoices", "stale", 0),
        ("invoices", "payments", "denied", 1),
        ("payments", "kernel", "planned-realized", 2),
        ("index", "ranking", "ok", 9),
    ]);
    let options = DrawOptions {
        collapsed: collapsed(&[]),
        overlay: Some(sites),
    };
    let drawing = layout(&contract, &options);
    let undeclared = drawing
        .edges
        .iter()
        .find(|e| e.from == "gateway" && e.to == "kernel")
        .unwrap();
    assert_eq!(undeclared.kind, None);
    assert_eq!(undeclared.status, "undeclared");
    let busy = drawing
        .edges
        .iter()
        .find(|e| e.from == "index" && e.to == "ranking")
        .unwrap();
    let quiet = drawing
        .edges
        .iter()
        .find(|e| e.from == "ranking" && e.to == "kernel")
        .unwrap();
    assert!(busy.stroke_width > quiet.stroke_width);
    assert_eq!(quiet.kind.as_deref(), Some("type"));
    let out = write(&drawing);
    xml::well_formed(&out).unwrap();
    for class in [
        "s-undeclared",
        "s-stale",
        "s-denied",
        "s-planned-realized",
        "k-planned",
        "k-test",
        "class=\"cross\"",
    ] {
        assert!(out.contains(class), "{class}");
    }
    assert!(out.contains("prefers-color-scheme:dark"));
    assert!(out.contains("-apple-system"));
    let kernel = drawing.nodes.iter().find(|n| n.id == "kernel").unwrap();
    assert_eq!((kernel.meters.len(), kernel.findings), (2, 3));
    assert!(out.contains("class=\"bar amber\"") && out.contains("class=\"bar red\""));
}

#[test]
fn the_picture_of_the_contract_is_written_for_a_human_to_open() {
    let drawing = draw(OWN);
    let out = write(&drawing);
    xml::well_formed(&out).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("drawing-own.svg"), &out).unwrap();
    assert!(drawing.nodes.len() >= 19);
}

#[test]
fn no_edge_segment_crosses_a_node_other_than_its_ends() {
    for (name, text) in fixtures() {
        let drawing = draw(&text);
        for edge in &drawing.edges {
            for ((x1, y1), (x2, y2)) in segments(edge) {
                let (lx, hx, ly, hy) = (x1.min(x2), x1.max(x2), y1.min(y2), y1.max(y2));
                for node in &drawing.nodes {
                    if node.id == edge.from || node.id == edge.to {
                        continue;
                    }
                    let inside =
                        lx < node.x + node.w && hx > node.x && ly < node.y + node.h && hy > node.y;
                    assert!(
                        !inside,
                        "{name}: {} to {} crosses {} ({x1},{y1})-({x2},{y2})",
                        edge.from, edge.to, node.id
                    );
                }
            }
        }
    }
}

#[test]
fn every_path_segment_is_axis_aligned() {
    for (name, text) in fixtures() {
        let drawing = draw(&text);
        for edge in &drawing.edges {
            for ((x1, y1), (x2, y2)) in segments(edge) {
                assert!(
                    (x1 - x2).abs() < EPS || (y1 - y2).abs() < EPS,
                    "{name}: {} to {} has a slanted segment",
                    edge.from,
                    edge.to
                );
            }
            // why: the drawn path is lines and a quadratic curve at each corner, nothing else.
            let words: Vec<&str> = edge
                .d
                .split_whitespace()
                .filter(|w| w.chars().all(|c| c.is_ascii_alphabetic()))
                .collect();
            assert!(
                words.iter().all(|w| ["M", "L", "Q"].contains(w)),
                "{}",
                edge.d
            );
            let mut at = (0.0, 0.0);
            let mut rest = edge.d.split_whitespace();
            while let Some(word) = rest.next() {
                let count = match word {
                    "M" | "L" => 2,
                    "Q" => 4,
                    _ => continue,
                };
                let values: Vec<f64> = (0..count)
                    .map(|_| rest.next().unwrap().parse().unwrap())
                    .collect();
                let to = (values[count - 2], values[count - 1]);
                if word == "L" {
                    assert!(
                        (at.0 - to.0).abs() < EPS || (at.1 - to.1).abs() < EPS,
                        "{name}: {}",
                        edge.d
                    );
                }
                at = to;
            }
        }
    }
}

#[test]
fn the_own_contract_is_neither_a_strip_nor_a_tower() {
    let drawing = draw(OWN);
    let ratio = drawing.width / drawing.height;
    assert!(drawing.width <= 1800.0, "{}", drawing.width);
    assert!(
        // why: each rank of siblings is its own row, so a contract of chains is taller than wide.
        (0.75..=2.2).contains(&ratio),
        "{} x {}",
        drawing.width,
        drawing.height
    );
}

#[test]
fn two_edges_to_one_target_from_one_band_share_their_final_segment() {
    let drawing = draw(SHOP);
    let into_kernel: Vec<_> = drawing
        .edges
        .iter()
        .filter(|e| e.to == "kernel" && (e.from == "payments" || e.from == "ranking"))
        .collect();
    assert_eq!(into_kernel.len(), 2);
    let ends: Vec<_> = into_kernel
        .iter()
        .map(|e| {
            let n = e.points.len();
            (e.points[n - 2], e.points[n - 1])
        })
        .collect();
    assert_eq!(ends[0].1, ends[1].1, "one port for both");
    let (a, b) = (ends[0].0, ends[1].0);
    assert!(
        (a.x - b.x).abs() < EPS,
        "{a:?} {b:?}: the last segments are on one line"
    );
    assert!((ends[0].1.x - a.x).abs() < EPS && (ends[1].1.x - b.x).abs() < EPS);
}

#[test]
fn a_chain_of_siblings_is_three_rows_and_no_arrow_enters_from_below() {
    let drawing = draw(
        "flowchart LR
  subgraph g[\"G\"]
    a
    b
    c
  end
  a --> b
  b --> c
",
    );
    let at = |id: &str| drawing.nodes.iter().find(|n| n.id == id).unwrap();
    let (a, b, c) = (at("a"), at("b"), at("c"));
    assert!(a.y + a.h < b.y && b.y + b.h < c.y);
    for edge in &drawing.edges {
        let n = edge.points.len();
        assert!(
            edge.points[n - 1].y > edge.points[n - 2].y,
            "{} to {} enters from below",
            edge.from,
            edge.to
        );
    }
}

#[test]
fn a_row_sits_nearer_its_neighbour_than_the_middle_of_its_boundary() {
    let drawing = draw(
        "flowchart LR
  subgraph g[\"G\"]
    a
    b
    c
    e
    d
  end
  a --> d
",
    );
    let at = |id: &str| drawing.nodes.iter().find(|n| n.id == id).unwrap();
    let (a, d) = (at("a"), at("d"));
    let g = drawing.containers.iter().find(|c| c.id == "g").unwrap();
    let middle = g.x + g.w / 2.0;
    let mid = |n: &driftwall::drawing::NodeBox| n.x + n.w / 2.0;
    assert!(
        (mid(d) - mid(a)).abs() < (middle - mid(a)).abs(),
        "d at {} a at {} middle {middle}",
        mid(d),
        mid(a)
    );
}

#[test]
fn no_two_count_labels_overlap() {
    let contract = parse(OWN);
    let edges: Vec<(String, String)> = contract
        .edges
        .keys()
        .map(|edge| (edge.from.to_string(), edge.to.to_string()))
        .collect();
    let sites: Vec<(&str, &str, &str, usize)> = edges
        .iter()
        .enumerate()
        .map(|(at, (from, to))| (from.as_str(), to.as_str(), "ok", 2 + at % 90))
        .collect();
    let drawing = layout(
        &contract,
        &DrawOptions {
            collapsed: collapsed(&[]),
            overlay: Some(overlay(&sites)),
        },
    );
    let boxes: Vec<(f64, f64, f64)> = drawing
        .edges
        .iter()
        .filter(|e| e.count > 1)
        .map(|e| (e.label.x, e.label.y, 7.0 * f64::from(e.count.ilog10() + 1)))
        .collect();
    assert!(boxes.len() > 30);
    for (at, a) in boxes.iter().enumerate() {
        for b in boxes.iter().skip(at + 1) {
            let apart = (a.0 - b.0).abs() >= f64::midpoint(a.2, b.2) || (a.1 - b.1).abs() >= 12.0;
            assert!(apart, "{a:?} overlaps {b:?}");
        }
    }
}

#[test]
fn a_contract_with_no_sibling_edges_keeps_its_boxes() {
    let drawing = draw(
        "flowchart LR
  subgraph g[\"G\"]
    a1
    a2
    a3
    a4
    a5
    a6
    a7
  end
  subgraph h[\"H\"]
    b1
    b2
  end
  solo
  other[\"other: a longer label\"]
",
    );
    let mut boxes: Vec<String> = drawing
        .containers
        .iter()
        .map(|c| (c.x, c.y, c.w, c.h))
        .chain(drawing.nodes.iter().map(|n| (n.x, n.y, n.w, n.h)))
        .map(|(x, y, w, h)| format!("{x} {y} {w} {h}"))
        .collect();
    boxes.sort_unstable();
    let mut before: Vec<String> = [
        "24 48 316 239",
        "38 78 72 33",
        "38 159 72 33",
        "146 78 72 33",
        "146 159 72 33",
        "146 240 72 33",
        "254 78 72 33",
        "254 159 72 33",
        "388 129 208 77",
        "402 159 72 33",
        "510 159 72 33",
        "644 151 139 33",
        "831 151 72 33",
    ]
    .map(str::to_owned)
    .to_vec();
    before.sort_unstable();
    assert_eq!(boxes, before);
}
