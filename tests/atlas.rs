//! `driftwall::drawing::atlas`: one layout shown at every level of detail (see "Atlas (semantic
//! zoom)" in `docs/DESIGN.md`).

// why: clippy's allow-*-in-tests covers only cfg(test) code, and these helpers are not #[test] fns.
#[cfg(test)]
mod support {
    use std::collections::BTreeMap;

    use driftwall::contract::Contract;
    use driftwall::diagram;
    pub use driftwall::drawing::{Atlas, DrawOptions, atlas, atlas_svg, layout};
    use driftwall::drawing::{EdgeOverlay, Meter, NodeOverlay, Overlay};

    pub const SHOP: &str = "flowchart LR
  subgraph entry[\"Entry\"]
    storefront[\"storefront: pages and forms\"]
  end
  subgraph features[\"Features\"]
    subgraph billing[\"Billing\"]
      invoices
      payments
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
  %% order: entry > features > shared
";

    pub const NESTED: &str = "flowchart LR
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

    pub const OWN: &str = include_str!("../architecture.mmd");

    pub fn parse(text: &str) -> Contract {
        diagram::parse(text).unwrap()
    }

    fn meter(name: &str, actual: usize, limit: usize) -> Meter {
        Meter {
            name: name.to_owned(),
            actual,
            limit,
        }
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
            nodes: BTreeMap::from([
                (
                    "kernel".to_owned(),
                    NodeOverlay {
                        meters: vec![meter("lines", 90, 100), meter("files", 12, 10)],
                        findings: 3,
                        files: 12,
                    },
                ),
                (
                    "payments".to_owned(),
                    NodeOverlay {
                        meters: vec![meter("lines", 50, 100)],
                        findings: 1,
                        files: 4,
                    },
                ),
            ]),
        }
    }

    /// Declared, undeclared and internal edges with counts.
    pub fn shop_sites() -> Overlay {
        overlay(&[
            ("storefront", "invoices", "ok", 4),
            ("storefront", "index", "stale", 1),
            ("invoices", "payments", "ok", 2),
            ("payments", "kernel", "planned", 1),
            ("ranking", "kernel", "ok", 5),
            ("catalogue", "kernel", "undeclared", 2),
            ("kernel", "store", "ok", 3),
        ])
    }

    /// Meters and findings for a few nodes of the own contract.
    pub fn demo_overlay() -> Overlay {
        let mut sites = overlay(&[]);
        sites.nodes.clear();
        for (id, actual, limit, findings) in [
            ("drawing", 2900, 4500, 0),
            ("diagram", 12400, 12500, 2),
            ("init", 4700, 5700, 1),
        ] {
            sites.nodes.insert(
                id.to_owned(),
                NodeOverlay {
                    meters: vec![meter("lines", actual, limit)],
                    findings,
                    files: 3,
                },
            );
        }
        sites
    }

    /// The ids visible at `level`: closed tiles and nodes.
    pub fn visible(atlas: &Atlas, level: u32) -> Vec<String> {
        let open = |parent: &Option<String>| {
            parent.as_ref().is_none_or(|id| {
                atlas
                    .containers
                    .iter()
                    .find(|c| &c.id == id)
                    .is_some_and(|c| c.depth <= level)
            })
        };
        let mut ids: Vec<String> = atlas
            .containers
            .iter()
            .filter(|c| c.depth == level + 1 && open(&c.parent))
            .map(|c| c.id.clone())
            .collect();
        ids.extend(
            atlas
                .nodes
                .iter()
                .filter(|n| open(&n.parent))
                .map(|n| n.node.id.clone()),
        );
        ids
    }

    /// The rect of a container or node, and the ids from it up to the top.
    pub fn rect(atlas: &Atlas, id: &str) -> (f64, f64, f64, f64, Vec<String>) {
        let mut chain = Vec::new();
        let mut cursor = Some(id.to_owned());
        let mut found = None;
        while let Some(at) = cursor {
            let container = atlas.containers.iter().find(|c| c.id == at);
            let node = atlas.nodes.iter().find(|n| n.node.id == at);
            let (r, parent) = match (container, node) {
                (Some(c), _) => ((c.x, c.y, c.w, c.h), c.parent.clone()),
                (_, Some(n)) => ((n.node.x, n.node.y, n.node.w, n.node.h), n.parent.clone()),
                _ => panic!("no item {at}"),
            };
            found.get_or_insert(r);
            chain.push(at);
            cursor = parent;
        }
        let (x, y, w, h) = found.unwrap();
        (x, y, w, h, chain)
    }

    pub fn fixtures() -> Vec<(&'static str, String, Option<Overlay>)> {
        vec![
            ("shop", SHOP.to_owned(), Some(shop_sites())),
            ("shop-plain", SHOP.to_owned(), None),
            (
                "nested",
                NESTED.to_owned(),
                Some(overlay(&[
                    ("deep", "top", "ok", 1),
                    ("mid", "deeper", "ok", 2),
                ])),
            ),
            ("own", OWN.to_owned(), None),
            ("own-sites", OWN.to_owned(), Some(demo_overlay())),
        ]
    }
}

use support::*;

#[test]
fn rects_are_the_same_at_every_level_and_equal_layouts() {
    for (name, text, sites) in fixtures() {
        let contract = parse(&text);
        let map = atlas(&contract, sites.as_ref());
        let drawing = layout(
            &contract,
            &DrawOptions {
                overlay: sites.clone(),
                ..DrawOptions::default()
            },
        );
        assert_eq!(map.containers.len(), drawing.containers.len(), "{name}");
        for (c, d) in map.containers.iter().zip(&drawing.containers) {
            assert_eq!(
                (&c.id, c.x, c.y, c.w, c.h, c.depth, &c.lines),
                (&d.id, d.x, d.y, d.w, d.h, d.depth, &d.lines),
                "{name}"
            );
        }
        assert_eq!(map.nodes.len(), drawing.nodes.len(), "{name}");
        for (n, d) in map.nodes.iter().zip(&drawing.nodes) {
            assert_eq!(&n.node, d, "{name}");
        }
        assert_eq!((map.width, map.height), (drawing.width, drawing.height));
        assert_eq!(map.layers, drawing.layers, "{name}");
        // The picture of every level draws each visible item at that one rect.
        for level in 0..map.levels.len() {
            let level = u32::try_from(level).unwrap();
            let picture = atlas_svg(&map, level);
            for id in visible(&map, level) {
                let (x, y, w, h, _) = rect(&map, &id);
                let want = format!(r#"x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}""#);
                assert!(picture.contains(&want), "{name} level {level}: {id}");
            }
        }
    }
}

#[test]
fn no_edge_segment_enters_a_visible_item_other_than_its_ends() {
    for (name, text, sites) in fixtures() {
        let map = atlas(&parse(&text), sites.as_ref());
        for level in &map.levels {
            let items = visible(&map, level.level);
            for edge in &level.edges {
                let ends = [edge.edge.from.as_str(), edge.edge.to.as_str()];
                for pair in edge.edge.points.windows(2) {
                    let (from, to) = (pair[0], pair[1]);
                    let (lx, hx) = (from.x.min(to.x), from.x.max(to.x));
                    let (ly, hy) = (from.y.min(to.y), from.y.max(to.y));
                    for id in &items {
                        let (left, top, width, height, chain) = rect(&map, id);
                        if chain.iter().any(|up| ends.contains(&up.as_str())) {
                            continue;
                        }
                        let inside =
                            lx < left + width && hx > left && ly < top + height && hy > top;
                        assert!(
                            !inside,
                            "{name} level {}: {} to {} crosses {id}",
                            level.level, edge.edge.from, edge.edge.to
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn counts_are_conserved_at_every_level() {
    for (name, text, sites) in fixtures() {
        let map = atlas(&parse(&text), sites.as_ref());
        let total = |l: &driftwall::drawing::Level| -> usize {
            l.edges.iter().map(|e| e.edge.count).sum::<usize>() + l.internal
        };
        let last = total(map.levels.last().unwrap());
        for level in &map.levels {
            assert_eq!(total(level), last, "{name} level {}", level.level);
        }
    }
    let map = atlas(&parse(SHOP), Some(&shop_sites()));
    // Level 0: invoices to payments (2) inside features, kernel to store (3) inside shared.
    assert_eq!(map.levels[0].internal, 2 + 3);
}

#[test]
fn level_zero_of_the_own_contract_has_only_top_level_endpoints() {
    let map = atlas(&parse(OWN), None);
    let top = visible(&map, 0);
    assert!(map.levels[0].edges.len() > 3);
    for edge in &map.levels[0].edges {
        for end in [&edge.edge.from, &edge.edge.to] {
            assert!(top.contains(end), "{end} is not a top-level item");
        }
    }
    for node in map.nodes.iter().filter(|n| n.parent.is_some()) {
        assert!(
            map.levels[0]
                .edges
                .iter()
                .all(|e| e.edge.from != node.node.id && e.edge.to != node.node.id)
        );
    }
}

#[test]
fn the_last_level_draws_what_layout_draws() {
    for (name, text, sites) in fixtures() {
        let contract = parse(&text);
        let map = atlas(&contract, sites.as_ref());
        let drawing = layout(
            &contract,
            &DrawOptions {
                overlay: sites.clone(),
                ..DrawOptions::default()
            },
        );
        let last: Vec<_> = map
            .levels
            .last()
            .unwrap()
            .edges
            .iter()
            .map(|e| e.edge.clone())
            .collect();
        assert_eq!(last, drawing.edges, "{name}");
    }
}

#[test]
fn the_atlas_is_deterministic() {
    for (name, text, sites) in fixtures() {
        let contract = parse(&text);
        let one = atlas(&contract, sites.as_ref());
        let two = atlas(&contract, sites.as_ref());
        assert_eq!(one, two, "{name}");
        for level in 0..4 {
            assert_eq!(atlas_svg(&one, level), atlas_svg(&two, level), "{name}");
        }
    }
}

#[test]
fn a_three_deep_fixture_has_levels_zero_to_three() {
    let sites = overlay(&[("deep", "top", "ok", 1), ("mid", "deeper", "ok", 2)]);
    let map = atlas(&parse(NESTED), Some(&sites));
    assert_eq!(map.levels.len(), 4);
    let ends = |level: usize| -> Vec<(String, String, usize)> {
        map.levels[level]
            .edges
            .iter()
            .map(|e| (e.edge.from.clone(), e.edge.to.clone(), e.edge.count))
            .collect()
    };
    let sorted = |mut ids: Vec<String>| {
        ids.sort();
        ids
    };
    assert_eq!(sorted(visible(&map, 0)), ["a"]);
    assert_eq!(ends(0), []);
    assert_eq!(map.levels[0].internal, 3);
    assert_eq!(sorted(visible(&map, 1)), ["b", "top"]);
    assert_eq!(ends(1), [("b".to_owned(), "top".to_owned(), 1)]);
    assert_eq!(map.levels[1].internal, 2);
    assert_eq!(sorted(visible(&map, 2)), ["c", "mid", "top"]);
    assert_eq!(
        ends(2),
        [
            ("c".to_owned(), "top".to_owned(), 1),
            ("mid".to_owned(), "c".to_owned(), 2)
        ]
    );
    assert_eq!(sorted(visible(&map, 3)), ["deep", "deeper", "mid", "top"]);
    assert_eq!(map.levels[3].edges.len(), 2);
    let depth = |id: &str| map.containers.iter().find(|c| c.id == id).unwrap().depth;
    assert_eq!((depth("a"), depth("b"), depth("c")), (1, 2, 3));
    let deep = map.nodes.iter().find(|n| n.node.id == "deep").unwrap();
    assert_eq!((deep.parent.as_deref(), deep.depth), (Some("c"), 4));
}

#[test]
fn merged_edges_take_the_worst_status_and_mixed_kinds() {
    let map = atlas(&parse(SHOP), Some(&shop_sites()));
    let level = &map.levels[0];
    let find = |from: &str, to: &str| {
        level
            .edges
            .iter()
            .find(|e| e.edge.from == from && e.edge.to == to)
            .unwrap()
    };
    let entry = find("entry", "features");
    assert_eq!((entry.members, entry.edge.count), (2, 5));
    assert_eq!(entry.edge.status, "stale");
    assert_eq!(entry.edge.kind.as_deref(), Some("implemented"));
    let shared = find("features", "shared");
    assert!(shared.members >= 3);
    assert_eq!(shared.edge.kind.as_deref(), Some("mixed"));
    assert_eq!(shared.edge.status, "undeclared");
    assert_eq!(shared.edge.count, 1 + 5 + 2);
}

#[test]
fn a_tile_summarises_what_it_holds() {
    let map = atlas(&parse(SHOP), Some(&shop_sites()));
    let features = map.containers.iter().find(|c| c.id == "features").unwrap();
    assert_eq!(features.summary.nodes, 5);
    assert_eq!(features.summary.findings, 1);
    let worst = features.summary.worst_meter.as_ref().unwrap();
    assert_eq!(
        (worst.node.as_str(), worst.meter.as_str()),
        ("payments", "lines")
    );
    let shared = map.containers.iter().find(|c| c.id == "shared").unwrap();
    let worst = shared.summary.worst_meter.as_ref().unwrap();
    assert_eq!(
        (worst.node.as_str(), worst.meter.as_str()),
        ("kernel", "files")
    );
    assert_eq!(shared.summary.findings, 3);
    let billing = map.containers.iter().find(|c| c.id == "billing").unwrap();
    assert_eq!(billing.parent.as_deref(), Some("features"));
}

/// Writes every level of the own contract to `target/atlas/` for a human to look at.
#[test]
#[ignore = "writes files for a human to look at"]
fn write_the_own_contract_at_every_level() {
    let map = atlas(&parse(OWN), Some(&demo_overlay()));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/atlas");
    std::fs::create_dir_all(&dir).unwrap();
    for level in 0..map.levels.len() {
        let level = u32::try_from(level).unwrap();
        std::fs::write(
            dir.join(format!("atlas-{level}.svg")),
            atlas_svg(&map, level),
        )
        .unwrap();
    }
}
