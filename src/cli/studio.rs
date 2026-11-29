//! `driftwall studio`: the local editor and its review mode.

use std::fs;
use std::io::{self, Read};

use anyhow::{Context, Result};
use driftwall::contract::DEFAULT_CONTRACT;
use driftwall::lint::Observation;
use driftwall::report;
use driftwall::results::ContractDiff;
use driftwall::studio::{self, Options, Renderers};

use crate::args::StudioArgs;
use crate::commands::{Run, require_directory};
use crate::outcome::Outcome;
use crate::{output, svg, views};

/// Runs the studio of `args.path`. In review mode it returns with the decision.
///
/// # Errors
/// A root that is not a directory, an unreadable proposal, or any failure of the studio.
pub fn run(args: &StudioArgs) -> Result<Run> {
    require_directory(&args.path)?;
    let options = Options {
        root: args.path.clone(),
        contract: args
            .contract
            .clone()
            .unwrap_or_else(|| DEFAULT_CONTRACT.into()),
        port: args.port,
        open_browser: !args.no_open,
        proposal: args.propose.as_deref().map(read_proposal).transpose()?,
        message: args.message.clone(),
        focus: args.focus.clone(),
        timeout_secs: args.timeout,
        announce: output::stderr,
    };
    let renderers = Renderers {
        lint: lint_json,
        brief: brief_json,
        diff: diff_json,
        overlay: svg::overlay,
        node: views::node_json,
    };
    let finished = studio::run(&options, &renderers)?;
    Ok(Run {
        stdout: finished.stdout,
        outcome: if finished.success {
            Outcome::Clean
        } else {
            Outcome::Findings
        },
    })
}

/// The proposal in `FILE`, or on stdin for `-`.
fn read_proposal(from: &str) -> Result<String> {
    if from == "-" {
        let mut text = String::new();
        io::stdin()
            .read_to_string(&mut text)
            .context("cannot read the proposal from stdin")?;
        Ok(text)
    } else {
        fs::read_to_string(from).with_context(|| format!("cannot read the proposal {from}"))
    }
}

fn lint_json(observation: &Observation) -> Result<String, String> {
    report::render_json(&observation.report, &observation.blind_spots.summary())
        .map_err(|error| error.to_string())
}

fn brief_json(observation: &Observation) -> Result<String, String> {
    report::render_overview_json(&views::overview_of(observation))
        .map_err(|error| error.to_string())
}

fn diff_json(diff: &ContractDiff) -> Result<String, String> {
    report::render_diff_json(diff).map_err(|error| error.to_string())
}
