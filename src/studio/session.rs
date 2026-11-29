//! What the studio holds for one run: the contract text, the last state computed from it, and the
//! review under way.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::contract::Contract;
use crate::diagram::{self, EditOp};
use crate::drawing::{self, DrawOptions, Drawing, Overlay};
use crate::lint::{self, LintOptions, Observation};

use super::review::Review;
use super::stamp::Stamp;
use super::token::{fnv, hex};
use super::{Renderers, disk};

/// Hex digits of a version that come from the contract text.
const CONTRACT_DIGITS: usize = 16;

/// The parts of a state that come from a scan of one contract text.
#[derive(Debug, Clone)]
struct Computed {
    contract: Contract,
    overlay: Overlay,
    outline: Value,
    lint: Value,
    brief: Value,
    observation: Observation,
}

/// Why the current text has no state of its own.
#[derive(Debug, Clone)]
enum Problem {
    /// The text does not parse.
    Parse { line: u32, message: String },
    /// The text parses and the scan fails.
    Scan(String),
}

/// The findings of the contract on disk, kept while a review is under way.
#[derive(Debug)]
struct Baseline {
    /// Hash of the text the findings are from; `None` when there was no file.
    of: Option<u64>,
    findings: Option<Value>,
}

#[derive(Debug)]
struct Cached {
    version: String,
    state: Value,
}

/// What an edit came to.
#[derive(Debug)]
pub enum Edited {
    /// Applied; the state after it.
    Done(Value),
    /// The base is not the current contract; the current state.
    Stale(Value),
    /// An op was refused or the shape was wrong; nothing changed.
    Refused {
        /// Why.
        error: String,
        /// The op, when one is to blame.
        index: Option<usize>,
    },
    /// The studio could not do it.
    Failed(String),
}

/// What an accept or reject came to.
#[derive(Debug)]
pub enum Decided {
    /// Done: the line to print.
    Line(String),
    /// The base is not the current proposal, or the file changed: the state to look at.
    Conflict(Value),
    /// There is no review.
    NoReview,
    /// The studio could not do it.
    Failed(String),
}

/// The state of one run.
#[derive(Debug)]
pub struct Session {
    root: PathBuf,
    contract: PathBuf,
    options: LintOptions,
    renderers: Renderers,
    review: Option<Review>,
    collapsed: BTreeSet<String>,
    good: Option<Computed>,
    problem: Option<Problem>,
    cache: Option<Cached>,
    baseline: Option<Baseline>,
    nodes: BTreeMap<String, Option<Value>>,
    stamp: Stamp,
}

impl Session {
    /// A session over the contract at `contract` under `root`. With a `review`, its proposal is the
    /// text and the file is left alone until it is accepted.
    ///
    /// # Errors
    /// The contract text, or the proposal, does not scan.
    pub fn open(
        root: PathBuf,
        contract: PathBuf,
        renderers: Renderers,
        review: Option<Review>,
        stamp: Stamp,
    ) -> Result<Self, String> {
        let options = LintOptions {
            contract: contract.clone(),
        };
        let mut session = Self {
            root,
            contract,
            options,
            renderers,
            review,
            collapsed: BTreeSet::new(),
            good: None,
            problem: None,
            cache: None,
            baseline: None,
            nodes: BTreeMap::new(),
            stamp,
        };
        // why: the first state is built here and kept, so the first request does not scan again.
        let built = session.state();
        match (&session.good, &session.problem) {
            (Some(_), _) => built.map(|_| session),
            (None, Some(Problem::Parse { line, message })) => {
                Err(format!("line {line}: {message}"))
            }
            (None, Some(Problem::Scan(message))) => Err(message.clone()),
            (None, None) => Err("nothing to show".to_owned()),
        }
    }

    /// The review, when there is one.
    pub const fn review(&self) -> Option<&Review> {
        self.review.as_ref()
    }

    fn path(&self) -> PathBuf {
        self.root.join(&self.contract)
    }

    fn on_disk(&self) -> Result<Option<String>, String> {
        disk::read(&self.path()).map_err(|error| format!("cannot read the contract: {error}"))
    }

    /// The text being edited: the proposal, or the file.
    fn text(&self) -> Result<String, String> {
        match &self.review {
            Some(review) => Ok(review.proposal.clone()),
            None => self
                .on_disk()?
                .ok_or_else(|| "the contract file is gone".to_owned()),
        }
    }

    /// The version of `text`: 16 hex digits of the contract, 16 of the code and, in a review, the
    /// file on disk.
    fn version_of(&self, text: &str) -> Result<String, String> {
        let contract = fnv(&[text.as_bytes()]);
        let outside = match &self.review {
            Some(_) => fnv(&[self.on_disk()?.unwrap_or_default().as_bytes()]),
            None => 0,
        };
        let code = fnv(&[&self.stamp.get().to_le_bytes(), &outside.to_le_bytes()]);
        Ok(hex(&[contract.to_be_bytes(), code.to_be_bytes()].concat()))
    }

    /// The current version.
    ///
    /// # Errors
    /// The contract cannot be read.
    pub fn version(&self) -> Result<String, String> {
        self.version_of(&self.text()?)
    }

    fn same_contract(base: &str, version: &str) -> bool {
        base.get(..CONTRACT_DIGITS) == version.get(..CONTRACT_DIGITS) && !base.is_empty()
    }

    /// Scans `text`, keeping it as the state when it scans. In a review the baseline is linted
    /// alongside, and with `resync` the code stamp is measured again against the contract just
    /// written, so that write does not look like a change of the code.
    fn refresh(&mut self, text: &str, resync: bool) -> Result<(), String> {
        let (computed, baseline) = std::thread::scope(|scope| {
            let stamp = &self.stamp;
            let measuring = scope.spawn(move || {
                if resync {
                    stamp.remeasure();
                }
            });
            let this = &*self;
            let baseline = scope.spawn(move || this.baseline_now());
            let computed = this.compute(text);
            measuring
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            let baseline = baseline
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            (computed, baseline)
        });
        match computed {
            Ok(computed) => {
                self.good = Some(computed);
                self.nodes.clear();
                self.problem = None;
            }
            Err(problem) => self.problem = Some(problem),
        }
        if let Some(baseline) = baseline? {
            self.baseline = Some(baseline);
        }
        Ok(())
    }

    fn compute(&self, text: &str) -> Result<Computed, Problem> {
        let outline = diagram::outline(text).map_err(|error| Problem::Parse {
            line: error.line().unwrap_or(0),
            message: error.to_string(),
        })?;
        let scan = |message: String| Problem::Scan(message);
        let observation = lint::observe_source(&self.root, &self.options, text)
            .map_err(|error| scan(chain(&error)))?;
        let json = |result: Result<String, String>| {
            result
                .and_then(|text| serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()))
                .map_err(scan)
        };
        Ok(Computed {
            lint: json((self.renderers.lint)(&observation))?,
            brief: json((self.renderers.brief)(&observation))?,
            outline: serde_json::to_value(outline).map_err(|error| scan(error.to_string()))?,
            overlay: (self.renderers.overlay)(&observation),
            contract: observation.contract.clone(),
            observation,
        })
    }

    /// The drawing of the last text that scanned.
    ///
    /// # Errors
    /// Nothing has scanned yet.
    pub fn drawing(&self) -> Result<Drawing, String> {
        let good = self.good.as_ref().ok_or("nothing has scanned")?;
        let options = DrawOptions {
            collapsed: self.collapsed.clone(),
            overlay: Some(good.overlay.clone()),
        };
        Ok(drawing::layout(&good.contract, &options))
    }

    /// What `neighbors <id> --format json` prints, as of the state now; `None` for an unknown id.
    ///
    /// # Errors
    /// The state cannot be built or the view cannot be rendered.
    pub fn node(&mut self, id: &str) -> Result<Option<Value>, String> {
        self.state()?;
        if let Some(found) = self.nodes.get(id) {
            return Ok(found.clone());
        }
        let good = self.good.as_ref().ok_or("nothing has scanned")?;
        let found = match (self.renderers.node)(&good.observation, id) {
            Some(text) => {
                Some(serde_json::from_str::<Value>(&text?).map_err(|error| error.to_string())?)
            }
            None => None,
        };
        self.nodes.insert(id.to_owned(), found.clone());
        Ok(found)
    }

    /// Remembers the boundaries drawn as one box.
    pub fn collapse(&mut self, ids: BTreeSet<String>) {
        self.collapsed = ids;
        self.cache = None;
    }

    /// The whole state, computed once per version.
    ///
    /// # Errors
    /// The contract cannot be read or the state cannot be built.
    pub fn state(&mut self) -> Result<Value, String> {
        self.state_after(false)
    }

    fn state_after(&mut self, resync: bool) -> Result<Value, String> {
        let text = self.text()?;
        let version = self.version_of(&text)?;
        if let Some(cached) = &self.cache
            && cached.version == version
        {
            return Ok(cached.state.clone());
        }
        self.refresh(&text, resync)?;
        // why: the stamp may have landed during the scan; the version kept is the one the page will poll.
        self.stamp.settle();
        let version = self.version_of(&text)?;
        let state = self.build(&text, &version)?;
        self.cache = Some(Cached {
            version,
            state: state.clone(),
        });
        Ok(state)
    }

    /// The baseline when the contract on disk is not the text the one held is from; `None` when
    /// it is current or there is no review.
    fn baseline_now(&self) -> Result<Option<Baseline>, String> {
        if self.review.is_none() {
            return Ok(None);
        }
        let on_disk = self.on_disk()?;
        let of = on_disk.as_deref().map(|text| fnv(&[text.as_bytes()]));
        if self.baseline.as_ref().is_some_and(|known| known.of == of) {
            return Ok(None);
        }
        let findings = on_disk.and_then(|text| {
            lint::observe_source(&self.root, &self.options, &text)
                .ok()
                .map(|observation| findings(&observation))
        });
        Ok(Some(Baseline { of, findings }))
    }

    fn build(&self, text: &str, version: &str) -> Result<Value, String> {
        let good = self.good.as_ref().ok_or("nothing has scanned")?;
        let (drawing, atlas) = std::thread::scope(|scope| {
            let atlas = scope.spawn(|| {
                serde_json::to_value(drawing::atlas(&good.contract, Some(&good.overlay)))
                    .map_err(|error| error.to_string())
            });
            let drawing =
                serde_json::to_value(self.drawing()?).map_err(|error| error.to_string())?;
            let atlas = atlas
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
            Ok::<_, String>((drawing, atlas))
        })?;
        let (parse_error, scan_error) = match &self.problem {
            Some(Problem::Parse { line, message }) => {
                (json!({ "line": line, "message": message }), Value::Null)
            }
            Some(Problem::Scan(message)) => (Value::Null, json!(message)),
            None => (Value::Null, Value::Null),
        };
        let review = match &self.review {
            Some(review) => {
                let mut value = review.json(self.on_disk()?.as_deref(), self.renderers.diff)?;
                if let Value::Object(fields) = &mut value {
                    fields.insert(
                        "baseline".to_owned(),
                        self.baseline
                            .as_ref()
                            .and_then(|known| known.findings.clone())
                            .unwrap_or(Value::Null),
                    );
                    fields.insert("proposed".to_owned(), findings(&good.observation));
                }
                value
            }
            None => Value::Null,
        };
        Ok(json!({
            "version": version,
            "contract_path": self.contract.display().to_string(),
            "source": text,
            "outline": good.outline,
            "lint": good.lint,
            "brief": good.brief,
            "drawing": drawing,
            "atlas": atlas,
            "parse_error": parse_error,
            "scan_error": scan_error,
            "stale": self.problem.is_some(),
            "review": review,
        }))
    }

    /// Applies `ops` to the text if `base` is the current contract.
    pub fn edit(&mut self, base: &str, ops: &[Value]) -> Edited {
        let outcome = self.try_edit(base, ops);
        outcome.unwrap_or_else(Edited::Failed)
    }

    fn try_edit(&mut self, base: &str, raw: &[Value]) -> Result<Edited, String> {
        let text = self.text()?;
        if !Self::same_contract(base, &self.version_of(&text)?) {
            return Ok(Edited::Stale(self.state()?));
        }
        let mut ops = Vec::new();
        for (index, value) in raw.iter().enumerate() {
            match serde_json::from_value::<EditOp>(value.clone()) {
                Ok(op) => ops.push(op),
                Err(error) => {
                    return Ok(Edited::Refused {
                        error: error.to_string(),
                        index: Some(index),
                    });
                }
            }
        }
        let new = match diagram::apply(&text, &ops) {
            Ok(new) => new,
            Err(error) => {
                return Ok(Edited::Refused {
                    error: error.reason,
                    index: Some(error.index),
                });
            }
        };
        if new != text {
            self.store(&new)?;
        }
        Ok(Edited::Done(self.state_after(new != text)?))
    }

    /// Makes `text` the contract: the proposal in a review, else the file.
    fn store(&mut self, text: &str) -> Result<(), String> {
        if let Some(review) = &mut self.review {
            text.clone_into(&mut review.proposal);
            return Ok(());
        }
        disk::write(&self.path(), text)
            .map_err(|error| format!("cannot write the contract: {error}"))
    }

    /// Writes the proposal to the contract and returns the line to print.
    pub fn accept(&mut self, base: &str, note: &str) -> Decided {
        let outcome = self.try_accept(base, note);
        outcome.unwrap_or_else(Decided::Failed)
    }

    fn try_accept(&mut self, base: &str, note: &str) -> Result<Decided, String> {
        let Some(review) = &self.review else {
            return Ok(Decided::NoReview);
        };
        let on_disk = self.on_disk()?;
        let version = self.version_of(&review.proposal)?;
        if review.conflicts(on_disk.as_deref()) || !Self::same_contract(base, &version) {
            return Ok(Decided::Conflict(self.state()?));
        }
        let line = review.accepted_line(note, self.renderers.diff)?;
        let proposal = review.proposal.clone();
        disk::write(&self.path(), &proposal)
            .map_err(|error| format!("cannot write the contract: {error}"))?;
        Ok(Decided::Line(line))
    }
}

/// One entry per finding key: `{key, kind, severity, message, count}`. A finding no baseline can
/// hold has no key, so its kind and message stand in. An error outranks a warning of the same key.
fn findings(observation: &Observation) -> Value {
    let mut by_key: BTreeMap<String, Value> = BTreeMap::new();
    for violation in &observation.report.violations {
        let kind = serde_json::to_value(violation.kind).unwrap_or(Value::Null);
        let severity = serde_json::to_value(violation.severity).unwrap_or(Value::Null);
        let key = if violation.key.is_empty() {
            format!(
                "{}: {}",
                kind.as_str().unwrap_or_default(),
                violation.message
            )
        } else {
            violation.key.clone()
        };
        let entry = by_key.entry(key.clone()).or_insert_with(|| {
            json!({ "key": key, "kind": kind, "severity": severity, "message": violation.message, "count": 0 })
        });
        let count = entry["count"].as_u64().unwrap_or(0) + 1;
        entry["count"] = json!(count);
        if severity == json!("error") {
            entry["severity"] = severity;
        }
    }
    Value::Array(by_key.into_values().collect())
}

/// `error` and everything under it, as one line.
fn chain(error: &dyn Error) -> String {
    let mut parts = vec![error.to_string()];
    let mut next = error.source();
    while let Some(cause) = next {
        parts.push(cause.to_string());
        next = cause.source();
    }
    parts.join(": ")
}
