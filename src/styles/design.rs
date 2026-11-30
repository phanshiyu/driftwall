//! The contract of a style: its roles as nodes, its arrows as edges, the matched directories as
//! `%% map` lines.

use std::collections::{BTreeMap, BTreeSet};

use crate::contract::{
    BoundaryEdge, Contract, Edge, EdgeKind, Endpoint, MapGlob, MapRule, MapTarget, NodeId,
    NodeInfo, Prefix,
};
use crate::diagram;

use super::catalogue::{Role, SHARED, Style, TESTS};

/// The line that ends the legend, before which the style is named.
const HEADER_END: &str = "flowchart LR\n";

/// One arrow of a style, between roles. `from` and `to` are role ids.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Arrow {
    /// The importing role.
    pub from: &'static str,
    /// The imported role.
    pub to: &'static str,
    /// Whether only test code may use it.
    pub test: bool,
}

impl Arrow {
    /// The arrow as lint keys a finding about it, written dotted: `ui -.-> logic`.
    #[must_use]
    pub fn planned_key(&self) -> String {
        let kind = EdgeKind::from_parts(true, false, self.test);
        format!("{} {} {}", self.from, kind.arrow(), self.to)
    }
}

/// Every arrow of `style`, sorted: its own, every production role to `shared`, and `tests` to
/// every other role.
#[must_use]
pub fn arrows(style: &Style) -> Vec<Arrow> {
    let mut found: BTreeSet<Arrow> = style
        .arrows
        .iter()
        .map(|&(from, to)| Arrow {
            from,
            to,
            test: false,
        })
        .collect();
    for role in style.roles {
        found.insert(Arrow {
            from: role.id,
            to: SHARED,
            test: false,
        });
    }
    for role in style.every_role().filter(|role| role.id != TESTS) {
        found.insert(Arrow {
            from: TESTS,
            to: role.id,
            test: true,
        });
    }
    found.into_iter().collect()
}

/// A style as a contract waiting to be written.
#[derive(Debug, Clone)]
pub struct Design {
    style: &'static Style,
    /// The `%% map` globs of each role that has files, in the order of the roles.
    globs: Vec<(&'static Role, Vec<String>)>,
    /// The node of each module of the container, sorted.
    modules: Vec<NodeId>,
}

impl Design {
    /// The design of `style` with `globs` for the roles that have files and `modules` for the
    /// nodes of its container. An unmatched role is still a node.
    #[must_use]
    pub fn new(
        style: &'static Style,
        globs: &BTreeMap<&'static str, Vec<String>>,
        modules: Vec<NodeId>,
    ) -> Self {
        let globs = style
            .every_role()
            .filter_map(|role| Some((role, globs.get(role.id).filter(|g| !g.is_empty())?.clone())))
            .collect();
        Self {
            style,
            globs,
            modules,
        }
    }

    /// The same design with the nodes of the container's modules.
    #[must_use]
    pub fn with_modules(&self, modules: Vec<NodeId>) -> Self {
        Self {
            modules,
            ..self.clone()
        }
    }

    /// The arrows this design writes: those whose ends are both drawn.
    #[must_use]
    pub fn drawn_arrows(&self) -> Vec<Arrow> {
        let drawn = |id: &str| {
            self.style
                .every_role()
                .find(|role| role.id == id)
                .is_some_and(|role| role.container.is_none() || !self.modules.is_empty())
        };
        arrows(self.style)
            .into_iter()
            .filter(|arrow| drawn(arrow.from) && drawn(arrow.to))
            .collect()
    }

    /// The contract, with the arrows whose planned key is in `solid` drawn solid and the others
    /// dotted.
    #[must_use]
    pub fn contract(&self, solid: &BTreeSet<String>) -> Contract {
        let mut contract = Contract::default();
        for role in self.style.every_role() {
            match &role.container {
                None => {
                    if let Some(id) = node_id(role.id) {
                        contract
                            .nodes
                            .insert(id, info(format!("{}: {}", role.id, role.label), None));
                    }
                }
                Some(container) => {
                    for module in &self.modules {
                        let name = module.as_str().strip_prefix(container.prefix);
                        let label = format!(
                            "{module}: the {} {}",
                            name.unwrap_or(module.as_str()),
                            container.module
                        );
                        contract
                            .nodes
                            .insert(module.clone(), info(label, Some(role.id.to_owned())));
                    }
                    if !self.modules.is_empty() {
                        contract
                            .boundary_labels
                            .insert(role.id.to_owned(), container.boundary.to_owned());
                    }
                }
            }
        }
        for arrow in self.drawn_arrows() {
            let kind =
                EdgeKind::from_parts(!solid.contains(&arrow.planned_key()), false, arrow.test);
            let (Some(from), Some(to)) = (self.endpoint(arrow.from), self.endpoint(arrow.to))
            else {
                continue;
            };
            match (from, to) {
                (Endpoint::Node(from), Endpoint::Node(to)) => {
                    contract.edges.insert(Edge { from, to }, kind);
                }
                (from, to) => contract.boundary_edges.push(BoundaryEdge {
                    from,
                    to,
                    kind,
                    line: 0,
                    template: None,
                }),
            }
        }
        for (role, globs) in &self.globs {
            let target = role.container.as_ref().map_or_else(
                || node_id(role.id).map(MapTarget::Node),
                |container| Prefix::new(container.prefix).ok().map(MapTarget::Modules),
            );
            let Some(target) = target else {
                continue;
            };
            let globs: Vec<MapGlob> = globs
                .iter()
                .filter_map(|glob| MapGlob::parse(glob).ok())
                .collect();
            // why: a module target takes exactly one directory glob, so each directory of a container gets its own line.
            let lines = if matches!(target, MapTarget::Modules(_)) {
                globs.into_iter().map(|glob| vec![glob]).collect()
            } else {
                vec![globs]
            };
            for globs in lines {
                contract.maps.push(MapRule {
                    line: 0,
                    target: target.clone(),
                    globs,
                    template: None,
                });
            }
        }
        contract
    }

    /// The end of an arrow for the role `id`: its node, or the boundary of a container.
    fn endpoint(&self, id: &str) -> Option<Endpoint> {
        let container = self
            .style
            .every_role()
            .any(|role| role.id == id && role.container.is_some());
        if container {
            Some(Endpoint::Boundary(id.to_owned()))
        } else {
            node_id(id).map(Endpoint::Node)
        }
    }

    /// The contract as text, with the style named under the legend.
    #[must_use]
    pub fn text(&self, solid: &BTreeSet<String>) -> String {
        let rendered = diagram::render(&self.contract(solid));
        let named = format!(
            "%% Style: {} (driftwall init --style {}).\n{HEADER_END}",
            self.style.title, self.style.id
        );
        rendered.replacen(HEADER_END, &named, 1)
    }
}

const fn info(label: String, boundary: Option<String>) -> NodeInfo {
    NodeInfo {
        label: Some(label),
        boundary,
        outer: Vec::new(),
    }
}

/// The node id of a catalogue role; the catalogue test holds every id valid.
fn node_id(id: &str) -> Option<NodeId> {
    NodeId::new(id).ok()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::styles::catalogue::style;

    fn design(id: &str, globs: &[(&'static str, &str)], modules: &[&str]) -> Design {
        let mut by_role: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
        for (role, glob) in globs {
            by_role.entry(role).or_default().push((*glob).to_owned());
        }
        let modules = modules.iter().map(|m| NodeId::new(m).unwrap()).collect();
        Design::new(style(id).unwrap(), &by_role, modules)
    }

    #[test]
    fn every_arrow_of_layered_is_listed_once_in_order() {
        let found: Vec<String> = arrows(style("layered").unwrap())
            .iter()
            .map(Arrow::planned_key)
            .collect();
        assert_eq!(
            found,
            [
                "data -.-> shared",
                "logic -.-> data",
                "logic -.-> shared",
                "tests -.->|test| data",
                "tests -.->|test| logic",
                "tests -.->|test| shared",
                "tests -.->|test| ui",
                "ui -.-> logic",
                "ui -.-> shared",
            ]
        );
    }

    #[test]
    fn the_text_names_the_style_and_parses_back() {
        let text = design("layered", &[("ui", "src/ui/"), ("data", "src/db/")], &[])
            .text(&BTreeSet::new());
        assert!(text.contains("%% Style: Layered (driftwall init --style layered).\nflowchart LR"));
        assert!(text.contains("%% map ui: src/ui/\n"));
        assert!(text.contains("ui -.-> logic"));
        let parsed = diagram::parse(&text).unwrap();
        assert_eq!(parsed.nodes.len(), 5);
        assert_eq!(parsed.maps.len(), 2);
    }

    #[test]
    fn a_solid_key_draws_the_arrow_solid() {
        let solid = BTreeSet::from(["ui -.-> logic".to_owned(), "tests -.->|test| ui".to_owned()]);
        let text = design("layered", &[], &[]).text(&solid);
        assert!(text.contains("ui --> logic"));
        assert!(text.contains("tests -->|test| ui"));
        assert!(text.contains("logic -.-> data"));
    }

    #[test]
    fn a_container_is_a_boundary_of_module_nodes_with_boundary_arrows() {
        let text = design(
            "feature-slices",
            &[("features", "src/features/"), ("app", "src/main.rs")],
            &["feature-auth", "feature-cart"],
        )
        .text(&BTreeSet::new());
        assert!(text.contains("subgraph features[\"Features\"]"));
        assert!(text.contains("feature-cart[\"feature-cart: the cart feature\"]"));
        assert!(text.contains("app -.-> features"));
        assert!(text.contains("features -.-> shared"));
        assert!(text.contains("tests -.->|test| features"));
        assert!(text.contains("%% map feature-*: src/features/"));
        assert_eq!(diagram::parse(&text).unwrap().nodes.len(), 5);
    }

    #[test]
    fn a_container_found_in_two_directories_has_a_map_line_for_each() {
        let text = design(
            "feature-slices",
            &[("features", "src/features/"), ("features", "src/modules/")],
            &["feature-auth", "feature-cart"],
        )
        .text(&BTreeSet::new());
        assert!(text.contains("%% map feature-*: src/features/\n"));
        assert!(text.contains("%% map feature-*: src/modules/\n"));
        assert!(diagram::parse(&text).is_ok(), "{text}");
    }

    #[test]
    fn a_container_without_modules_is_left_out_with_its_arrows() {
        let text = design("feature-slices", &[], &[]).text(&BTreeSet::new());
        assert!(!text.contains("features"));
        assert!(text.contains("app -.-> shared"));
        assert!(diagram::parse(&text).is_ok());
    }
}
