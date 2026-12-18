//! The text files the rules read line by line, such as justfiles and
//! workflows.

use std::path::PathBuf;

use super::Error;
use super::Files;
use super::config_syntax::Unreadable;
use crate::shell::{Command, Scan};

/// A file's text.
pub(super) struct TextFile {
    /// From the repository's root.
    pub(super) path: PathBuf,
    pub(super) text: String,
}

impl TextFile {
    /// Every file in `inventory` matching any of
    /// `patterns` that is UTF-8 text; `unreadable` records the others.
    pub(super) fn load_all(
        inventory: &Files<'_>,
        patterns: &[&str],
        unreadable: &mut Unreadable,
    ) -> Result<Vec<Self>, Error> {
        let mut files = Vec::new();
        for path in inventory.matching(patterns)? {
            let path = PathBuf::from(path);
            if let Some(text) = unreadable.text(inventory.root, &path)? {
                files.push(Self { path, text });
            }
        }
        Ok(files)
    }

    /// The commands of its indented lines, a justfile's recipe bodies.
    pub(super) fn recipe_commands(&self) -> Vec<Command<'_>> {
        let lines: Vec<&str> = self.text.lines().collect();
        Command::read(&self.text, |line| {
            lines[line - 1]
                .starts_with([' ', '\t'])
                .then_some(Scan::LINE)
        })
    }
}
