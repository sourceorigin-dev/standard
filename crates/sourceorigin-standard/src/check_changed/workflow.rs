//! `.github/workflows/ci.yml`, reduced to how its jobs read the `changes`
//! job's path filters.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use yaml_rust2::{Yaml, YamlLoader};

use super::filters::{self, Quantifier};
use super::modules::Modules;
use super::{Error, Filter, Names, Recipe};
use crate::shell::Command;

/// Where the workflow lives, from the repository's root.
pub(super) const PATH: &str = ".github/workflows/ci.yml";

/// The job that runs paths-filter, whose outputs the other jobs read.
pub(super) const CHANGES: &str = "changes";

/// The action that matches the changed paths against the filters.
const PATHS_FILTER: &str = "dorny/paths-filter@";

/// What the workflow's jobs read of the `changes` job.
#[derive(Debug)]
pub(super) struct Workflow {
    /// How its paths-filter step combines a filter's patterns.
    pub(super) quantifier: Quantifier,
    /// Each output of the `changes` job, and the filters its expression
    /// reads from the paths-filter step.
    pub(super) outputs: BTreeMap<String, BTreeSet<String>>,
    /// Each job, by its key.
    pub(super) jobs: BTreeMap<String, WorkflowJob>,
    /// The justfile's modules, through which its jobs and the table name
    /// their recipes.
    pub(super) modules: Modules,
}

/// What check-changed reads of one job.
#[derive(Debug, Default)]
pub(super) struct WorkflowJob {
    /// The `changes` outputs its `if:` reads.
    pub(super) outputs: BTreeSet<String>,
    /// The `just` recipes its `run:` scripts call, matrix entries included,
    /// each as its path through the justfile's modules, such as `web test`,
    /// with the `changes` outputs its step's `if:` reads: none when the step
    /// runs whenever the job does, or when another step runs it
    /// unconditionally.
    pub(super) recipes: BTreeMap<String, BTreeSet<String>>,
}

/// The filters whose `changes` outputs a step's `if:` reads, so that it
/// runs when a change matches any of them: none when it runs whenever its
/// job does.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Condition(BTreeSet<String>);

impl Condition {
    /// Whether a change matching `matched` runs the step.
    pub(super) fn holds<F: Filter>(&self, matched: &BTreeSet<F>) -> bool {
        self.0.is_empty() || matched.iter().any(|filter| self.0.contains(filter.name()))
    }
}

impl fmt::Display for Condition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Names(&self.0).fmt(f)
    }
}

impl Workflow {
    /// The filters the `changes` outputs `outputs` are built from, leaving
    /// out those `changes` doesn't set.
    pub(super) fn filters(&self, outputs: &BTreeSet<String>) -> BTreeSet<String> {
        outputs
            .iter()
            .filter_map(|output| self.outputs.get(output))
            .flatten()
            .cloned()
            .collect()
    }

    /// When the step that runs `recipe` in the job `job` runs, by its `if:`.
    pub(super) fn condition(&self, job: &str, recipe: &Recipe) -> Condition {
        let outputs = recipe
            .just(&self.modules)
            .and_then(|path| self.jobs.get(job)?.recipes.get(&path))
            .map_or_default(|outputs| self.filters(outputs));
        Condition(outputs)
    }

    /// Loads the workflow under `root`, and the modules of its justfile.
    pub(super) fn load(root: &Path) -> Result<Self, Error> {
        let path = root.join(PATH);
        let yaml = std::fs::read_to_string(&path).map_err(|source| Error::Read { path, source })?;
        Self::parse(&yaml, Modules::load(root)?)
    }

    /// Parses a workflow whose `changes` job runs paths-filter on
    /// `.github/filters.yml`, reading its recipes through `modules`.
    pub(super) fn parse(yaml: &str, modules: Modules) -> Result<Self, Error> {
        let documents =
            YamlLoader::load_from_str(yaml).map_err(|source| Error::Yaml { file: PATH, source })?;
        let jobs = documents
            .first()
            .and_then(|document| document["jobs"].as_hash())
            .ok_or(Error::Shape {
                file: PATH,
                expected: "a map of jobs",
            })?;
        let changes = &documents[0]["jobs"][CHANGES];
        let step = changes["steps"]
            .as_vec()
            .into_iter()
            .flatten()
            .find(|step| {
                step["uses"]
                    .as_str()
                    .is_some_and(|uses| uses.starts_with(PATHS_FILTER))
            })
            .ok_or(Error::Shape {
                file: PATH,
                expected: "a `changes` job with a dorny/paths-filter step",
            })?;
        let id = step["id"].as_str().ok_or(Error::Shape {
            file: PATH,
            expected: "an `id` on the paths-filter step, which the `changes` outputs read",
        })?;
        if step["with"]["filters"].as_str() != Some(filters::PATH) {
            return Err(Error::InlineFilters);
        }
        let quantifier = match step["with"]["predicate-quantifier"].as_str() {
            Some(input) => Quantifier::parse(input)?,
            None => Quantifier::default(),
        };
        let filter_prefix = format!("steps.{id}.outputs.");
        let outputs = changes["outputs"]
            .as_hash()
            .into_iter()
            .flatten()
            .filter_map(|(name, expression)| {
                Some((
                    name.as_str()?.to_owned(),
                    Self::references(expression, &filter_prefix),
                ))
            })
            .collect();
        let jobs = jobs
            .iter()
            .filter_map(|(id, job)| {
                let mut recipes = BTreeMap::new();
                for (_, node) in job.as_hash().into_iter().flatten() {
                    Self::recipes(node, &modules, &mut recipes);
                }
                Some((
                    id.as_str()?.to_owned(),
                    WorkflowJob {
                        outputs: Self::references(&job["if"], "needs.changes.outputs."),
                        recipes,
                    },
                ))
            })
            .collect();
        Ok(Self {
            quantifier,
            outputs,
            jobs,
            modules,
        })
    }

    /// Adds the `just` recipes the `run:` scripts anywhere in `node` call,
    /// through `modules`, such as `lint` in `just lint`, `docs` in
    /// `nix develop --command just docs` or `web test` in `just web test`,
    /// each with the `changes` outputs the `if:` beside its `run:` reads. A
    /// `just` in quotes, a comment or a heredoc's body calls nothing.
    fn recipes(node: &Yaml, modules: &Modules, recipes: &mut BTreeMap<String, BTreeSet<String>>) {
        match node {
            Yaml::Hash(entries) => {
                let condition = Self::gate(&node["if"]);
                for (key, value) in entries {
                    match (key.as_str(), value.as_str()) {
                        (Some("run"), Some(script)) => {
                            for command in Command::script(script) {
                                let words: Vec<&str> =
                                    command.words().iter().map(|word| word.text).collect();
                                let called = words
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, word)| **word == "just")
                                    .filter_map(|(at, _)| modules.path(&words[at + 1..]));
                                for recipe in called {
                                    Self::add(recipes, recipe, &condition);
                                }
                            }
                        }
                        _ => Self::recipes(value, modules, recipes),
                    }
                }
            }
            Yaml::Array(items) => {
                for item in items {
                    Self::recipes(item, modules, recipes);
                }
            }
            _ => {}
        }
    }

    /// Adds `recipe`, run when `condition` holds, to `recipes`: a recipe two
    /// steps run holds when either's condition does.
    fn add(
        recipes: &mut BTreeMap<String, BTreeSet<String>>,
        recipe: String,
        condition: &BTreeSet<String>,
    ) {
        match recipes.entry(recipe) {
            Entry::Vacant(entry) => {
                entry.insert(condition.clone());
            }
            Entry::Occupied(mut entry) if !entry.get().is_empty() => {
                if condition.is_empty() {
                    entry.get_mut().clear();
                } else {
                    entry.get_mut().extend(condition.iter().cloned());
                }
            }
            Entry::Occupied(_) => {}
        }
    }

    /// The `changes` outputs a step's `if:` runs it on, when it is only
    /// `needs.changes.outputs.<name> == 'true'` terms joined by `||`; none,
    /// so that the step runs whenever its job does, for any other `if:`,
    /// which `check-changed` doesn't evaluate.
    fn gate(expression: &Yaml) -> BTreeSet<String> {
        let prefix = "needs.changes.outputs.";
        let outputs = Self::references(expression, prefix);
        let gated = expression
            .as_str()
            .unwrap_or_default()
            .split("||")
            .all(|term| {
                let term = term.split_whitespace().collect::<Vec<_>>().join(" ");
                outputs
                    .iter()
                    .any(|output| term == format!("{prefix}{output} == 'true'"))
            });
        if gated { outputs } else { BTreeSet::new() }
    }

    /// The names an expression reads after `prefix`, such as `rust` in
    /// `needs.changes.outputs.rust == 'true'`.
    fn references(expression: &Yaml, prefix: &str) -> BTreeSet<String> {
        let expression = expression.as_str().unwrap_or_default();
        expression
            .match_indices(prefix)
            .map(|(start, _)| {
                expression[start + prefix.len()..]
                    .chars()
                    .take_while(|&c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                    .collect::<String>()
            })
            .filter(|name| !name.is_empty())
            .collect()
    }
}
