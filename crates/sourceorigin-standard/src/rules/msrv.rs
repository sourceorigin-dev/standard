//! `msrv`: the oldest Rust a workspace promises is the one CI builds its
//! published crates with, through `cargo xtask standard msrv`.

use std::process::ExitCode;

use toml_edit::Item;

use super::fix::{Checked, Fix};
use super::manifest::ROOT;
use super::toolchain::PATH as TOOLCHAIN;
use super::{Error, Finding, Repository};
use crate::metadata::Metadata;
use crate::workspace::Workspace;

/// The recipe that checks the promised Rust, and the form of `cargo xtask
/// standard` it runs.
const MSRV: &str = "msrv";

/// The variable that makes rustup's proxies run a toolchain.
const RUSTUP_TOOLCHAIN: &str = "RUSTUP_TOOLCHAIN";

impl Repository {
    /// When `[workspace.package]` sets `rust-version`: each crate that can
    /// be published and doesn't inherit it, which `--fix` makes inherit it
    /// unless the crate sets another, and where `just msrv` or CI don't run
    /// `cargo xtask standard msrv`, as [`Repository::runs_standard`] finds.
    pub(super) fn msrv(&self) -> Checked {
        let mut checked = Checked::default();
        let Some(version) = self
            .workspace
            .root_manifest
            .as_ref()
            .and_then(|manifest| manifest.value.workspace.package.as_ref())
            .and_then(|package| package.get_ref().rust_version.as_ref())
            .map(|version| version.get_ref().as_str())
        else {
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
        checked.findings.extend(self.runs_standard(
            MSRV,
            MSRV,
            &format!("checks the published crates with the Rust {version} `{ROOT}` promises"),
        ));
        checked
    }
}

impl Workspace<'_> {
    /// Installs the Rust `[workspace.package]`'s `rust-version` promises,
    /// with the targets `rust-toolchain.toml` lists, checks that `rustc` is
    /// then that Rust, and runs `cargo check --locked` with it on every
    /// crate that can be published, passing `args` on. Prints why and
    /// returns [`ExitCode::FAILURE`] when there is nothing to check or a
    /// step fails.
    pub(super) fn check_msrv(self, args: &[&str]) -> Result<ExitCode, Error> {
        let manifest = self.toml(ROOT)?;
        let Some(version) = manifest
            .as_ref()
            .and_then(|manifest| {
                manifest
                    .get("workspace")?
                    .get("package")?
                    .get("rust-version")
            })
            .and_then(Item::as_str)
        else {
            eprintln!("`{ROOT}`'s `[workspace.package]` sets no `rust-version` to check");
            return Ok(ExitCode::FAILURE);
        };
        let metadata = Metadata::load(self)?;
        let published: Vec<&str> = metadata
            .packages
            .iter()
            .filter(|package| package.publish.as_ref().is_none_or(|to| !to.is_empty()))
            .map(|package| package.name.as_str())
            .collect();
        if published.is_empty() {
            eprintln!("no crate can be published, so `rust-version` promises nothing to check");
            return Ok(ExitCode::FAILURE);
        }
        let toolchain = self.toml(TOOLCHAIN)?;
        let targets = toolchain
            .as_ref()
            .and_then(|toolchain| toolchain.get("toolchain")?.get("targets")?.as_array())
            .into_iter()
            .flatten()
            .filter_map(|target| target.as_str());
        let mut install = vec!["toolchain", "install", version, "--profile", "minimal"];
        for target in targets {
            install.extend(["--target", target]);
        }
        if !self.status("rustup", &install, &[])? {
            return Ok(ExitCode::FAILURE);
        }
        let env = [(RUSTUP_TOOLCHAIN, version)];
        let rustc = self.output_with("rustc", &["--version"], &env)?;
        let found = rustc.split_whitespace().nth(1).unwrap_or_default();
        if found != version && !found.starts_with(&format!("{version}.")) {
            eprintln!(
                "`{RUSTUP_TOOLCHAIN}={version} rustc --version` prints `{}`, so `cargo` would \
                 check with another Rust than {version}: put rustup's proxies first on `PATH`",
                rustc.trim()
            );
            return Ok(ExitCode::FAILURE);
        }
        let mut check = vec!["check", "--locked"];
        for package in published {
            check.extend(["--package", package]);
        }
        check.extend(args);
        Ok(if self.status("cargo", &check, &env)? {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        })
    }
}
