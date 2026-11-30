//! The text and JSON of `driftwall init --suggest` and of `driftwall init --style`.

use std::fmt::Write as _;

use crate::results::{StyleFit, StyleWritten, Suggestion};

use super::ReportError;

/// The row of the repository as it stands, which is not a style.
const AS_IT_IS: (&str, &str) = ("as it is", "driftwall init (the import graph as it stands)");

/// `1 problem`, `2 problems`.
fn counted(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("{n} {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

/// `2 problems, 3 files to place`, for a style that applies.
fn work_of(fit: &StyleFit) -> Option<String> {
    let (problems, to_place) = (fit.problems?, fit.to_place?);
    Some(format!(
        "{}, {} to place",
        counted(problems, "problem"),
        counted(to_place, "file")
    ))
}

/// What a row says after the numbers: the roles found and the ones missing, or why the style does
/// not fit.
fn roles_of(fit: &StyleFit) -> String {
    let found: Vec<&str> = fit.found().collect();
    if !fit.applies {
        let seen = match found.as_slice() {
            [] => "nothing".to_owned(),
            some => format!("{} only", some.join(", ")),
        };
        return format!("does not fit: found {seen}");
    }
    let found = found.join(", ");
    if fit.missing.is_empty() {
        found
    } else {
        format!("{found} (missing: {})", fit.missing.join(", "))
    }
}

/// The rows of `fits`: `(id, numbers, roles)`, the numbers empty for a style that does not fit.
fn rows(fits: &[StyleFit]) -> Vec<(String, String, String)> {
    fits.iter()
        .map(|fit| {
            (
                fit.id.clone(),
                work_of(fit).unwrap_or_default(),
                roles_of(fit),
            )
        })
        .collect()
}

/// Writes `rows` aligned: the id column, then the numbers column, then the rest.
fn push_rows(
    out: &mut String,
    rows: &[(String, String, String)],
    id_width: usize,
    work_width: usize,
) {
    for (id, work, rest) in rows {
        if work.is_empty() {
            let _ = writeln!(out, "  {id:<id_width$}  {rest}");
        } else {
            let _ = writeln!(out, "  {id:<id_width$}  {work:<work_width$}   {rest}");
        }
    }
}

/// The text of `driftwall init --suggest` for the repository shown as `path`: the styles from the
/// least work to the most, those that do not fit last, then how to write one.
#[must_use]
pub fn render_suggestion_text(suggestion: &Suggestion, path: &str) -> String {
    let styles = rows(&suggestion.styles);
    let as_it_is = (
        AS_IT_IS.0.to_owned(),
        counted(0, "problem"),
        AS_IT_IS.1.to_owned(),
    );
    let id_width = styles
        .iter()
        .map(|row| row.0.len())
        .chain([as_it_is.0.len()])
        .max()
        .unwrap_or(0);
    let work_width = styles
        .iter()
        .map(|row| row.1.len())
        .chain([as_it_is.1.len()])
        .max()
        .unwrap_or(0);
    let mut out = format!("Architectures for {path}, least work first:\n\n");
    push_rows(&mut out, &styles, id_width, work_width);
    out.push('\n');
    push_rows(&mut out, &[as_it_is], id_width, work_width);
    match suggestion.best.as_deref() {
        Some(id) => {
            let _ = write!(out, "\nWrite one: driftwall init --style {id}\n");
        }
        None => out.push_str("\nNone fits. Start from the code as it is: driftwall init\n"),
    }
    out
}

/// The JSON of `driftwall init --suggest`: every style, and `best`, the first that applies.
///
/// # Errors
/// A value cannot be serialised.
pub fn render_suggestion_json(suggestion: &Suggestion) -> Result<String, ReportError> {
    let mut text = serde_json::to_string_pretty(suggestion)?;
    text.push('\n');
    Ok(text)
}

/// What `driftwall init --style` prints after writing: the file, the style's row and the command
/// that lists the work. `lint_command` is that command as the user would type it.
#[must_use]
pub fn render_style_written(written: &StyleWritten, lint_command: &str) -> String {
    let fit = &written.fit;
    let mut out = format!(
        "driftwall: wrote {} ({}: {}, {}, {})\n",
        written.contract.display(),
        fit.id,
        counted(written.nodes, "node"),
        counted(written.edges, "edge"),
        counted(written.map_lines, "`%% map` line"),
    );
    let row = rows(std::slice::from_ref(fit));
    let (id_width, work_width) = row
        .first()
        .map_or((0, 0), |(id, work, _)| (id.len(), work.len()));
    push_rows(&mut out, &row, id_width, work_width);
    match fit.problems {
        Some(problems) => {
            let _ = writeln!(
                out,
                "Run `{lint_command}` to see the {}.",
                counted(problems, "problem")
            );
        }
        None => {
            let _ = writeln!(
                out,
                "Run `{lint_command}` to see the files that still need a place."
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use super::*;
    use crate::results::RoleGlobs;

    fn fit(id: &str, applies: bool, work: usize, found: &[&str], missing: &[&str]) -> StyleFit {
        StyleFit {
            id: id.to_owned(),
            title: String::new(),
            summary: String::new(),
            applies,
            problems: applies.then_some(work),
            to_place: applies.then_some(3),
            work: applies.then_some(work + 3),
            roles: found
                .iter()
                .map(|role| RoleGlobs {
                    id: (*role).to_owned(),
                    globs: vec![format!("{role}/")],
                })
                .collect(),
            missing: missing.iter().map(|role| (*role).to_owned()).collect(),
            findings_by_kind: BTreeMap::new(),
        }
    }

    fn suggestion() -> Suggestion {
        Suggestion {
            styles: vec![
                fit("layered", true, 2, &["ui", "logic", "data", "shared"], &[]),
                fit(
                    "hexagonal",
                    true,
                    9,
                    &["domain", "adapters", "shared"],
                    &["ports", "application"],
                ),
                fit("clean", false, 0, &["entities"], &[]),
                fit("feature-slices", false, 0, &["shared"], &[]),
            ],
            best: Some("layered".to_owned()),
        }
    }

    #[test]
    fn the_text_lists_the_styles_aligned_and_says_how_to_write_one() {
        assert_eq!(
            render_suggestion_text(&suggestion(), "."),
            "Architectures for ., least work first:\n\
             \n\
             \x20 layered         2 problems, 3 files to place   ui, logic, data, shared\n\
             \x20 hexagonal       9 problems, 3 files to place   domain, adapters, shared (missing: ports, application)\n\
             \x20 clean           does not fit: found entities only\n\
             \x20 feature-slices  does not fit: found shared only\n\
             \n\
             \x20 as it is        0 problems                     driftwall init (the import graph as it stands)\n\
             \n\
             Write one: driftwall init --style layered\n"
        );
    }

    #[test]
    fn nothing_found_is_said_so() {
        let mut none = suggestion();
        none.styles = vec![fit("layered", false, 0, &[], &[])];
        none.best = None;
        let text = render_suggestion_text(&none, "repo");
        assert!(text.contains("does not fit: found nothing\n"));
        assert!(text.ends_with("\nNone fits. Start from the code as it is: driftwall init\n"));
    }

    #[test]
    fn the_json_has_every_style_and_the_best() {
        let json = render_suggestion_json(&suggestion()).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["best"], "layered");
        assert_eq!(value["styles"][0]["problems"], 2);
        assert_eq!(value["styles"][2]["applies"], false);
        assert!(value["styles"][2]["work"].is_null());
        assert_eq!(value["styles"][0]["roles"][0]["globs"][0], "ui/");
    }

    #[test]
    fn a_written_style_shows_its_row_and_the_lint_command() {
        let written = StyleWritten {
            contract: PathBuf::from("architecture.mmd"),
            fit: fit("layered", true, 1, &["ui", "logic"], &["data"]),
            nodes: 5,
            edges: 9,
            map_lines: 2,
        };
        assert_eq!(
            render_style_written(&written, "driftwall lint"),
            "driftwall: wrote architecture.mmd (layered: 5 nodes, 9 edges, 2 `%% map` lines)\n\
             \x20 layered  1 problem, 3 files to place   ui, logic (missing: data)\n\
             Run `driftwall lint` to see the 1 problem.\n"
        );
    }
}
