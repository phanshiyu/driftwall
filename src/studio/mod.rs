//! `driftwall studio`: a local editor for the contract, and a review mode in which an agent asks
//! the user to confirm a change. See "Studio" in `docs/DESIGN.md`.
//!
//! The server binds 127.0.0.1 only and writes one file, the contract. Rendering to the JSON the
//! commands print belongs to `report`, which sits above this module, so the entry point passes it
//! in as [`Renderers`].

mod api;
mod assets;
mod disk;
mod http;
mod launch;
mod review;
mod session;
mod stamp;
mod token;
mod wire;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use thiserror::Error;

use crate::contract::Contract;
use crate::diagram::{self, DiagramError};
use crate::drawing::Overlay;
use crate::lint::{LintError, Observation};
use crate::results::ContractDiff;

use review::{Focus, Review};
use session::Session;

/// How a studio is started.
#[derive(Debug, Clone)]
pub struct Options {
    /// The repository root.
    pub root: PathBuf,
    /// The contract file, relative to the root.
    pub contract: PathBuf,
    /// The port to listen on; 0 lets the system choose.
    pub port: u16,
    /// Whether to open the browser.
    pub open_browser: bool,
    /// Review mode: the proposed contract text.
    pub proposal: Option<String>,
    /// Review mode: why it is proposed.
    pub message: Option<String>,
    /// Review mode: a node `ID` or an edge `A->B` to look at first.
    pub focus: Option<String>,
    /// Review mode: seconds to wait for a decision.
    pub timeout_secs: u64,
    /// Called with each line the studio announces for the user, such as the URL.
    pub announce: fn(&str),
}

/// What the studio asks the entry point to render, so the studio shows what the commands print.
#[derive(Debug, Clone, Copy)]
pub struct Renderers {
    /// `lint --format json` for an observation.
    pub lint: fn(&Observation) -> Result<String, String>,
    /// `brief --format json` for an observation.
    pub brief: fn(&Observation) -> Result<String, String>,
    /// `diff --format json` for a contract diff.
    pub diff: fn(&ContractDiff) -> Result<String, String>,
    /// `neighbors <id> --format json` for an observation; `None` for an id the contract lacks.
    pub node: fn(&Observation, &str) -> Option<Result<String, String>>,
    /// What the drawing shows on top of the contract for an observation.
    pub overlay: fn(&Observation) -> Overlay,
}

/// How a run ended: what to print and whether the decision was to accept.
#[derive(Debug)]
pub struct Finished {
    /// The line for stdout.
    pub stdout: String,
    /// Whether the exit code is 0.
    pub success: bool,
}

/// Everything that stops the studio from running.
#[derive(Debug, Error)]
pub enum StudioError {
    /// The contract file cannot be read.
    #[error("cannot read the contract {}", path.display())]
    Read {
        /// The contract file.
        path: std::path::PathBuf,
        /// Why it cannot be read.
        #[source]
        source: std::io::Error,
    },
    /// The contract on disk does not scan.
    #[error(transparent)]
    Contract(#[from] LintError),
    /// The proposal does not parse.
    #[error("the proposal does not parse")]
    Proposal(#[source] DiagramError),
    /// The text to show does not scan.
    #[error("{0}")]
    Scan(String),
    /// `--focus` is neither `ID` nor `A->B`.
    #[error("`{0}` is not a node id or `A->B`")]
    Focus(String),
    /// `--focus` names a node, boundary or edge that neither the proposal nor the contract has.
    #[error("`{0}` is not in the proposal or the contract")]
    FocusMissing(String),
    /// There is no randomness for a token.
    #[error("cannot make a token")]
    Token(#[source] getrandom::Error),
    /// The port cannot be bound.
    #[error("cannot listen on 127.0.0.1")]
    Bind(#[source] Box<dyn std::error::Error + Send + Sync>),
    /// The listener failed while running.
    #[error("the listener failed")]
    Serve(#[source] std::io::Error),
}

/// Runs the studio. In review mode it ends with the decision; otherwise it serves until the
/// process is stopped.
///
/// # Errors
/// An unreadable or invalid contract or proposal, a bad `--focus`, a port that cannot be bound, or
/// a listener failure.
pub fn run(options: &Options, renderers: &Renderers) -> Result<Finished, StudioError> {
    let path = options.root.join(&options.contract);
    let unreadable = |source| StudioError::Read {
        path: options.contract.clone(),
        source,
    };
    let original = disk::read(&path).map_err(unreadable)?;
    let review = if let Some(text) = &options.proposal {
        Some(start_review(options, text, original)?)
    } else {
        // why: the read that found nothing is repeated for its own message, `No such file or
        // why: directory (os error 2)`, which every other command prints, not the bare kind's.
        let text = original.ok_or_else(|| {
            unreadable(
                std::fs::read_to_string(&path)
                    .err()
                    .unwrap_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound)),
            )
        })?;
        crate::lint::parse_contract(&text, &options.contract)?;
        None
    };
    let deadline = review
        .as_ref()
        .and_then(|_| deadline_after(Instant::now(), options.timeout_secs));
    let token = token::generate().map_err(StudioError::Token)?;
    let server = wire::Server::bind(options.port, http::MAX_BODY, http::MAX_DRAIN)
        .map_err(|error| StudioError::Bind(Box::new(error)))?;
    let port = server.port();
    // why: the first scan takes seconds; the URL is out first, and early requests wait in the socket.
    let url = format!("http://127.0.0.1:{port}/#t={token}");
    (options.announce)(&banner(options, &url));
    if options.open_browser {
        launch::open(&url);
    }
    let stamp = stamp::Stamp::start(options.root.clone(), options.contract.clone());
    let (root, contract, renderers) = (options.root.clone(), options.contract.clone(), *renderers);
    let (sender, ready) = std::sync::mpsc::channel();
    // why: the first scan can take half a minute on a big repo; the page and its files answer meanwhile.
    std::thread::spawn(move || {
        sender
            .send(Session::open(root, contract, renderers, review, stamp))
            .unwrap_or_default();
    });
    http::serve(&server, port, &token, &ready, deadline)
}

/// When a review times out: `secs` after `now`; `None` when that is past what a clock can hold,
/// which is a wait with no end, not a crash.
fn deadline_after(now: Instant, secs: u64) -> Option<Instant> {
    now.checked_add(Duration::from_secs(secs))
}

/// What the user reads at start: the URL first, the line scripts look for, then the details.
fn banner(options: &Options, url: &str) -> String {
    let stop = if options.proposal.is_some() {
        format!(
            "accept or reject in the browser, or Ctrl-C; no decision in {} s counts as a timeout",
            options.timeout_secs
        )
    } else {
        "Ctrl-C".to_owned()
    };
    format!(
        "studio: {url}\n  contract  {}\n  stop      {stop}\n  The page opens while the first scan runs.\n",
        options.contract.display()
    )
}

fn start_review(
    options: &Options,
    text: &str,
    original: Option<String>,
) -> Result<Review, StudioError> {
    let proposed = diagram::parse(text).map_err(StudioError::Proposal)?;
    let before = original
        .as_deref()
        .map(|before| crate::lint::parse_contract(before, &options.contract))
        .transpose()?;
    let focus = options.focus.as_deref().map(Focus::parse).transpose()?;
    if let (Some(focus), Some(text)) = (&focus, &options.focus)
        && !names(&proposed, focus)
        && !before.as_ref().is_some_and(|before| names(before, focus))
    {
        return Err(StudioError::FocusMissing(text.clone()));
    }
    Ok(Review {
        message: options.message.clone(),
        focus,
        original,
        initial: text.to_owned(),
        proposal: text.to_owned(),
    })
}

/// Whether `contract` has the node, boundary or edge `focus` names.
fn names(contract: &Contract, focus: &Focus) -> bool {
    let is_boundary = |id: &str| {
        contract.boundary_labels.contains_key(id)
            || contract.nodes.values().any(|info| info.within(id))
            || contract
                .boundary_edges
                .iter()
                .any(|edge| edge.from.as_str() == id || edge.to.as_str() == id)
    };
    match focus {
        Focus::Node(id) => contract.nodes.keys().any(|node| node.as_str() == id) || is_boundary(id),
        Focus::Edge(from, to) => {
            contract
                .edges
                .keys()
                .any(|edge| edge.from.as_str() == from && edge.to.as_str() == to)
                || contract
                    .boundary_edges
                    .iter()
                    .any(|edge| edge.from.as_str() == from && edge.to.as_str() == to)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timeout_too_long_for_the_clock_is_no_deadline() {
        let now = Instant::now();
        assert_eq!(deadline_after(now, 60), Some(now + Duration::from_secs(60)));
        assert_eq!(deadline_after(now, u64::MAX), None);
    }
}
