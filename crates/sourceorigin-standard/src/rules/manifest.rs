//! The workspace's manifests: the root's `[workspace]`, and each crate's,
//! reduced to what the rules read.

use std::collections::BTreeMap;

use serde::Deserialize;
use toml::Spanned;

use super::Error;
use super::config_syntax::Unreadable;
use super::level::Level;
use super::toml_file::TomlFile;
use crate::metadata::Metadata;

/// The root manifest, from the repository's root.
pub(super) const ROOT: &str = "Cargo.toml";

/// The root manifest.
#[derive(Deserialize)]
pub(super) struct RootManifest {
    #[serde(default)]
    pub(super) workspace: Workspace,
}

/// The root manifest's `[workspace]`.
#[derive(Default, Deserialize)]
pub(super) struct Workspace {
    pub(super) resolver: Option<Spanned<String>>,
    /// The dependencies crates inherit, each with its requirement.
    #[serde(default)]
    pub(super) dependencies: DependencyTable,
    pub(super) package: Option<Spanned<WorkspacePackage>>,
    /// Each tool's table of lints, such as `clippy`'s, each lint with its
    /// setting.
    #[serde(default)]
    pub(super) lints: BTreeMap<String, Spanned<BTreeMap<Spanned<String>, Setting>>>,
    /// Tools' settings, such as `[workspace.metadata.dylint]`'s libraries.
    #[serde(default)]
    pub(super) metadata: WorkspaceMetadata,
}

/// The root manifest's `[workspace.metadata]`, reduced to Dylint's table.
#[derive(Default, Deserialize)]
pub(super) struct WorkspaceMetadata {
    pub(super) dylint: Option<Spanned<Dylint>>,
}

/// `[workspace.metadata.dylint]`.
#[derive(Deserialize)]
pub(super) struct Dylint {
    /// The Dylint libraries it loads, each a table such as `{ git = "…",
    /// rev = "…", pattern = "…" }`.
    #[serde(default)]
    pub(super) libraries: Vec<toml::Table>,
}

impl Setting {
    /// The cfgs it expects, which only a table, such as `unexpected_cfgs`'s,
    /// lists in `check-cfg`.
    pub(super) fn check_cfg(&self) -> &[String] {
        match self {
            Self::Level(_) => &[],
            Self::Table { check_cfg, .. } => check_cfg,
        }
    }
}

impl Workspace {
    /// Whether it loads Dylint libraries, as `[workspace.metadata.dylint]`
    /// does the standard's lints.
    pub(super) fn loads_dylint(&self) -> bool {
        self.metadata.dylint.is_some()
    }
}

/// A lint's setting in a manifest: its level, alone or in a table beside
/// its priority, which is 0 when unset, and, for `unexpected_cfgs`, the
/// cfgs it expects.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Setting {
    Level(Level),
    Table {
        level: Level,
        #[serde(default)]
        priority: i8,
        #[serde(default, rename = "check-cfg")]
        check_cfg: Vec<String>,
    },
}

/// The root manifest's `[workspace.package]`, which crates inherit from.
#[derive(Deserialize)]
pub(super) struct WorkspacePackage {
    pub(super) edition: Option<Spanned<String>>,
    #[serde(rename = "rust-version")]
    pub(super) rust_version: Option<Spanned<String>>,
    pub(super) repository: Option<Spanned<String>>,
}

/// A table of dependencies, each a version or a table.
pub(super) type DependencyTable = BTreeMap<Spanned<String>, toml::Value>;

/// A workspace crate's manifest.
#[derive(Deserialize)]
pub(super) struct Manifest {
    pub(super) package: Option<Spanned<Package>>,
    pub(super) lints: Option<Spanned<toml::Table>>,
    #[serde(default)]
    dependencies: DependencyTable,
    #[serde(default, rename = "dev-dependencies")]
    dev_dependencies: DependencyTable,
    #[serde(default, rename = "build-dependencies")]
    build_dependencies: DependencyTable,
    /// Each target's own dependencies, such as `cfg(unix)`'s.
    #[serde(default)]
    target: BTreeMap<String, DependencyTables>,
}

/// A target's tables of dependencies, of every kind.
#[derive(Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) struct DependencyTables {
    #[serde(default)]
    dependencies: DependencyTable,
    #[serde(default)]
    dev_dependencies: DependencyTable,
    #[serde(default)]
    build_dependencies: DependencyTable,
}

impl Manifest {
    /// Every dependency it declares, of every kind and target.
    pub(super) fn all_dependencies(
        &self,
    ) -> impl Iterator<Item = (&Spanned<String>, &toml::Value)> {
        let own = [
            &self.dependencies,
            &self.dev_dependencies,
            &self.build_dependencies,
        ];
        let targets = self.target.values().flat_map(|target| {
            [
                &target.dependencies,
                &target.dev_dependencies,
                &target.build_dependencies,
            ]
        });
        own.into_iter().chain(targets).flatten()
    }

    /// The key declaring a dependency on the package `name`, by its name or
    /// its `package` when renamed.
    pub(super) fn declaration(&self, name: &str) -> Option<&Spanned<String>> {
        self.all_dependencies()
            .find(|(key, value)| {
                value
                    .get("package")
                    .and_then(toml::Value::as_str)
                    .unwrap_or(key.get_ref())
                    == name
            })
            .map(|(key, _)| key)
    }
}

/// A crate's `[package]`.
#[derive(Deserialize)]
pub(super) struct Package {
    pub(super) edition: Option<Spanned<Field>>,
    #[serde(rename = "rust-version")]
    pub(super) rust_version: Option<Spanned<Field>>,
}

/// A `[package]` field a crate may inherit from `[workspace.package]`.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Field {
    /// `{ workspace = true }`, or `false`.
    Inherited { workspace: bool },
    /// Its own value, such as `"2024"`.
    Own(toml::Value),
}

impl Field {
    /// Whether it is `{ workspace = true }`.
    pub(super) fn inherits(&self) -> bool {
        matches!(self, Self::Inherited { workspace: true })
    }

    /// Its own value, when it is a string.
    pub(super) fn own(&self) -> Option<&str> {
        match self {
            Self::Own(value) => value.as_str(),
            Self::Inherited { .. } => None,
        }
    }
}

impl TomlFile<Manifest> {
    /// The manifest of every crate `metadata` lists that parses.
    pub(super) fn load_all(
        metadata: &Metadata,
        unreadable: &mut Unreadable,
    ) -> Result<Vec<Self>, Error> {
        let mut manifests = Vec::new();
        for package in &metadata.packages {
            let path = metadata.relative(&package.manifest_path);
            manifests.extend(Self::load(&metadata.workspace_root, path, unreadable)?);
        }
        Ok(manifests)
    }
}
