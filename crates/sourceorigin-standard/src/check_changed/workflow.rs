//! `.github/workflows/ci.yml`, reduced to the `just` recipes its jobs run
//! and how they read the `changes` job's path filters.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use yaml_rust2::{Yaml, YamlLoader};

use super::filters::{self, Filters, Quantifier};
use super::modules::{Called, Modules};
use super::{Error, Names};
use crate::File;
use crate::shell::Command;

/// Where the workflow lives, from the repository's root.
pub(super) const PATH: &str = ".github/workflows/ci.yml";

/// The job that runs paths-filter, whose outputs the other jobs read.
const CHANGES: &str = "changes";

/// The action that matches the changed paths against the filters.
const PATHS_FILTER: &str = "dorny/paths-filter@";

/// What precedes an output's name where an `if:` reads the `changes` job.
const NEEDS: &str = "needs.changes.outputs.";

/// The word a `run:` script's `${{ … }}` expression reads as.
const EXPRESSION: &str = "${{}}";

/// The condition an `if:` may join by `&&` to its outputs, which
/// `check-changed` treats as met.
const NOT_PUSH: &str = "github.event_name != 'push'";

/// The workflow's jobs, and what they read of the `changes` job.
#[derive(Debug)]
pub(super) struct Workflow {
    /// How its paths-filter step combines a filter's patterns.
    pub(super) quantifier: Quantifier,
    /// Each output of the `changes` job, and the filters its expression
    /// reads from the paths-filter step.
    pub(super) outputs: BTreeMap<String, BTreeSet<String>>,
    /// Each job but `changes`, in the workflow's order, a matrix job as one
    /// job per leg.
    pub(super) jobs: Vec<WorkflowJob>,
    /// The justfile's modules, through which its jobs and the table name
    /// their recipes.
    pub(super) modules: Modules,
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
    /// The `changes` outputs its `if:` runs it on, as [`Workflow::gate`]
    /// reads them: none when it runs on every change, as when
    /// [`Workflow::gate`] can't read its `if:`.
    pub(super) outputs: BTreeSet<String>,
    /// The `changes` outputs its `if:` and its steps' `if:`s read.
    pub(super) reads: BTreeSet<String>,
    /// The `just` recipes its steps' `run:` scripts call, in the order they
    /// first appear.
    pub(super) calls: Vec<Call>,
    /// The lines of its `run:` scripts that call no recipe `check-changed`
    /// can read, such as `just ${{ matrix.recipe }}`, a command that is an
    /// expression, such as `${{ matrix.run }}` with no matrix entry holding
    /// `run`, or a `just` run in a `working-directory` other than `.` or
    /// after a `cd` or `pushd`; and its `if:`, as `if: <expression>`, when it
    /// calls a recipe and [`Workflow::gate`] can't read it.
    pub(super) unreadable: Vec<String>,
}

/// A `just` recipe a job runs.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Call {
    /// Its path through the justfile's modules, such as `web test`.
    pub(super) recipe: String,
    /// The `changes` outputs its step's `if:` reads: none when the step
    /// runs whenever the job does, or when another step runs it
    /// unconditionally.
    pub(super) outputs: BTreeSet<String>,
    /// Whether a step passes it arguments, such as `--dry-run`.
    pub(super) arguments: bool,
}

/// The filters whose `changes` outputs a job's or step's `if:` reads, so
/// that it runs when a change matches any of them: none when it runs on
/// every change, or whenever its job does.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Condition(BTreeSet<String>);

impl Condition {
    /// Whether a change matching the filters `matched` runs it.
    pub(super) fn holds(&self, matched: &BTreeSet<String>) -> bool {
        self.0.is_empty() || !self.0.is_disjoint(matched)
    }

    /// Whether `path` alone would run it.
    pub(super) fn covers(&self, filters: &Filters, path: &str) -> bool {
        self.0.is_empty() || self.0.iter().any(|name| filters.matches(name, path))
    }
}

impl fmt::Display for Condition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Names(&self.0).fmt(f)
    }
}

impl Workflow {
    /// When a job or step whose `if:` reads the `changes` outputs `outputs`
    /// runs: on the filters they are built from, leaving out those `changes`
    /// doesn't set.
    pub(super) fn condition(&self, outputs: &BTreeSet<String>) -> Condition {
        Condition(
            outputs
                .iter()
                .filter_map(|output| self.outputs.get(output))
                .flatten()
                .cloned()
                .collect(),
        )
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
        let directory = documents[0]["defaults"]["run"]["working-directory"].as_str();
        let mut workflow_jobs = Vec::new();
        for (id, job) in jobs {
            let Some(id) = id.as_str().filter(|&id| id != CHANGES) else {
                continue;
            };
            let steps = job["steps"].as_vec().map_or_default(Vec::as_slice);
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

    /// The `changes` outputs a job's or step's `if:` runs it on, bare or
    /// inside a `${{ … }}` that is the whole value: those of `needs.changes.outputs.<name> == 'true'` terms
    /// joined by `||`, in parentheses or not, alone or joined by `&&` to
    /// `github.event_name != 'push'`. An empty set for no `if:` or only
    /// `github.event_name != 'push'`; `None` for any other `if:`, which
    /// `check-changed` doesn't evaluate.
    fn gate(expression: &Yaml) -> Option<BTreeSet<String>> {
        let Some(expression) = expression.as_str() else {
            return expression.is_badvalue().then(BTreeSet::new);
        };
        let expression = match expression.strip_prefix("${{") {
            Some(inner) => inner.strip_suffix("}}")?,
            None if expression.contains("${{") => return None,
            None => expression,
        };
        let expression = expression.split_whitespace().collect::<Vec<_>>().join(" ");
        let outputs = match expression.split("&&").map(str::trim).collect::<Vec<_>>()[..] {
            [NOT_PUSH] | [NOT_PUSH, NOT_PUSH] => return Some(BTreeSet::new()),
            [outputs] | [NOT_PUSH, outputs] | [outputs, NOT_PUSH] => outputs,
            _ => return None,
        };
        let outputs = outputs
            .strip_prefix('(')
            .and_then(|outputs| outputs.strip_suffix(')'))
            .unwrap_or(outputs);
        outputs
            .split("||")
            .map(|term| {
                let output = term
                    .trim()
                    .strip_prefix(NEEDS)?
                    .strip_suffix(" == 'true'")?;
                Self::name(output).map(str::to_owned)
            })
            .collect()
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

    /// `text` when it is a whole name, as [`Self::leading_name`] reads one.
    fn name(text: &str) -> Option<&str> {
        let name = Self::leading_name(text);
        (!name.is_empty() && name.len() == text.len()).then_some(name)
    }

    /// The name `text` starts with: its leading ASCII letters, digits, `_`
    /// and `-`, such as `rust` in `rust == 'true'`, or empty when it has none.
    fn leading_name(text: &str) -> &str {
        let end = text
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
            .unwrap_or(text.len());
        &text[..end]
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

    /// The names an expression reads after `prefix`, such as `rust` in
    /// `needs.changes.outputs.rust == 'true'`.
    fn references(expression: &Yaml, prefix: &str) -> BTreeSet<String> {
        let expression = expression.as_str().unwrap_or_default();
        expression
            .match_indices(prefix)
            .map(|(start, _)| Self::leading_name(&expression[start + prefix.len()..]))
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect()
    }
}

impl WorkflowJob {
    /// The job `id` whose YAML is `job`, running `steps` in order through
    /// the justfile's `modules`, with `leg` the matrix entry whose values a
    /// step's `${{ matrix.<key> }}` runs, or [`Yaml::BadValue`] outside a
    /// matrix, and `directory` the `working-directory` its steps run in
    /// unless they give their own. A job whose `if:` [`Workflow::gate`]
    /// can't read runs on every change, but holds that `if:` as unreadable
    /// when it calls a recipe.
    fn new(
        id: String,
        job: &Yaml,
        steps: &[Yaml],
        leg: &Yaml,
        directory: Option<&str>,
        modules: &Modules,
    ) -> Self {
        let gate = Workflow::gate(&job["if"]);
        let mut read = Self {
            id,
            reads: Workflow::references(&job["if"], NEEDS),
            outputs: gate.clone().unwrap_or_default(),
            calls: Vec::new(),
            unreadable: Vec::new(),
        };
        for step in steps {
            read.reads.extend(Workflow::references(&step["if"], NEEDS));
            let Some(run) = step["run"].as_str() else {
                continue;
            };
            let gate = Workflow::gate(&step["if"]).unwrap_or_default();
            let elsewhere = step["working-directory"]
                .as_str()
                .or(directory)
                .is_some_and(|directory| directory != ".");
            match Workflow::matrix_key(run).map(|key| leg[key].as_str()) {
                None => read.read(run, &gate, elsewhere, modules),
                Some(Some(script)) if !elsewhere => read.read(script, &gate, false, modules),
                Some(_) => read.unreadable.push(run.trim().to_owned()),
            }
        }
        if gate.is_none() && !read.calls.is_empty() {
            let expression = job["if"].as_str().unwrap_or_default();
            read.unreadable.push(format!("if: {expression}"));
        }
        read
    }

    /// Adds the `just` recipes `script` calls through `modules`, such as
    /// `lint` in `just lint` or `(just lint)`, `docs` in
    /// `nix develop --command just docs` or `web test` in `just web test`,
    /// each run when the outputs `gate` reads hold, and the lines whose
    /// `just` calls none it can read, whose command is an expression, as in
    /// `make && ${{ matrix.run }}`, or that run `just` outside the
    /// repository's root: after a `cd` or `pushd`, or anywhere when
    /// `elsewhere` is true. Only a `just` that is a command word, as
    /// [`Command::runs`] finds it, calls a recipe: one in quotes, a comment,
    /// a heredoc's body or another command's arguments calls nothing.
    fn read(&mut self, script: &str, gate: &BTreeSet<String>, elsewhere: bool, modules: &Modules) {
        let shell = Workflow::substituted(script);
        let mut elsewhere = elsewhere;
        for command in Command::script(&shell) {
            if ["cd", "pushd"]
                .iter()
                .any(|program| command.runs(program).is_some())
            {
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
                Called::Recipe { path, arguments } if !elsewhere => {
                    self.add(path, arguments, gate);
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

    /// Adds `recipe`, run with `arguments` or not when the outputs
    /// `condition` reads hold: a recipe two steps run holds when either's
    /// condition does, and takes arguments when either passes some.
    fn add(&mut self, recipe: String, arguments: bool, condition: &BTreeSet<String>) {
        let Some(call) = self.calls.iter_mut().find(|call| call.recipe == recipe) else {
            self.calls.push(Call {
                recipe,
                outputs: condition.clone(),
                arguments,
            });
            return;
        };
        call.arguments |= arguments;
        if condition.is_empty() {
            call.outputs.clear();
        } else if !call.outputs.is_empty() {
            call.outputs.extend(condition.iter().cloned());
        }
    }
}
