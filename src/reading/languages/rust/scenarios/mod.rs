//! Tests of rust that run the whole pipeline through `crate::reading::imports`, which the test edge
//! `languages -->|test| imports` allows.

use crate::code::Language;
use crate::reading::imports::scenarios::fixtures;
use crate::reading::imports::*;

mod rust;
mod rust_crates;
mod rust_dogfood;
mod rust_edition;
mod rust_embeds;
mod rust_path;
mod rust_symbols;
mod rust_targets;
mod rust_test_modules;
