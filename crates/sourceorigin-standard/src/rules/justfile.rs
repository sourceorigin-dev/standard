//! The repository's justfile, as `just --dump --dump-format json` describes
//! it.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::workspace::{CommandError, JustDumpError, Workspace};

/// The justfile's recipes.
#[derive(Debug, Deserialize)]
pub(super) struct Justfile {
    /// The recipe `just` alone runs.
    pub(super) first: Option<String>,
    /// Each recipe, by its name.
    pub(super) recipes: BTreeMap<String, Recipe>,
}

/// A recipe.
#[derive(Debug, Deserialize)]
pub(super) struct Recipe {
    /// Each line, as fragments: text, or an interpolation.
    body: Vec<Vec<serde_json::Value>>,
    /// The recipes it runs first.
    pub(super) dependencies: Vec<Dependency>,
    /// Its parameters.
    pub(super) parameters: Vec<Parameter>,
}

/// A recipe another runs first.
#[derive(Debug, Deserialize)]
pub(super) struct Dependency {
    /// Its name.
    pub(super) recipe: String,
}

/// A recipe's parameter.
#[derive(Debug, Deserialize)]
pub(super) struct Parameter {
    /// `singular`, `plus` or `star`.
    pub(super) kind: String,
    /// Its default, a string unless it is an expression.
    pub(super) default: Option<serde_json::Value>,
}

impl Justfile {
    /// The justfile under `root`: `None` when there is none or `just --dump`
    /// doesn't start or fails on it, which `config-syntax` reports. Any other
    /// [`JustDumpError`] when the dump can't be read, such as JSON that
    /// doesn't fit or output that isn't UTF-8.
    pub(super) fn load(root: &Path) -> Result<Option<Self>, JustDumpError> {
        match Workspace::new(root).just_dump() {
            Err(JustDumpError::Command(
                CommandError::Start { .. } | CommandError::Failed { .. },
            )) => Ok(None),
            dump => dump,
        }
    }

    /// The names of the recipes `name` depends on, in order.
    pub(super) fn dependencies(&self, name: &str) -> Vec<&str> {
        self.recipes.get(name).map_or_else(Vec::new, |recipe| {
            recipe
                .dependencies
                .iter()
                .map(|dependency| dependency.recipe.as_str())
                .collect()
        })
    }
}

impl Recipe {
    /// Its body's lines, each interpolation written `{{…}}`.
    pub(super) fn lines(&self) -> impl Iterator<Item = String> {
        self.body.iter().map(|fragments| {
            fragments
                .iter()
                .map(|fragment| fragment.as_str().unwrap_or("{{…}}"))
                .collect()
        })
    }

    /// Its body, as a script: its lines joined, as [`Recipe::lines`] writes
    /// them.
    pub(super) fn script(&self) -> String {
        self.lines().collect::<Vec<_>>().join("\n")
    }
}
