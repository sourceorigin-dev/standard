//! `msrv`: the oldest Rust a workspace promises is the one CI builds its
//! published crates with, through `cargo xtask standard msrv`.

use std::path::Path;
use std::process::ExitCode;

use super::fix::{Checked, Fix};
use super::manifest::ROOT;
use super::workflows::CI;
use super::{Error, Finding, Repository};
use crate::shell::Command;
use crate::workspace::Workspace;

/// The recipe that builds with the promised Rust.
const RECIPE: &str = "msrv";

/// What the recipe runs: `cargo xtask standard msrv`, past `cargo`.
const RUNS: [&str; 3] = ["xtask", "standard", "msrv"];

impl Repository {
    /// The Rust `[workspace.package]` promises with `rust-version`.
    fn rust_version(&self) -> Option<&str> {
        self.workspace
            .root_manifest
            .as_ref()?
            .value
            .workspace
            .package
            .as_ref()?
            .get_ref()
            .rust_version
            .as_ref()
            .map(|version| version.get_ref().as_str())
    }

    /// The names of the root workspace's crates that can be published.
    fn published(&self) -> Vec<&str> {
        self.workspace
            .metadata
            .packages
            .iter()
            .filter(|package| package.publish.as_ref().is_none_or(|to| !to.is_empty()))
            .map(|package| package.name.as_str())
            .collect()
    }

    /// When `[workspace.package]` sets `rust-version`: each crate that can
    /// be published and doesn't inherit it, which `--fix` makes inherit it
    /// unless the crate sets another; a justfile whose `msrv` recipe doesn't
    /// run `cargo xtask standard msrv`; and a `ci.yml` without a step running
    /// `just msrv`. A file that doesn't parse is `config-syntax`'s.
    pub(super) fn msrv(&self) -> Checked {
        let mut checked = Checked::default();
        let Some(version) = self.rust_version() else {
            return checked;
        };
        let workspace = &self.workspace;
        for manifest in &workspace.manifests {
            let Some(package) = &manifest.value.package else {
                continue;
            };
            let dir = manifest.path.parent().unwrap_or(&manifest.path);
            let own = package.get_ref().rust_version.as_ref();
            if workspace.metadata.unpublished(dir)
                || own.is_some_and(|own| own.get_ref().inherits())
            {
                continue;
            }
            checked.findings.push(Finding {
                path: manifest.path.clone(),
                line: own.map_or_else(|| manifest.line(package), |own| manifest.line(own)),
                message: format!(
                    "the crate can be published, but doesn't promise the workspace's Rust \
                     {version}: inherit it with `rust-version.workspace = true`, or set \
                     `publish = false`"
                ),
            });
            if own.is_none_or(|own| own.get_ref().own() == Some(version)) {
                checked
                    .fixes
                    .push(Fix::inherit(manifest.path.clone(), "rust-version"));
            }
        }
        let recipe = self.justfile.as_ref().map(|justfile| {
            justfile.recipes.get(RECIPE).is_some_and(|recipe| {
                Command::script(&recipe.script()).iter().any(|command| {
                    command.cargo().is_some_and(|words| {
                        words.len() >= RUNS.len()
                            && words.iter().zip(RUNS).all(|(word, runs)| word.is(runs))
                    })
                })
            })
        });
        if recipe == Some(false) {
            checked.findings.push(Finding {
                path: crate::workspace::JUSTFILE.into(),
                line: 1,
                message: format!(
                    "`{ROOT}` promises Rust {version}, but no `{RECIPE}` recipe checks it: add \
                     one running `cargo xtask standard msrv`, with any options `cargo check` \
                     takes, such as `--all-features`"
                ),
            });
        }
        if !self.unreadable.contains(CI) && !self.ci().is_some_and(|ci| ci.runs_recipe(RECIPE)) {
            checked.findings.push(Finding {
                path: CI.into(),
                line: 1,
                message: format!(
                    "no step runs `just {RECIPE}`, so CI doesn't check the Rust {version} \
                     `{ROOT}` promises: run it in a job"
                ),
            });
        }
        checked
    }

    /// Installs the Rust `rust-version` promises, with the targets
    /// `rust-toolchain.toml` lists, then runs `cargo check --locked` with
    /// it on every crate that can be published, passing `args` on.
    pub(super) fn check_msrv(&self, root: &Path, args: &[&str]) -> Result<ExitCode, Error> {
        let version = self.rust_version().ok_or(Error::NoRustVersion)?;
        let published = self.published();
        if published.is_empty() {
            return Err(Error::NothingPublished);
        }
        let workspace = Workspace::new(root);
        let mut install = vec!["toolchain", "install", version, "--profile", "minimal"];
        let targets = self
            .workspace
            .toolchain
            .as_ref()
            .map_or(&[][..], |toolchain| toolchain.value.targets());
        for target in targets {
            install.extend(["--target", target]);
        }
        if !workspace.status("rustup", &install, &[])? {
            return Ok(ExitCode::FAILURE);
        }
        let mut check = vec!["check", "--locked"];
        for package in published {
            check.extend(["--package", package]);
        }
        check.extend(args);
        let passed = workspace.status("cargo", &check, &[("RUSTUP_TOOLCHAIN", version)])?;
        Ok(if passed {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        })
    }
}
