//! Origin working copies, including those sharing another workspace's store.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use gix_attributes::glob::pattern::Case;
use gix_attributes::search::{MetadataCollection, Outcome};
use gix_attributes::{Search, StateRef};
use globset::GlobBuilder;
use ignore::WalkBuilder;

use super::Generated;
use crate::rules::Error;
use crate::{ReadError, Workspace};

impl Workspace<'_> {
    /// Origin's files and symlinks, with the repository's ignore rules applied.
    pub(super) fn origin_files(self, pattern: &str) -> Result<BTreeSet<String>, Error> {
        let selector = GlobBuilder::new(pattern)
            .literal_separator(true)
            .build()?
            .compile_matcher();
        let mut files = BTreeSet::new();
        let walk = WalkBuilder::new(self.root())
            .standard_filters(false)
            .add_custom_ignore_filename(".gitignore")
            .add_custom_ignore_filename(".originignore")
            .filter_entry(|entry| {
                let name = entry.file_name();
                !name.eq_ignore_ascii_case(".origin") && !name.eq_ignore_ascii_case(".git")
            })
            .build();
        for entry in walk {
            let entry = entry?;
            if let Some(error) = entry.error() {
                return Err(error.clone().into());
            }
            if entry
                .file_type()
                .is_some_and(|kind| kind.is_file() || kind.is_symlink())
            {
                let absolute = entry.path();
                let path = absolute
                    .strip_prefix(self.root())
                    .map_err(|source| ReadError::Io {
                        path: absolute.to_owned(),
                        source: std::io::Error::other(source),
                    })?;
                if !selector.is_match(path) {
                    continue;
                }
                let name = path
                    .to_str()
                    .ok_or_else(|| Error::NonUtf8Path(path.to_owned()))?;
                files.insert(name.to_owned());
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
