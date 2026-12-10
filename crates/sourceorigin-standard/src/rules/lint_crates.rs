//! `lint-crates`: Clippy checks each crate alone, through `cargo xtask
//! standard lint-crates`, so a crate that builds only with the features
//! another crate turns on for the whole workspace fails.

use std::process::ExitCode;

use super::{Error, Finding, Repository};
use crate::metadata::Metadata;
use crate::workspace::Workspace;

impl Repository {
    /// Where `just lint` or CI don't run `cargo xtask standard
    /// lint-crates`, as [`Repository::runs_standard`] finds.
    pub(super) fn lint_crates(&self) -> Vec<Finding> {
        self.runs_standard("lint", "lint-crates", "lints each crate alone")
    }
}

impl Workspace<'_> {
    /// Runs `cargo clippy --locked --package <crate> --all-targets -- -D
    /// warnings` on each crate `crates` names, or on every crate of the root
    /// workspace when it names none, one at a time, stopping at the first
    /// that fails.
    pub(super) fn lint_each(self, crates: &[&str]) -> Result<ExitCode, Error> {
        let metadata;
        let names = if crates.is_empty() {
            metadata = Metadata::load(self)?;
            metadata
                .packages
                .iter()
                .map(|package| package.name.as_str())
                .collect()
        } else {
            crates.to_vec()
        };
        for name in names {
            println!("\n==> {name}, alone");
            let args = [
                "clippy",
                "--locked",
                "--package",
                name,
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ];
            if !self.status("cargo", &args, &[])? {
                return Ok(ExitCode::FAILURE);
            }
        }
        Ok(ExitCode::SUCCESS)
    }
}
