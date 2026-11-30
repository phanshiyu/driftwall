//! The Go modules a repository declares, read from its `go.mod` files.
//!
//! The IO shell is [`go_modules`]. A `go.mod` is read line by line: the `module` path, the `require`
//! lines and the `replace` lines whose target is a local directory. See "Go resolution" in
//! `docs/DESIGN.md`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::code::Language;
use crate::reading::syntax::paths::{directories, join_normalised};

/// The file that declares a module.
const MANIFEST_FILE: &str = "go.mod";

/// One module declared by a `go.mod`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct GoModule {
    /// The `module` path, the prefix of the import path of every package of the module.
    pub path: String,
    /// The repository-relative directory of the `go.mod`, the root of the module.
    pub root: PathBuf,
    /// The module paths of the `require` lines.
    pub requires: Vec<String>,
    /// The `replace` lines that point at a local directory: the module path replaced and the
    /// repository-relative directory it is replaced by.
    pub replaces: Vec<(String, PathBuf)>,
}

/// The modules of every `go.mod` that sits at or above a Go file of `files`, read from under
/// `root`, sorted. A `go.mod` that cannot be read, or has no `module` line, declares none.
#[must_use]
pub(super) fn go_modules(root: &Path, files: &BTreeMap<PathBuf, Language>) -> Vec<GoModule> {
    let sources = files
        .iter()
        .filter(|(_, language)| **language == Language::Go)
        .map(|(path, _)| path.as_path());
    // why: `directories` is sorted, so the result is too.
    directories(sources)
        .into_iter()
        .filter_map(|dir| {
            let text = fs::read_to_string(root.join(&dir).join(MANIFEST_FILE)).ok()?;
            parse(&text, &dir)
        })
        .collect()
}

/// Which directive block the lines being read belong to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    /// Not inside a `( .. )` block.
    None,
    Require,
    Replace,
    /// A block of a directive that is not read (`exclude`, `retract`, `tool`).
    Other,
}

/// The module declared by the `go.mod` text of the directory `dir`.
fn parse(text: &str, dir: &Path) -> Option<GoModule> {
    // why: a `go.mod` saved with a byte order mark declares the same module.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut module = GoModule {
        root: dir.to_path_buf(),
        ..GoModule::default()
    };
    let mut declared = false;
    let mut block = Block::None;
    for line in text.lines() {
        let words = words(line);
        let Some((first, rest)) = words.split_first() else {
            continue;
        };
        if block != Block::None {
            if first == ")" {
                block = Block::None;
            } else {
                directive(block, &words, dir, &mut module);
            }
            continue;
        }
        let opens = rest.first().is_some_and(|word| word == "(");
        match first.as_str() {
            "module" if !opens => {
                if let Some(path) = rest.first() {
                    module.path.clone_from(path);
                    declared = true;
                }
            }
            "require" if opens => block = Block::Require,
            "replace" if opens => block = Block::Replace,
            "require" => directive(Block::Require, rest, dir, &mut module),
            "replace" => directive(Block::Replace, rest, dir, &mut module),
            _ if opens => block = Block::Other,
            _ => {}
        }
    }
    declared.then_some(module)
}

/// Files the words of one `require` or `replace` entry into `module`.
fn directive(block: Block, words: &[String], dir: &Path, module: &mut GoModule) {
    match block {
        Block::Require => {
            if let Some(path) = words.first() {
                module.requires.push(path.clone());
            }
        }
        Block::Replace => {
            let Some(arrow) = words.iter().position(|word| word == "=>") else {
                return;
            };
            let (Some(old), Some(new)) = (words.first(), words.get(arrow + 1)) else {
                return;
            };
            let local =
                new == "." || new == ".." || new.starts_with("./") || new.starts_with("../");
            if let Some(target) = local.then(|| join_normalised(Some(dir), new)).flatten() {
                module.replaces.push((old.clone(), target));
            }
        }
        Block::None | Block::Other => {}
    }
}

/// The words of `line`, without its `//` comment, a quoted word unquoted.
fn words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' || c == '`' {
            chars.next();
            let mut word = String::new();
            for inner in chars.by_ref() {
                if inner == c {
                    break;
                }
                word.push(inner);
            }
            words.push(word);
        } else {
            let mut word = String::new();
            while let Some(&inner) = chars.peek() {
                if inner.is_whitespace() {
                    break;
                }
                word.push(inner);
                chars.next();
            }
            if word.starts_with("//") {
                break;
            }
            words.push(word);
        }
    }
    words
}
