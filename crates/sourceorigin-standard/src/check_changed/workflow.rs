//! `.github/workflows/ci.yml`, reduced to the `just` recipes its jobs run
//! and how they read the `changes` job's path filters.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use yaml_rust2::{Yaml, YamlLoader};

use super::Error;
use super::expression::{Condition, Source};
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
pub(crate) struct Workflow {
    /// How its paths-filter step combines a filter's patterns.
    pub(super) quantifier: Quantifier,
    /// Each output of the `changes` job, by its name in lower case, as
    /// GitHub looks it up ignoring case.
    pub(super) outputs: BTreeMap<String, Output>,
    /// The paths-filter step's `if:`, as `if: <expression>`, when it may
    /// not run on a ready pull request, which leaves the outputs unset.
    pub(super) filter_if: Option<String>,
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
    /// Its name, as `changes` spells it.
    pub(super) name: String,
    /// Its definition, as `changes` gives it, such as
    /// `${{ steps.filter.outputs.rust == 'true' }}`.
    pub(super) definition: String,
    /// The filters on which it is `'true'`, as [`Source::output`] reads its
    /// definition: `None` when it can't.
    pub(super) condition: Option<Condition>,
    /// Whether GitHub evaluates its definition without an error, as
    /// [`Source::safe`] reads it: else `changes` fails.
    pub(super) safe: bool,
    /// The filters its definition names, as it spells them.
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
    /// The `changes` outputs its `if:` runs it on, as [`Workflow::gate`]
    /// reads it: on every change when it can't.
    pub(super) gate: Condition,
    /// Whether it needs `changes`, whose every output must then evaluate.
    pub(super) needs_changes: bool,
    /// The `changes` outputs its `if:` and its steps' `if:`s read, as they
    /// spell them.
    pub(super) reads: BTreeSet<String>,
    /// The `just` recipes its steps' `run:` scripts call, one per call in
    /// order, so a recipe two steps run appears twice.
    pub(super) calls: Vec<Call>,
    /// The lines of its `run:` scripts that call no recipe `check-changed`
    /// can read, such as `just ${{ matrix.recipe }}`, a command that is an
    /// expression, such as `${{ matrix.run }}` with no matrix entry holding
    /// `run`, or a `just` run in a `working-directory` other than `.` or
    /// after a `cd` or `pushd`; and, when it calls a recipe, its `if:` or a
    /// step's that calls one, as `if: <expression>`, which
    /// [`Workflow::gate`] can't read, a job it needs other than a `changes`
    /// that always runs, as `needs: <job>`, or its or the step's
    /// `continue-on-error:` other than `false`.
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

    /// The path of each recipe the jobs of the workflow `yaml` call through
    /// `modules`, such as `web test`, each leg of a matrix job apart, as
    /// `check-changed` reads them: none when `yaml` doesn't parse.
    pub(crate) fn recipes(yaml: &str, modules: &Modules) -> Vec<String> {
        let documents = YamlLoader::load_from_str(yaml).unwrap_or_default();
        documents
            .first()
            .map(|document| WorkflowJob::read_all(document, false, modules))
            .into_iter()
            .flatten()
            .flat_map(|job| job.calls)
            .map(|call| call.recipe)
            .collect()
    }

    /// Parses a workflow whose `changes` job runs paths-filter on
    /// `.github/filters.yml`, reading its recipes through `modules`.
    pub(super) fn parse(yaml: &str, modules: Modules) -> Result<Self, Error> {
        let documents =
            YamlLoader::load_from_str(yaml).map_err(|source| Error::Yaml { file: PATH, source })?;
        let document = documents
            .first()
            .filter(|document| document["jobs"].as_hash().is_some())
            .ok_or(Error::Shape {
                file: PATH,
                expected: "a map of jobs",
            })?;
        let changes = &document["jobs"][CHANGES];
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
        let filter_if = (Self::gate(&step["if"], None).0 != Some(Condition::Always))
            .then(|| format!("if: {}", Self::scalar(&step["if"])));
        let changes_runs = Self::gate(&changes["if"], None).0 == Some(Condition::Always)
            && Self::needs(changes).is_empty();
        let filter_prefix = format!("steps.{id}.outputs.");
        let outputs = changes["outputs"]
            .as_hash()
            .into_iter()
            .flatten()
            .filter_map(|(name, definition)| {
                let name = name.as_str()?;
                let definition = Self::scalar(definition);
                let source = Source::new(&definition);
                let output = Output {
                    name: name.to_owned(),
                    condition: source.output(&filter_prefix),
                    safe: source.safe(),
                    filters: source.reads(&filter_prefix),
                    definition: definition.clone(),
                };
                Some((name.to_ascii_lowercase(), output))
            })
            .collect();
        let workflow_jobs = WorkflowJob::read_all(document, changes_runs, &modules);
        Ok(Self {
            quantifier,
            outputs,
            filter_if,
            jobs: workflow_jobs,
            modules,
        })
    }

    /// The `changes` outputs a job's or step's `if:` runs it on, as
    /// [`Source::condition`] reads it with `prefix`, and the outputs it
    /// names, as [`Source::reads`] finds them: [`Condition::Always`] with no
    /// `if:`, `None` for one that isn't a string.
    fn gate(expression: &Yaml, prefix: Option<&str>) -> (Option<Condition>, BTreeSet<String>) {
        match expression.as_str() {
            Some(text) => {
                let source = Source::new(text);
                (source.condition(prefix), source.reads(NEEDS))
            }
            None => (
                expression.is_badvalue().then_some(Condition::Always),
                BTreeSet::new(),
            ),
        }
    }

    /// The jobs `job` needs, by their keys.
    fn needs(job: &Yaml) -> Vec<&str> {
        let needs = &job["needs"];
        needs
            .as_str()
            .into_iter()
            .chain(
                needs
                    .as_vec()
                    .into_iter()
                    .flatten()
                    .filter_map(Yaml::as_str),
            )
            .collect()
    }

    /// The `continue-on-error:` of a job or step `item`, as
    /// `continue-on-error: <value>`, unless it is missing or `false`: a
    /// failure there doesn't stop what follows in CI as it does here.
    fn continues(item: &Yaml) -> Option<String> {
        let value = &item["continue-on-error"];
        (!value.is_badvalue() && *value != Yaml::Boolean(false))
            .then(|| format!("continue-on-error: {}", Self::scalar(value)))
    }

    /// `yaml` as written when it is a scalar, such as `false` for
    /// `if: false`; empty otherwise.
    fn scalar(yaml: &Yaml) -> String {
        match yaml {
            Yaml::String(text) | Yaml::Real(text) => text.clone(),
            Yaml::Integer(number) => number.to_string(),
            Yaml::Boolean(value) => value.to_string(),
            _ => String::new(),
        }
    }

    /// The expression inside `text` when it is only `${{ <expression> }}`,
    /// with nothing around it.
    fn wrapped(text: &str) -> Option<&str> {
        text.strip_prefix("${{")?.strip_suffix("}}")
    }

    /// The matrix key a `run:` script that is only `${{ matrix.<key> }}`
    /// runs, such as `run` for `${{ matrix.run }}`.
    fn matrix_key(script: &str) -> Option<&str> {
        Self::name(
            Self::wrapped(script.trim())?
                .trim()
                .strip_prefix("matrix.")?,
        )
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
    /// Each job but `changes` of the workflow `document`, a matrix job as
    /// one job per leg, as [`WorkflowJob::new`] reads it, with
    /// `changes_runs` whether `changes` runs on every ready pull request.
    fn read_all(document: &Yaml, changes_runs: bool, modules: &Modules) -> Vec<Self> {
        let directory = document["defaults"]["run"]["working-directory"].as_str();
        let mut workflow_jobs = Vec::new();
        for (id, job) in document["jobs"].as_hash().into_iter().flatten() {
            let Some(id) = id.as_str().filter(|&id| id != CHANGES) else {
                continue;
            };
            let steps = job["steps"].as_vec().map_or_default(Vec::as_slice);
            let directory = job["defaults"]["run"]["working-directory"]
                .as_str()
                .or(directory);
            let key = steps
                .iter()
                .find_map(|step| Workflow::matrix_key(step["run"].as_str()?));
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
                            changes_runs,
                            steps,
                            entry,
                            directory,
                            modules,
                        ));
                    }
                }
                _ => workflow_jobs.push(WorkflowJob::new(
                    id.to_owned(),
                    job,
                    changes_runs,
                    steps,
                    &Yaml::BadValue,
                    directory,
                    modules,
                )),
            }
        }
        workflow_jobs
    }

    /// The job `id` whose YAML is `job`, running `steps` in order through
    /// the justfile's `modules`, with `leg` the matrix entry whose values a
    /// step's `${{ matrix.<key> }}` runs, or [`Yaml::BadValue`] outside a
    /// matrix, and `directory` the `working-directory` its steps run in
    /// unless they give their own. Its `if:` and its steps' read the
    /// `changes` outputs only when it needs `changes`, which `changes_runs`
    /// says runs on every ready pull request. A job or step whose `if:` it
    /// can't read, or a job needing another job, whose order and outcome it
    /// doesn't plan, runs on every change, but holds the line it can't read
    /// as unreadable when it, or that step, calls a recipe.
    fn new(
        id: String,
        job: &Yaml,
        changes_runs: bool,
        steps: &[Yaml],
        leg: &Yaml,
        directory: Option<&str>,
        modules: &Modules,
    ) -> Self {
        let needs = Workflow::needs(job);
        let needs_changes = needs.iter().any(|need| need.eq_ignore_ascii_case(CHANGES));
        let prefix = needs_changes.then_some(NEEDS);
        let (gate, reads) = Workflow::gate(&job["if"], prefix);
        let mut lines: Vec<String> = if gate.is_none() {
            vec![format!("if: {}", Workflow::scalar(&job["if"]))]
        } else {
            needs
                .iter()
                .find(|need| !need.eq_ignore_ascii_case(CHANGES) || !changes_runs)
                .map(|need| format!("needs: {need}"))
                .into_iter()
                .collect()
        };
        lines.extend(Workflow::continues(job));
        let mut read = Self {
            id,
            needs_changes,
            reads,
            gate: gate.unwrap_or(Condition::Always),
            calls: Vec::new(),
            unreadable: Vec::new(),
        };
        for step in steps {
            let (gate, reads) = Workflow::gate(&step["if"], prefix);
            read.reads.extend(reads);
            let Some(run) = step["run"].as_str() else {
                continue;
            };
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
            if read.calls.len() > calls {
                if gate.is_none() {
                    let expression = Workflow::scalar(&step["if"]);
                    read.unreadable.push(format!("if: {expression}"));
                }
                read.unreadable.extend(Workflow::continues(step));
            }
        }
        if !read.calls.is_empty() {
            read.unreadable.extend(lines);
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
