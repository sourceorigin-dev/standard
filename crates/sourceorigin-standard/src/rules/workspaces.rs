//! The Cargo workspaces a repository holds: the root's, and each other, such
//! as one on its own toolchain. The rules on a workspace's manifests,
//! `deny.toml` and toolchain check each.

use std::path::{Path, PathBuf};

use super::config_syntax::Unreadable;
use super::deny_config::{self, DenyConfig};
use super::fix::Checked;
use super::manifest::{self, Manifest, RootManifest};
use super::modules::Modules;
use super::source::{Source, Unparsed};
use super::toml_file::TomlFile;
use super::toolchain::{self, ToolchainFile};
use super::workspace_lints::LintLevel;
use super::{Error, Repository};
use crate::metadata::{Metadata, MetadataError};
use crate::workspace::{CommandError, Workspace};

/// A Cargo workspace of the repository, with the files its rules read.
pub(super) struct CargoWorkspace {
    /// Its directory, from the repository's root: empty for the root's.
    pub(super) dir: PathBuf,
    /// Its crates, whose paths are from the repository's root.
    pub(super) metadata: Metadata,
    /// Each of its Rust files' module paths.
    pub(super) modules: Modules,
    /// Its root manifest, which may be virtual.
    pub(super) root_manifest: Option<TomlFile<RootManifest>>,
    /// Its crates' manifests.
    pub(super) manifests: Vec<TomlFile<Manifest>>,
    /// The lints its `[workspace.lints]` sets.
    pub(super) lint_levels: Vec<LintLevel>,
    /// Its cargo-deny configuration, such as `deny.toml`.
    pub(super) deny: Option<TomlFile<DenyConfig>>,
    /// Its `rust-toolchain.toml`.
    pub(super) toolchain: Option<TomlFile<ToolchainFile>>,
    /// Whether it has a toolchain file under the legacy name.
    pub(super) legacy_toolchain: bool,
}

impl CargoWorkspace {
    /// The workspace in `dir`, from the repository at `root`, whose crates
    /// `metadata` lists, reading its files.
    fn load(
        root: &Path,
        dir: PathBuf,
        metadata: Metadata,
        sources: &[Source],
        unreadable: &mut Unreadable,
    ) -> Result<Self, Error> {
        let root_manifest =
            TomlFile::<RootManifest>::load(root, dir.join(manifest::ROOT), unreadable)?;
        Ok(Self {
            manifests: TomlFile::load_all(&metadata, unreadable)?,
            lint_levels: root_manifest.as_ref().map_or_else(Vec::new, LintLevel::all),
            modules: Modules::of(&metadata, sources),
            deny: TomlFile::load_first(root, &dir, &deny_config::PATHS, unreadable)?,
            toolchain: TomlFile::load(root, dir.join(toolchain::PATH), unreadable)?,
            legacy_toolchain: root.join(&dir).join(toolchain::LEGACY).exists(),
            root_manifest,
            metadata,
            dir,
        })
    }

    /// The repository's root workspace, whose crates `metadata` lists.
    pub(super) fn root(
        root: &Path,
        metadata: Metadata,
        sources: &[Source],
        unreadable: &mut Unreadable,
    ) -> Result<Self, Error> {
        Self::load(root, PathBuf::new(), metadata, sources, unreadable)
    }

    /// Every other workspace under `root`: each manifest git tracks or
    /// would track, outside the crates of the root's `metadata` and of each
    /// other workspace, with a `[workspace]` table. One `cargo metadata`
    /// can't read is a violation of `config-syntax`.
    pub(super) fn others(
        root: &Path,
        metadata: &Metadata,
        sources: &[Source],
        unreadable: &mut Unreadable,
    ) -> Result<Vec<Self>, Error> {
        let workspace = Workspace::new(root);
        let mut paths: Vec<String> = workspace
            .files(&[":(glob)**/Cargo.toml"])?
            .into_iter()
            .collect();
        paths.sort_by_key(|path| Path::new(path).components().count());
        let mut others: Vec<Self> = Vec::new();
        for path in paths {
            let in_crate = std::iter::once(metadata)
                .chain(others.iter().map(|other| &other.metadata))
                .any(|metadata| metadata.package_of(&path).is_some());
            if path == manifest::ROOT || in_crate {
                continue;
            }
            let Some(manifest) = TomlFile::<toml::Table>::load(root, &path, unreadable)? else {
                continue;
            };
            if !manifest.value.contains_key("workspace") {
                continue;
            }
            match metadata.other(workspace, &path) {
                Ok(other) => {
                    let dir = Path::new(&path)
                        .parent()
                        .unwrap_or(Path::new(""))
                        .to_owned();
                    others.push(Self::load(root, dir, other, sources, unreadable)?);
                }
                Err(MetadataError::Command(CommandError::Failed { stderr, .. })) => {
                    let unparsed = Unparsed::cargo(root, &stderr)?;
                    unreadable.record(unparsed.path, unparsed.line, unparsed.message);
                }
                Err(error) => return Err(error.into()),
            }
        }
        Ok(others)
    }

    /// Whether it is the repository's root workspace.
    pub(super) fn is_root(&self) -> bool {
        self.dir.as_os_str().is_empty()
    }

    /// Its file `name`, such as `deny.toml`, from the repository's root.
    pub(super) fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// Whether any of its files `names` doesn't parse.
    pub(super) fn unreadable(&self, names: &[&str], unreadable: &Unreadable) -> bool {
        names
            .iter()
            .any(|name| unreadable.contains(self.path(name)))
    }
}

impl Repository {
    /// Its Cargo workspaces, the root's first.
    pub(super) fn workspaces(&self) -> impl Iterator<Item = &CargoWorkspace> {
        std::iter::once(&self.workspace).chain(&self.other_workspaces)
    }

    /// The findings and fixes of `check` on each of its workspaces.
    fn each_workspace(&self, check: impl Fn(&CargoWorkspace) -> Checked) -> Checked {
        self.workspaces().map(check).collect()
    }

    /// `workspace-lints`, in each workspace.
    pub(super) fn workspace_lints(&self) -> Checked {
        self.each_workspace(CargoWorkspace::workspace_lints)
    }

    /// `workspace-manifest`, in each workspace.
    pub(super) fn workspace_manifest(&self) -> Checked {
        self.each_workspace(CargoWorkspace::workspace_manifest)
    }

    /// `workspace-dependencies`, in each workspace.
    pub(super) fn workspace_dependencies(&self) -> Checked {
        self.each_workspace(|workspace| workspace.workspace_dependencies().into())
    }

    /// `deny-config`, in each workspace.
    pub(super) fn deny_config(&self) -> Checked {
        self.each_workspace(|workspace| workspace.deny_config(&self.unreadable))
    }

    /// `toolchain`, in each workspace.
    pub(super) fn toolchain(&self) -> Checked {
        self.each_workspace(|workspace| workspace.toolchain(&self.unreadable))
    }
}
