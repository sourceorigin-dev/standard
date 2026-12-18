//! Origin working copies, including those sharing another workspace's store.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use gix_attributes::glob::pattern::Case;
use gix_attributes::search::{MetadataCollection, Outcome};
use gix_attributes::{Search, StateRef};
use gix_ignore::glob::search::pattern::List;
use gix_ignore::search::Ignore;
use globset::GlobBuilder;

use super::Generated;
use crate::rules::Error;
use crate::{File, ReadError, Workspace};

impl File<'_> {
    /// Returns false for a missing file or a symlink at the final component.
    /// Other metadata errors propagate.
    fn regular(self) -> Result<bool, ReadError> {
        match self.0.symlink_metadata() {
            Ok(metadata) => Ok(metadata.is_file()),
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(source) => Err(ReadError::Io {
                path: self.0.to_owned(),
                source,
            }),
        }
    }
}

impl Workspace<'_> {
    /// Origin's files and symlinks, with the repository's ignore rules applied.
    pub(super) fn origin_files(self, pattern: &str) -> Result<BTreeSet<String>, Error> {
        let selector = GlobBuilder::new(pattern)
            .literal_separator(true)
            .build()?
            .compile_matcher();
        let mut files = BTreeSet::new();
        let mut pending = vec![(PathBuf::new(), 0)];
        let mut rules = gix_ignore::Search::default();
        let mut buffer = Vec::new();
        while let Some((dir, inherited)) = pending.pop() {
            let absolute = self.root().join(&dir);
            rules.patterns.truncate(inherited);
            for name in [".gitignore", ".originignore"] {
                let path = absolute.join(name);
                if File(&path).regular()? {
                    let patterns = List::from_file(
                        &path,
                        Some(self.root()),
                        false,
                        &mut buffer,
                        Ignore::default(),
                    )
                    .map_err(|source| ReadError::Io { path, source })?;
                    rules.patterns.extend(patterns);
                }
            }
            let io = |source| ReadError::Io {
                path: absolute.clone(),
                source,
            };
            for entry in std::fs::read_dir(&absolute).map_err(io)? {
                let entry = entry.map_err(io)?;
                let name = entry.file_name();
                if name.eq_ignore_ascii_case(".origin") || name.eq_ignore_ascii_case(".git") {
                    continue;
                }
                let kind = entry.file_type().map_err(io)?;
                let relative = dir.join(name);
                if rules
                    .pattern_matching_relative_path(
                        relative.as_os_str().as_encoded_bytes().into(),
                        Some(kind.is_dir()),
                        Case::Sensitive,
                    )
                    .is_some_and(|matched| !matched.pattern.is_negative())
                {
                    continue;
                }
                if kind.is_dir() {
                    pending.push((relative, rules.patterns.len()));
                } else if (kind.is_file() || kind.is_symlink()) && selector.is_match(&relative) {
                    let name = relative
                        .into_os_string()
                        .into_string()
                        .map_err(|path| Error::NonUtf8Path(path.into()))?;
                    files.insert(name);
                }
            }
        }
        Ok(files)
    }

    /// Returns the effective `linguist-generated` setting for each path.
    /// Fails if a `.gitattributes` file cannot be read.
    pub(super) fn origin_generated(
        self,
        paths: &BTreeSet<String>,
    ) -> Result<BTreeMap<&str, Generated>, Error> {
        let dirs: BTreeSet<_> = paths
            .iter()
            .flat_map(|path| Path::new(path).ancestors().skip(1))
            .collect();
        let mut attributes = Search::default();
        let mut metadata = MetadataCollection::default();
        let mut buffer = Vec::new();
        for dir in dirs {
            let path = self.root().join(dir).join(".gitattributes");
            attributes
                .add_patterns_file(
                    path.clone(),
                    false,
                    Some(self.root()),
                    &mut buffer,
                    &mut metadata,
                    dir.as_os_str().is_empty(),
                )
                .map_err(|source| ReadError::Io { path, source })?;
        }
        let mut outcome = Outcome::default();
        outcome.initialize_with_selection(&metadata, ["linguist-generated"]);
        let mut generated = BTreeMap::new();
        for path in paths {
            outcome.reset();
            attributes.pattern_matching_relative_path(
                path.as_str().into(),
                Case::Sensitive,
                Some(false),
                &mut outcome,
            );
            let state = match outcome.iter_selected().next().map(|m| m.assignment.state) {
                None | Some(StateRef::Unspecified) => Generated::Unspecified,
                Some(StateRef::Unset) => Generated::Unset,
                Some(StateRef::Value(value)) if value.as_bstr() == "false" => Generated::Unset,
                _ => Generated::Set,
            };
            generated.insert(path.as_str(), state);
        }
        Ok(generated)
    }
}
