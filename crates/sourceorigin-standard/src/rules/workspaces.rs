//! The repository's Cargo workspace, with the files the rules on a
//! workspace's manifests, `deny.toml` and toolchain read.

use std::path::Path;

use super::config_syntax::Unreadable;
use super::deny_config::{self, DenyConfig};
use super::fix::Checked;
use super::manifest::{Manifest, RootManifest};
use super::modules::Modules;
use super::source::Source;
use super::toml_file::TomlFile;
use super::toolchain::{self, ToolchainFile};
use super::workspace_lints::LintLevel;
use super::{Error, Repository};
use crate::metadata::Metadata;

/// A Cargo workspace of the repository, with the files its rules read.
pub(super) struct CargoWorkspace {
    /// Its crates, whose paths are from the repository's root.
    pub(super) metadata: Metadata,
    /// Each of its Rust files' module paths.
    pub(super) modules: Modules,
    /// Its root manifest.
    pub(super) root_manifest: Option<TomlFile<RootManifest>>,
    /// Its crates' manifests.
    pub(super) manifests: Vec<TomlFile<Manifest>>,
    /// The lints its `[workspace.lints]` sets.
    pub(super) lint_levels: Vec<LintLevel>,
    /// Its `deny.toml`.
    pub(super) deny: Option<TomlFile<DenyConfig>>,
    /// Its `rust-toolchain.toml`.
    pub(super) toolchain: Option<TomlFile<ToolchainFile>>,
}

impl CargoWorkspace {
    /// The repository's workspace at `root`, whose crates `metadata` lists,
    /// reading its files. One that doesn't parse is recorded in
    /// `unreadable`.
    pub(super) fn load(
        root: &Path,
        metadata: Metadata,
        sources: &[Source],
        unreadable: &mut Unreadable,
    ) -> Result<Self, Error> {
        let root_manifest = TomlFile::<RootManifest>::load_root(root, unreadable)?;
        Ok(Self {
            manifests: TomlFile::load_all(&metadata, unreadable)?,
            lint_levels: root_manifest.as_ref().map_or_else(Vec::new, LintLevel::all),
            modules: Modules::of(&metadata, sources),
            deny: TomlFile::load(root, deny_config::PATH, unreadable)?,
            toolchain: TomlFile::load(root, toolchain::PATH, unreadable)?,
            root_manifest,
            metadata,
        })
    }
}

impl Repository {
    /// `workspace-lints`, in its workspace.
    pub(super) fn workspace_lints(&self) -> Checked {
        self.workspace.workspace_lints()
    }

    /// `workspace-manifest`, in its workspace.
    pub(super) fn workspace_manifest(&self) -> Checked {
        self.workspace.workspace_manifest()
    }

    /// `workspace-dependencies`, in its workspace.
    pub(super) fn workspace_dependencies(&self) -> Checked {
        self.workspace.workspace_dependencies().into()
    }

    /// `deny-config`, in its workspace.
    pub(super) fn deny_config(&self) -> Checked {
        self.workspace.deny_config(&self.unreadable)
    }

    /// `toolchain`, in its workspace.
    pub(super) fn toolchain(&self) -> Checked {
        self.workspace.toolchain(&self.unreadable)
    }
}
