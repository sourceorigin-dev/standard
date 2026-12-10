//! The repository's justfile, as `just --dump --dump-format json` describes
//! it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;

use super::{Finding, Repository};
use crate::check_changed::{Modules, Workflow as CheckChangedWorkflow};
use crate::shell::{Command, Word};
use crate::workspace::{CommandError, JUSTFILE, JustDumpError, Workspace};

/// The CI workflow, from the repository's root.
const CI: &str = ".github/workflows/ci.yml";

/// The justfile's recipes, or a module's.
#[derive(Debug, Deserialize)]
pub(super) struct Justfile {
    /// The recipe `just` alone runs.
    pub(super) first: Option<String>,
    pub(super) recipes: BTreeMap<String, Recipe>,
    /// Its modules, by name.
    #[serde(default)]
    modules: BTreeMap<String, Justfile>,
}

/// A recipe.
#[derive(Debug, Deserialize)]
pub(super) struct Recipe {
    /// Each line, as fragments: text, or an interpolation.
    body: Vec<Vec<serde_json::Value>>,
    pub(super) dependencies: Vec<Dependency>,
    pub(super) parameters: Vec<Parameter>,
}

/// A recipe another runs first.
#[derive(Debug, Deserialize)]
pub(super) struct Dependency {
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

    /// Whether the recipe at `path`, such as `rust::lint`, runs a command
    /// `runs` matches, in its body, a dependency, or a recipe its body runs
    /// with `just`, even behind another command, as in `nix develop
    /// --command just build`, following modules, as in `just rust lint`.
    pub(super) fn reaches(&self, path: &str, runs: impl Fn(&Command<'_>) -> bool) -> bool {
        self.reaches_from(path, &runs, &mut BTreeSet::new())
    }

    /// [`Justfile::reaches`], skipping the paths in `seen`, and adding each
    /// it reads.
    fn reaches_from(
        &self,
        path: &str,
        runs: &impl Fn(&Command<'_>) -> bool,
        seen: &mut BTreeSet<String>,
    ) -> bool {
        let Some(found) = self.recipe(path) else {
            return false;
        };
        if !seen.insert(path.to_owned()) {
            return false;
        }
        let module = path.rsplit_once("::").map(|(module, _)| module);
        let body = found.script();
        let commands = Command::script(&body);
        let called: Vec<String> = commands
            .iter()
            .filter_map(|command| self.called(command.runs("just")?))
            .collect();
        let dependencies = found.dependencies.iter().map(|dependency| match module {
            Some(module) => format!("{module}::{}", dependency.recipe),
            None => dependency.recipe.clone(),
        });
        commands.iter().any(runs)
            || dependencies
                .chain(called)
                .any(|other| self.reaches_from(&other, runs, seen))
    }

    /// The recipe at `path`, its modules' names and its own joined by `::`.
    fn recipe(&self, path: &str) -> Option<&Recipe> {
        match path.split_once("::") {
            Some((module, rest)) => self.modules.get(module)?.recipe(rest),
            None => self.recipes.get(path),
        }
    }

    /// The path of the recipe `just` runs with `words`, `just` first: the
    /// modules its first unquoted words name, then a recipe of the last, or
    /// that module's first; `None` when a word is neither.
    fn called(&self, words: &[Word<'_>]) -> Option<String> {
        self.path(
            words
                .iter()
                .skip(1)
                .filter(|word| !word.quoted)
                .map(|word| word.text),
        )
    }

    /// The path of the recipe `just` runs with the arguments `words`, as
    /// [`Justfile::called`] reads them.
    fn path<'w>(&self, words: impl IntoIterator<Item = &'w str>) -> Option<String> {
        let mut justfile = self;
        let mut path = Vec::new();
        for word in words {
            if let Some(module) = justfile.modules.get(word) {
                justfile = module;
                path.push(word);
                continue;
            }
            justfile
                .recipes
                .contains_key(word)
                .then(|| path.push(word))?;
            return Some(path.join("::"));
        }
        path.push(justfile.first.as_deref()?);
        Some(path.join("::"))
    }

    /// Its modules and recipes, as `check-changed` reads the recipes a CI
    /// step calls.
    fn modules(&self) -> Modules {
        Modules::new(
            self.modules
                .iter()
                .map(|(name, module)| (name.clone(), module.modules()))
                .collect(),
            self.recipes.keys().cloned(),
        )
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

impl Repository {
    /// Where `just <recipe>` doesn't run `cargo xtask standard <form>`,
    /// which `does`, itself or through a recipe it runs, and where no step
    /// of the CI workflow runs a `just` recipe that does, as `check-changed`
    /// reads the recipes a step calls, each leg of a matrix job apart.
    /// Nothing without a justfile `just` reads, which is another rule's, nor
    /// for a CI workflow that doesn't parse, which is `config-syntax`'s.
    pub(super) fn runs_standard(&self, recipe: &str, form: &str, does: &str) -> Vec<Finding> {
        let Some(justfile) = &self.justfile else {
            return Vec::new();
        };
        let command = format!("cargo xtask standard {form}");
        let runs = ["xtask", "standard", form];
        let reaches = |path: &str| justfile.reaches(path, |command| command.runs_cargo(&runs));
        let mut findings = Vec::new();
        if !justfile.path([recipe]).is_some_and(|path| reaches(&path)) {
            findings.push(Finding {
                path: JUSTFILE.into(),
                line: 1,
                message: format!(
                    "`just {recipe}` doesn't run `{command}`, which {does}: run it in the \
                     `{recipe}` recipe, or in a recipe it runs"
                ),
            });
        }
        let modules = justfile.modules();
        let in_ci = self
            .workflows
            .iter()
            .find(|workflow| workflow.path == Path::new(CI))
            .is_some_and(|ci| {
                CheckChangedWorkflow::recipes(&ci.text, &modules)
                    .iter()
                    .filter_map(|called| justfile.path(called.split(' ')))
                    .any(|called| reaches(&called))
            });
        if !in_ci && !self.unreadable.contains(CI) {
            findings.push(Finding {
                path: CI.into(),
                line: 1,
                message: format!(
                    "no step runs `just {recipe}`, or another recipe running `{command}`, which \
                     {does}: run it in a job"
                ),
            });
        }
        findings
    }
}
