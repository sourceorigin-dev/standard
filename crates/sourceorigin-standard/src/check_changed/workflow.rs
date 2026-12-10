//! `.github/workflows/ci.yml`, reduced to the `just` recipes its jobs run
//! and how they read the `changes` job's path filters.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use yaml_rust2::{Yaml, YamlLoader};

use super::Error;
use super::expression::{Condition, Expression};
use super::filters::{self, Quantifier};
use super::modules::{Called, Modules};
use crate::File;
use crate::shell::Command;

/// Where the workflow lives, from the repository's root.
pub(super) const PATH: &str = ".github/workflows/ci.yml";

/// The job that runs paths-filter, whose outputs the other jobs read.
pub(super) const CHANGES: &str = "changes";

/// The action that matches the changed paths against the filters.
const PATHS_FILTER: &str = "dorny/paths-filter@";

/// What precedes an output's name where an `if:` reads the `changes` job.
const NEEDS: &str = "needs.changes.outputs.";

/// The word a `run:` script's `${{ … }}` expression reads as.
const EXPRESSION: &str = "${{}}";

/// The workflow's jobs, and what they read of the `changes` job.
#[derive(Debug)]
pub(super) struct Workflow {
    /// How its paths-filter step combines a filter's patterns.
    pub(super) quantifier: Quantifier,
    /// Each output of the `changes` job, by its name.
    pub(super) outputs: BTreeMap<String, Output>,
    /// Each job but `changes`, in the workflow's order, a matrix job as one
    /// job per leg.
    pub(super) jobs: Vec<WorkflowJob>,
    /// The justfile's modules, through which its jobs and the table name
    /// their recipes.
    pub(super) modules: Modules,
}

/// An output of the `changes` job.
#[derive(Debug)]
pub(super) struct Output {
    /// Its definition, as `changes` gives it, such as
    /// `${{ steps.filter.outputs.rust == 'true' }}`.
    pub(super) definition: String,
    /// The filters on which it is `'true'`, as [`Expression::condition`]
    /// reads its definition: `None` when it can't.
    pub(super) condition: Option<Condition>,
    /// The filters its definition names.
    pub(super) filters: BTreeSet<String>,
}

/// What check-changed reads of one job, or of one leg of a matrix job: a
/// job whose step runs `${{ matrix.<key> }}`, and whose matrix is only a
/// non-empty `include`, runs, in parallel, one leg per entry, each running
/// that entry's `<key>`.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct WorkflowJob {
    /// Its key under `jobs:`, and a leg's name after it, such as
    /// `rust (lint)`: the entry's `name`, else the first line of its script
    /// that isn't blank, else its position, as when two legs share a name.
    pub(super) id: String,
    /// The `changes` outputs it runs on, as [`Workflow::reach`] reads its
    /// `if:` and those of the jobs it needs: on every change when it can't.
    pub(super) gate: Condition,
    /// The `changes` outputs its `if:` and its steps' `if:`s read.
    pub(super) reads: BTreeSet<String>,
    /// The `just` recipes its steps' `run:` scripts call, one per call in order, so a recipe two
    /// steps run appears twice.
    pub(super) calls: Vec<Call>,
    /// The lines of its `run:` scripts that call no recipe `check-changed`
    /// can read, such as `just ${{ matrix.recipe }}`, a command that is an
    /// expression, such as `${{ matrix.run }}` with no matrix entry holding
    /// `run`, or a `just` run in a `working-directory` other than `.` or
    /// after a `cd` or `pushd`; and, when it calls a recipe, its `if:` or a
    /// step's that calls one, as `if: <expression>`, which
    /// [`Workflow::gate`] can't read, or a job it needs, as `needs: <job>`,
    /// which [`Workflow::reach`] can't.
    pub(super) unreadable: Vec<String>,
}

/// A call of a `just` recipe in a job's step.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Call {
    /// Its path through the justfile's modules, such as `web test`.
    pub(super) recipe: String,
    /// The `changes` outputs its step runs on, as [`Workflow::gate`] reads
    /// its `if:`: on every change when the step has none, or when
    /// [`Workflow::gate`] can't read it.
    pub(super) gate: Condition,
    /// Whether the step passes it arguments, such as `--dry-run`.
    pub(super) arguments: bool,
}

impl Workflow {
    /// When a job or step that runs on the `changes` outputs `gate` runs:
    /// on the filters their definitions hold on, leaving out those `changes`
    /// doesn't set or whose definition can't be read.
    pub(super) fn condition(&self, gate: &Condition) -> Condition {
        match gate {
            Condition::Any(outputs) => outputs
                .iter()
                .filter_map(|output| self.outputs.get(output)?.condition.clone())
                .fold(Condition::Never, Condition::or),
            Condition::Always | Condition::Never => gate.clone(),
        }
    }

    /// Loads the workflow under `root`, and the modules of its justfile.
    pub(super) fn load(root: &Path) -> Result<Self, Error> {
        let yaml = File(&root.join(PATH)).required_text()?;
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
        let all = &documents[0]["jobs"];
        let changes = &all[CHANGES];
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
            .filter_map(|(name, definition)| {
                let definition = definition.as_str().unwrap_or_default();
                let output = Output {
                    definition: definition.to_owned(),
                    condition: Self::expression(definition)
                        .and_then(|inner| Expression::new(inner).condition(&filter_prefix)),
                    filters: Expression::new(definition).reads(&filter_prefix),
                };
                Some((name.as_str()?.to_owned(), output))
            })
            .collect();
        let directory = documents[0]["defaults"]["run"]["working-directory"].as_str();
        let mut workflow_jobs = Vec::new();
        for (id, job) in jobs {
            let Some(id) = id.as_str().filter(|&id| id != CHANGES) else {
                continue;
            };
            let steps = job["steps"].as_vec().map_or_default(Vec::as_slice);
            let gate = Self::reach(all, job, jobs.len());
            let directory = job["defaults"]["run"]["working-directory"]
                .as_str()
                .or(directory);
            let key = steps
                .iter()
                .find_map(|step| Self::matrix_key(step["run"].as_str()?));
            let matrix = &job["strategy"]["matrix"];
            let entries = matrix["include"].as_vec().filter(|entries| {
                !entries.is_empty() && matrix.as_hash().is_some_and(|matrix| matrix.len() == 1)
            });
            match (key, entries) {
                (Some(key), Some(entries)) => {
                    let names: Vec<&str> = entries
                        .iter()
                        .map(|entry| {
                            entry["name"]
                                .as_str()
                                .into_iter()
                                .chain(entry[key].as_str().into_iter().flat_map(str::lines))
                                .map(str::trim)
                                .find(|name| !name.is_empty())
                                .unwrap_or_default()
                        })
                        .collect();
                    for (index, (entry, &name)) in entries.iter().zip(&names).enumerate() {
                        let unique = !name.is_empty()
                            && names.iter().filter(|&&other| other == name).count() == 1;
                        let name = if unique {
                            name.to_owned()
                        } else {
                            (index + 1).to_string()
                        };
                        workflow_jobs.push(WorkflowJob::new(
                            format!("{id} ({name})"),
                            job,
                            gate.clone(),
                            steps,
                            entry,
                            directory,
                            &modules,
                        ));
                    }
                }
                _ => workflow_jobs.push(WorkflowJob::new(
                    id.to_owned(),
                    job,
                    gate,
                    steps,
                    &Yaml::BadValue,
                    directory,
                    &modules,
                )),
            }
        }
        Ok(Self {
            quantifier,
            outputs,
            jobs: workflow_jobs,
            modules,
        })
    }

    /// The `changes` outputs a job's or step's `if:` runs it on, as [`Expression::condition`] reads
    /// it, bare or inside a `${{ … }}` that is the whole value: [`Condition::Always`] with no
    /// `if:`, `None` for one that isn't a string or has text around its `${{ … }}`.
    fn gate(expression: &Yaml) -> Option<Condition> {
        let Some(expression) = expression.as_str() else {
            return expression.is_badvalue().then_some(Condition::Always);
        };
        let expression = match expression.strip_prefix("${{") {
            Some(inner) => inner.strip_suffix("}}")?,
            None if expression.contains("${{") => return None,
            None => expression,
        };
        Expression::new(expression).condition(NEEDS)
    }

    /// The `changes` outputs `job` in `jobs` runs on: those its `if:` runs it on, as [`Self::gate`]
    /// reads it, joined by [`Condition::and`] with those of each job it needs, as GitHub skips a
    /// job whose need it skipped. `Err` with the line `check-changed` can't read: `if:
    /// <expression>` for its own `if:`, or `needs: <job>` for a job it needs that is missing, needs
    /// others more than `depth` deep, has an `if:` or need it can't read, or whose outputs no
    /// [`Condition`] can join to its own.
    fn reach(jobs: &Yaml, job: &Yaml, depth: usize) -> Result<Condition, String> {
        let mut gate = Self::gate(&job["if"])
            .ok_or_else(|| format!("if: {}", job["if"].as_str().unwrap_or_default()))?;
        let needs = &job["needs"];
        for need in needs.as_str().into_iter().chain(
            needs
                .as_vec()
                .into_iter()
                .flatten()
                .filter_map(Yaml::as_str),
        ) {
            let needed = &jobs[need];
            gate = Some(needed)
                .filter(|needed| !needed.is_badvalue() && depth > 0)
                .and_then(|needed| Self::reach(jobs, needed, depth - 1).ok())
                .and_then(|needed| gate.and(needed))
                .ok_or_else(|| format!("needs: {need}"))?;
        }
        Ok(gate)
    }

    /// The `changes` outputs an `if:` names, as [`Expression::reads`] finds
    /// them.
    fn reads(expression: &Yaml) -> BTreeSet<String> {
        Expression::new(expression.as_str().unwrap_or_default()).reads(NEEDS)
    }

    /// The expression inside `text` when it is only `${{ <expression> }}`.
    fn expression(text: &str) -> Option<&str> {
        let expression = text.trim().strip_prefix("${{")?.strip_suffix("}}")?;
        Some(expression.trim())
    }

    /// The matrix key a `run:` script that is only `${{ matrix.<key> }}`
    /// runs, such as `run` for `${{ matrix.run }}`.
    fn matrix_key(script: &str) -> Option<&str> {
        Self::name(Self::expression(script)?.strip_prefix("matrix.")?)
    }

    /// `text` when it is a whole name: ASCII letters, digits, `_` and `-`.
    fn name(text: &str) -> Option<&str> {
        (!text.is_empty()
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .then_some(text)
    }

    /// `script` as the shell reads it once GitHub substitutes its
    /// expressions: each `${{ … }}` within a line as the one word
    /// [`EXPRESSION`], whatever spaces, quotes or operators it holds.
    fn substituted(script: &str) -> String {
        let mut substituted = String::with_capacity(script.len());
        for line in script.lines() {
            let mut rest = line;
            while let Some(start) = rest.find("${{")
                && let Some(end) = rest[start..].find("}}")
            {
                substituted.push_str(&rest[..start]);
                substituted.push_str(EXPRESSION);
                rest = &rest[start + end + 2..];
            }
            substituted.push_str(rest);
            substituted.push('\n');
        }
        substituted
    }
}

impl WorkflowJob {
    /// The job `id` whose YAML is `job`, running on `gate`, as [`Workflow::reach`] reads it, and
    /// `steps` in order through the justfile's `modules`, with `leg` the matrix entry whose values
    /// a step's `${{ matrix.<key> }}` runs, or [`Yaml::BadValue`] outside a matrix, and `directory`
    /// the `working-directory` its steps run in unless they give their own. A job whose `gate` is
    /// `Err`, or a step whose `if:` can't be read, runs on every change, but holds the line it
    /// can't read as unreadable when it, or that step, calls a recipe.
    fn new(
        id: String,
        job: &Yaml,
        gate: Result<Condition, String>,
        steps: &[Yaml],
        leg: &Yaml,
        directory: Option<&str>,
        modules: &Modules,
    ) -> Self {
        let (gate, line) = match gate {
            Ok(gate) => (gate, None),
            Err(line) => (Condition::Always, Some(line)),
        };
        let mut read = Self {
            id,
            reads: Workflow::reads(&job["if"]),
            gate,
            calls: Vec::new(),
            unreadable: Vec::new(),
        };
        for step in steps {
            read.reads.extend(Workflow::reads(&step["if"]));
            let Some(run) = step["run"].as_str() else {
                continue;
            };
            let gate = Workflow::gate(&step["if"]);
            let elsewhere = step["working-directory"]
                .as_str()
                .or(directory)
                .is_some_and(|directory| directory != ".");
            let calls = read.calls.len();
            let condition = gate.clone().unwrap_or(Condition::Always);
            match Workflow::matrix_key(run).map(|key| leg[key].as_str()) {
                None => read.read(run, &condition, elsewhere, modules),
                Some(Some(script)) if !elsewhere => read.read(script, &condition, false, modules),
                Some(_) => read.unreadable.push(run.trim().to_owned()),
            }
            if gate.is_none() && read.calls.len() > calls {
                let expression = step["if"].as_str().unwrap_or_default();
                read.unreadable.push(format!("if: {expression}"));
            }
        }
        if !read.calls.is_empty() {
            read.unreadable.extend(line);
        }
        read
    }

    /// Adds a call of each `just` recipe `script` calls through `modules`,
    /// as [`Command::runs`] finds them, such as `docs` in
    /// `nix develop --command just docs`, each run on `gate`, and the lines
    /// whose `just` calls none it can read, whose command is an expression,
    /// as in `make && ${{ matrix.run }}`, or that run `just` outside the
    /// root: after a command that [moves](Command::moves), in a wrapper that
    /// [relocates](Command::relocates) it, or anywhere when `elsewhere` is
    /// true.
    fn read(&mut self, script: &str, gate: &Condition, elsewhere: bool, modules: &Modules) {
        let shell = Workflow::substituted(script);
        let mut elsewhere = elsewhere;
        for command in Command::script(&shell) {
            if command.moves() {
                elsewhere = true;
                continue;
            }
            let called = match command.runs("just") {
                Some(just) => {
                    let words: Vec<&str> = just[1..].iter().map(|word| word.text).collect();
                    modules.call(&words)
                }
                None if command
                    .invocation()
                    .is_some_and(|words| words[0].text.starts_with(EXPRESSION)) =>
                {
                    Called::Unreadable
                }
                None => continue,
            };
            match called {
                Called::Recipe { path, arguments } if !elsewhere && !command.relocates() => {
                    self.calls.push(Call {
                        recipe: path,
                        gate: gate.clone(),
                        arguments,
                    });
                }
                Called::Nothing => {}
                Called::Recipe { .. } | Called::Unreadable => {
                    let line = script.lines().nth(command.words()[0].line - 1);
                    self.unreadable
                        .push(line.unwrap_or_default().trim().to_owned());
                }
            }
        }
    }
}
