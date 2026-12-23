//! The root manifest, whose version a release sets.

use std::path::{Path, PathBuf};

use toml_edit::DocumentMut;

use super::{ReleaseError, Version};
use crate::metadata::Metadata;
use crate::rules::Fix;
use crate::{File, Workspace};

/// The root `Cargo.toml`, edited in place, keeping its layout and comments.
pub(super) struct Manifest<'a> {
    workspace: Workspace<'a>,
    path: PathBuf,
    text: String,
    document: DocumentMut,
    /// Its `version` in `[workspace.package]`.
    pub(super) version: Version,
}

impl<'a> Manifest<'a> {
    pub(super) fn load(workspace: Workspace<'a>) -> Result<Self, ReleaseError> {
        let path = workspace.root().join("Cargo.toml");
        let text = File(&path).required_text()?;
        let document = Self::parse(&path, &text)?;
        let version = document
            .get("workspace")
            .and_then(|workspace| workspace.get("package")?.get("version")?.as_str())
            .ok_or(ReleaseError::NoVersion)?
            .parse()?;
        Ok(Self {
            workspace,
            path,
            text,
            document,
            version,
        })
    }

    /// `text`, the manifest at `path`, as a document.
    fn parse(path: &Path, text: &str) -> Result<DocumentMut, ReleaseError> {
        text.parse().map_err(|source| ReleaseError::Toml {
            path: path.to_owned(),
            source: Box::new(source),
        })
    }

    /// Sets `version` in `[workspace.package]` and in each path dependency of
    /// `[workspace.dependencies]` that has a version and whose crate, of this
    /// workspace, inherits it, keeping its operator. Fails when such a dependency
    /// doesn't require one version, or a crate's manifest can't be read.
    pub(super) fn set_version(&mut self, version: Version) -> Result<(), ReleaseError> {
        self.version = version;
        let metadata = Metadata::load(self.workspace)?;
        let workspace = &mut self.document["workspace"];
        Fix::set(&mut workspace["package"]["version"], version.to_string());
        let dependencies = workspace
            .get_mut("dependencies")
            .and_then(|dependencies| dependencies.as_table_like_mut());
        for (name, dependency) in dependencies.into_iter().flat_map(|table| table.iter_mut()) {
            let Some(path) = dependency.get("path").and_then(|path| path.as_str()) else {
                continue;
            };
            let manifest = metadata.workspace_root.join(path).join("Cargo.toml");
            let Some(requirement) = dependency.get_mut("version") else {
                continue;
            };
            let Some(text) = requirement.as_str().map(str::to_owned) else {
                continue;
            };
            let member = metadata
                .packages
                .iter()
                .any(|package| package.manifest_path == manifest);
            if !member || !Self::inherits_version(&manifest)? {
                continue;
            }
            let number = text.trim_start_matches(['=', '^', '~', ' ']);
            if !number.starts_with(|c: char| c.is_ascii_digit())
                || !number.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            {
                return Err(ReleaseError::Requirement {
                    name: name.to_string(),
                    requirement: text,
                });
            }
            let operator = text.strip_suffix(number).unwrap_or_default();
            Fix::set(requirement, format!("{operator}{version}"));
        }
        Ok(())
    }

    /// Whether the crate whose manifest is at `path` sets
    /// `version.workspace = true`.
    fn inherits_version(path: &Path) -> Result<bool, ReleaseError> {
        let document = Self::parse(path, &File(path).required_text()?)?;
        Ok(document
            .get("package")
            .and_then(|package| package.get("version")?.get("workspace")?.as_bool())
            .unwrap_or(false))
    }

    /// Writes it, unless nothing changed.
    pub(super) fn save(&self) -> Result<(), ReleaseError> {
        let text = self.document.to_string();
        if text == self.text {
            return Ok(());
        }
        std::fs::write(&self.path, text).map_err(|source| ReleaseError::Write {
            path: self.path.clone(),
            source,
        })
    }
}
