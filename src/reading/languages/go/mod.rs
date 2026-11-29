//! Go: import paths resolved to the packages of the modules that the `go.mod` files declare.

mod package;
mod resolve;
mod spec;
mod statement;
mod uses;

pub use resolve::{GoModules, resolve};
pub use spec::SPEC;
pub use statement::test_file;
pub use uses::Uses;

#[cfg(test)]
mod scenarios;
