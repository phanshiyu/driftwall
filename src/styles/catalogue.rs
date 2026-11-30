//! The built-in architectures, as data. Every role, label and arrow a style writes comes from the
//! table here and nowhere else.

/// One role of a style: a node, named by the directories that hold it.
#[derive(Debug, PartialEq, Eq)]
pub struct Role {
    /// The node id.
    pub id: &'static str,
    /// What the node is, the text after `<id>: ` in its label.
    pub label: &'static str,
    /// The directory names that identify the role, normalised (see `matching::normalise`).
    pub aliases: &'static [&'static str],
    /// For a container role: the prefix of the node of each module of a matched directory, and
    /// the label of the boundary that holds them. `None` for a role that is one node.
    pub container: Option<Container>,
}

/// What makes a role a container of modules instead of one node.
#[derive(Debug, PartialEq, Eq)]
pub struct Container {
    /// The prefix of the node id of each module, as `%% map <prefix>*: <dir>/` derives it.
    pub prefix: &'static str,
    /// What a module is, in the label of its node.
    pub module: &'static str,
    /// The label of the boundary that holds the module nodes.
    pub boundary: &'static str,
}

/// One architecture.
#[derive(Debug, PartialEq, Eq)]
pub struct Style {
    /// The id `driftwall init --style` takes.
    pub id: &'static str,
    /// The name of the style.
    pub title: &'static str,
    /// What the style says, in one line.
    pub summary: &'static str,
    /// The roles of the style, then [`COMMON`] ones follow.
    pub roles: &'static [Role],
    /// The arrows between roles, as (from, to). The arrows to `shared` and from `tests` are
    /// implied by the roles and are not listed.
    pub arrows: &'static [(&'static str, &'static str)],
}

impl Style {
    /// Every role of the style: its own, then the common ones.
    pub fn every_role(&self) -> impl Iterator<Item = &'static Role> + use<> {
        self.roles.iter().chain(COMMON.iter())
    }
}

/// The id of the role every other production role may depend on.
pub const SHARED: &str = "shared";
/// The id of the role that may depend on every other role, from test code.
pub const TESTS: &str = "tests";

/// The two roles every style has.
pub static COMMON: [Role; 2] = [
    Role {
        id: SHARED,
        label: "code every role may use",
        aliases: &[
            "shared", "common", "lib", "libs", "util", "utils", "helper", "helpers", "type",
            "types",
        ],
        container: None,
    },
    Role {
        id: TESTS,
        label: "tests of the other roles",
        aliases: &["test", "tests", "spec", "specs", "e2e", "testing"],
        container: None,
    },
];

/// The built-in architectures, in the order they are offered.
pub static STYLES: [Style; 4] = [
    Style {
        id: "layered",
        title: "Layered",
        summary: "UI on top of logic on top of data",
        roles: &[
            Role {
                id: "ui",
                label: "screens, routes and handlers",
                aliases: &[
                    "ui",
                    "view",
                    "views",
                    "page",
                    "pages",
                    "screen",
                    "screens",
                    "route",
                    "routes",
                    "controller",
                    "controllers",
                    "handler",
                    "handlers",
                    "component",
                    "components",
                    "presentation",
                    "cli",
                    "web",
                ],
                container: None,
            },
            Role {
                id: "logic",
                label: "business rules and services",
                aliases: &[
                    "logic",
                    "service",
                    "services",
                    "usecase",
                    "usecases",
                    "business",
                    "domain",
                    "core",
                    "application",
                ],
                container: None,
            },
            Role {
                id: "data",
                label: "storage and data access",
                aliases: &[
                    "data",
                    "db",
                    "database",
                    "repository",
                    "repositories",
                    "repo",
                    "repos",
                    "store",
                    "stores",
                    "persistence",
                    "dal",
                    "dao",
                ],
                container: None,
            },
        ],
        arrows: &[("ui", "logic"), ("logic", "data")],
    },
    Style {
        id: "hexagonal",
        title: "Hexagonal",
        summary: "a domain core, ports it defines, adapters at the edge",
        roles: &[
            Role {
                id: "domain",
                label: "the domain core",
                aliases: &["domain", "core", "model", "models", "entity", "entities"],
                container: None,
            },
            Role {
                id: "ports",
                label: "the interfaces the core defines",
                aliases: &["port", "ports"],
                container: None,
            },
            Role {
                id: "application",
                label: "use cases that drive the core",
                aliases: &[
                    "application",
                    "app",
                    "usecase",
                    "usecases",
                    "service",
                    "services",
                ],
                container: None,
            },
            Role {
                id: "adapters",
                label: "code at the edge: web, storage and tools",
                aliases: &[
                    "adapter",
                    "adapters",
                    "infrastructure",
                    "infra",
                    "persistence",
                    "db",
                    "database",
                    "http",
                    "api",
                    "web",
                    "cli",
                    "controller",
                    "controllers",
                    "handler",
                    "handlers",
                    "repository",
                    "repositories",
                    "gateway",
                    "gateways",
                ],
                container: None,
            },
        ],
        arrows: &[
            ("adapters", "application"),
            ("adapters", "ports"),
            ("adapters", "domain"),
            ("application", "ports"),
            ("application", "domain"),
            ("ports", "domain"),
        ],
    },
    Style {
        id: "clean",
        title: "Clean",
        summary: "dependencies point inward: frameworks, interfaces, use cases, entities",
        roles: &[
            Role {
                id: "entities",
                label: "enterprise rules",
                aliases: &["entity", "entities", "domain", "model", "models", "core"],
                container: None,
            },
            Role {
                id: "usecases",
                label: "application rules",
                aliases: &[
                    "usecase",
                    "usecases",
                    "interactor",
                    "interactors",
                    "application",
                    "service",
                    "services",
                ],
                container: None,
            },
            Role {
                id: "interfaces",
                label: "adapters between the use cases and the outside",
                aliases: &[
                    "interface",
                    "interfaces",
                    "interfaceadapters",
                    "adapter",
                    "adapters",
                    "controller",
                    "controllers",
                    "presenter",
                    "presenters",
                    "gateway",
                    "gateways",
                    "handler",
                    "handlers",
                ],
                container: None,
            },
            Role {
                id: "frameworks",
                label: "frameworks and drivers",
                aliases: &[
                    "framework",
                    "frameworks",
                    "infrastructure",
                    "infra",
                    "driver",
                    "drivers",
                    "db",
                    "database",
                    "web",
                    "ui",
                    "cli",
                    "http",
                    "api",
                ],
                container: None,
            },
        ],
        arrows: &[
            ("frameworks", "interfaces"),
            ("interfaces", "usecases"),
            ("usecases", "entities"),
        ],
    },
    Style {
        id: "feature-slices",
        title: "Feature slices",
        summary: "self-contained features that share only common code",
        roles: &[
            Role {
                id: "app",
                label: "startup and wiring",
                aliases: &["app", "main", "cmd", "bin", "entry", "pages", "routes"],
                container: None,
            },
            Role {
                id: "features",
                label: "self-contained features",
                aliases: &[
                    "feature", "features", "module", "modules", "slice", "slices",
                ],
                container: Some(Container {
                    prefix: "feature-",
                    module: "feature",
                    boundary: "Features",
                }),
            },
        ],
        arrows: &[("app", "features")],
    },
];

/// The style called `id`.
#[must_use]
pub fn style(id: &str) -> Option<&'static Style> {
    STYLES.iter().find(|style| style.id == id)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::styles::matching::normalise;

    #[test]
    fn an_alias_belongs_to_one_role_of_a_style() {
        for style in &STYLES {
            let mut owner: BTreeMap<&str, &str> = BTreeMap::new();
            for role in style.every_role() {
                for alias in role.aliases {
                    let earlier = owner.insert(alias, role.id);
                    assert_eq!(earlier, None, "{}: `{alias}` in two roles", style.id);
                }
            }
        }
    }

    #[test]
    fn aliases_are_written_normalised() {
        for style in &STYLES {
            for role in style.every_role() {
                for alias in role.aliases {
                    assert_eq!(&normalise(alias), alias, "{}: {}", style.id, role.id);
                }
            }
        }
    }

    #[test]
    fn the_arrows_name_roles_of_their_style() {
        for style in &STYLES {
            let ids: Vec<&str> = style.every_role().map(|role| role.id).collect();
            for (from, to) in style.arrows {
                assert!(ids.contains(from) && ids.contains(to), "{}", style.id);
            }
            let mut unique = ids.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(unique.len(), ids.len(), "{}: a role id twice", style.id);
        }
    }

    #[test]
    fn every_id_is_a_node_id_and_a_label_mermaid_can_draw() {
        for style in &STYLES {
            assert_eq!(super::style(style.id), Some(style));
            for role in style.every_role() {
                assert!(crate::contract::NodeId::new(role.id).is_ok(), "{}", role.id);
                assert!(!role.label.contains(['(', ')', '[', ']', '"', '{', '}']));
            }
        }
    }
}
