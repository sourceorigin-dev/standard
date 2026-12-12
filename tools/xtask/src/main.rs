//! sourceorigin-standard's own development tasks, run with `cargo xtask`:
//! `standard` checks the repository against the standard's rules (`--fix`
//! first makes their mechanical fixes), `standard report` prints JSON for the
//! cleanup pass, `standard rules` lists them, `standard skills` writes the
//! crate's agent skills into `.agents/skills`, `standard msrv` checks the
//! published crates with the Rust `rust-version` promises, `standard docs`
//! builds the book and checks the documentation's links, `standard
//! lint-crates` runs Clippy on each crate alone, `readme` writes
//! the rules into the crate's README, and `check-changed [base]` runs CI's
//! checks for what changed. It uses the crate as piqueld, sourceorigin and
//! DirkEngine do, so this repository runs the checks it ships.

mod ci;
mod readme;

use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use sourceorigin_standard::check_changed::DEFAULT_BASE;
use sourceorigin_standard::{rules, workspace};

fn main() -> Result<ExitCode> {
    let root = workspace!().root();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["check-changed", rest @ ..] if rest.len() <= 1 => {
            let base = rest.first().copied().unwrap_or(DEFAULT_BASE);
            ci::CI
                .run(root, base)
                .context("check what changed against the requested base")
        }
        ["standard", rest @ ..] => rules::run(root, rest).context("run `cargo xtask standard`"),
        ["readme"] => {
            readme::write().context("write the README's rules")?;
            Ok(ExitCode::SUCCESS)
        }
        _ => bail!(
            "usage: cargo xtask (standard [--fix | report | rules | skills | msrv [options] | docs | lint-crates [--package <crate>]...] | check-changed [base] | readme)"
        ),
    }
}
