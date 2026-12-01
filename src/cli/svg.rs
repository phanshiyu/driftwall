//! `driftwall render --format svg`: driftwall's own drawing of the contract, with what the code
//! says drawn on top when `--built` is given.

use std::collections::{BTreeMap, BTreeSet};

use crate::views::overview_of;
use anyhow::{Result, bail};
use driftwall::contract::{Contract, Edge};
use driftwall::drawing::{self, DrawOptions, EdgeOverlay, Meter, NodeOverlay, Overlay};
use driftwall::lint::{self, LintOptions, Observation};
use driftwall::results::{EdgeStatus, Overview};

use crate::args::RenderArgs;
use crate::commands::Run;
use crate::outcome::Outcome;

/// Prints the SVG of the contract at `args.path`.
///
/// # Errors
/// `--focus`, `--update` or `--check` with the SVG, an unreadable or invalid contract, or a failed
/// scan with `--built`.
pub fn run(args: &RenderArgs, options: &LintOptions) -> Result<Run> {
    for (flag, given) in [
        ("--focus", args.focus.is_some()),
        ("--update", args.update.is_some()),
        ("--check", args.check.is_some()),
    ] {
        if given {
            bail!("{flag} is for the Mermaid picture and does not go with --format svg");
        }
    }
    let (mut contract, overlay) = if args.built {
        let observation = lint::observe(&args.path, options)?;
        let overlay = overlay(&observation);
        (observation.contract, Some(overlay))
    } else {
        (lint::read_contract(&args.path, &options.contract)?, None)
    };
    if args.short_labels {
        shorten(&mut contract);
    }
    let collapsed = args
        .depth
        .map(|depth| at_depth(&contract, depth))
        .unwrap_or_default();
    let drawn = drawing::layout(&contract, &DrawOptions { collapsed, overlay });
    Ok(Run {
        stdout: drawing::svg(&drawn),
        outcome: Outcome::Clean,
    })
}

/// Cuts every node and boundary label to the text before its first `:`, trimmed, as the Mermaid
/// picture's `--short-labels` does. A label with nothing left is dropped, so the id stands in.
fn shorten(contract: &mut Contract) {
    let cut = |label: &str| {
        let short = label.split_once(':').map_or(label, |(head, _)| head).trim();
        (!short.is_empty()).then(|| short.to_owned())
    };
    for info in contract.nodes.values_mut() {
        info.label = info.label.as_deref().and_then(cut);
    }
    contract.boundary_labels = std::mem::take(&mut contract.boundary_labels)
        .into_iter()
        .filter_map(|(id, label)| cut(&label).map(|short| (id, short)))
        .collect();
}

/// Every boundary at `depth`, the top level being 1.
fn at_depth(contract: &Contract, depth: u32) -> BTreeSet<String> {
    let at = usize::try_from(depth)
        .unwrap_or(usize::MAX)
        .saturating_sub(1);
    contract
        .nodes
        .values()
        .filter_map(|info| info.boundaries().nth(at).map(str::to_owned))
        .collect()
}

/// What the scan says: edge status and sites, budgets, finding counts.
pub fn overlay(observation: &Observation) -> Overlay {
    let overview = overview_of(observation);
    Overlay {
        edges: edges(&observation.contract, &overview),
        nodes: nodes(observation, &overview),
    }
}

/// Every edge of the overview by its ends, and each boundary edge with the sites of the pairs it
/// covers.
fn edges(contract: &Contract, overview: &Overview) -> BTreeMap<(String, String), EdgeOverlay> {
    let mut found = BTreeMap::new();
    for edge in &overview.edges {
        found.insert(
            (edge.from.to_string(), edge.to.to_string()),
            EdgeOverlay {
                status: status_name(edge.status).to_owned(),
                count: edge.realised,
            },
        );
    }
    for summary in &overview.boundary_edges {
        let sites = contract
            .boundary_edges
            .iter()
            .filter(|declared| declared.from == summary.from && declared.to == summary.to)
            .map(|declared| {
                overview
                    .edges
                    .iter()
                    .filter(|seen| {
                        let pair = Edge {
                            from: seen.from.clone(),
                            to: seen.to.clone(),
                        };
                        declared.covers(&contract.nodes, &pair)
                    })
                    .map(|seen| seen.realised)
                    .sum::<usize>()
            })
            .max()
            .unwrap_or(0);
        found.insert(
            (summary.from.to_string(), summary.to.to_string()),
            EdgeOverlay {
                status: status_name(summary.status).to_owned(),
                count: sites,
            },
        );
    }
    found
}

/// Budgets, files and finding counts by node. A finding belongs to the node that owns its file.
fn nodes(observation: &Observation, overview: &Overview) -> BTreeMap<String, NodeOverlay> {
    let mut findings: BTreeMap<String, usize> = BTreeMap::new();
    for violation in &observation.report.violations {
        let owner = violation
            .at
            .as_ref()
            .and_then(|at| observation.ownership.owners.get(&at.file));
        if let Some(owner) = owner {
            *findings.entry(owner.to_string()).or_default() += 1;
        }
    }
    overview
        .nodes
        .iter()
        .map(|node| {
            let budget = node.budget.unwrap_or_default();
            let meters = [
                ("fan-out", budget.fan_out),
                ("files", budget.files),
                ("lines", budget.lines),
                ("interface", budget.interface),
            ]
            .into_iter()
            .filter_map(|(name, measure)| {
                measure.map(|measure| Meter {
                    name: name.to_owned(),
                    actual: measure.actual,
                    limit: measure.limit,
                })
            })
            .collect();
            let id = node.id.to_string();
            let overlay = NodeOverlay {
                meters,
                findings: findings.get(&id).copied().unwrap_or(0),
                files: node.files,
            };
            (id, overlay)
        })
        .collect()
}

/// The name of a status in the brief JSON.
const fn status_name(status: EdgeStatus) -> &'static str {
    match status {
        EdgeStatus::Ok => "ok",
        EdgeStatus::Open => "open",
        EdgeStatus::Undeclared => "undeclared",
        EdgeStatus::Denied => "denied",
        EdgeStatus::Stale => "stale",
        EdgeStatus::Planned => "planned",
        EdgeStatus::PlannedRealized => "planned-realized",
        EdgeStatus::TestOnly => "test-only",
    }
}
