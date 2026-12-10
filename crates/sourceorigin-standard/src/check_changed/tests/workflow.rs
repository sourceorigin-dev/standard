use super::super::expression::Condition;
use super::super::filters::{Filters, Quantifier};
use super::super::modules::Modules;
use super::super::workflow::Workflow;
use super::super::{Drift, Error};
use super::{CI, DOC_TEST, FILTERS, LINT, OPENAPI_CHECK, PLAYWRIGHT, set};
use crate::check_changed::{Ci, Recipe, Run};

/// A workflow [`CI`] can follow.
const WORKFLOW: &str = "
on: pull_request
jobs:
  changes:
    outputs:
      rust: ${{ github.event_name != 'pull_request' || steps.filter.outputs.rust == 'true' }}
      deny: ${{ github.event_name != 'pull_request' || steps.filter.outputs.deny == 'true' }}
      ui: ${{ steps.filter.outputs.ui == 'true' && !github.event.pull_request.draft }}
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7
      - id: filter
        uses: dorny/paths-filter@ceb8a2b8f2d89434be7ff52d3de7ec3738c5cc9d # v4.0.3
        with:
          filters: .github/filters.yml
  checks:
    needs: changes
    if: needs.changes.outputs.rust == 'true' || needs.changes.outputs.deny == 'true'
    steps:
      - run: just fmt-check
      - if: needs.changes.outputs.deny == 'true'
        run: just audit
  rust:
    needs: changes
    if: needs.changes.outputs.rust == 'true'
    strategy:
      matrix:
        include:
          - name: lint
            run: |
              just lint
              just openapi-check
          - run: just doc-test
    steps:
      - run: just build
      - run: ${{ matrix.run }}
  ui:
    needs: changes
    if: needs.changes.outputs.ui == 'true'
    steps:
      - run: just ui-check
      - run: just test-playwright
  docs:
    needs: changes
    runs-on: ubuntu-latest
    steps:
      - run: nix develop --command just docs
  ci:
    if: always()
    needs: [changes, checks, rust, ui, docs]
";

fn filters() -> Filters {
    Filters::parse(FILTERS, Quantifier::Some).expect("the filters parse")
}

/// When the step running `recipe` in the job `job` runs.
fn condition(workflow: &Workflow, job: &str, recipe: &str) -> Condition {
    let call = workflow
        .jobs
        .iter()
        .filter(|found| found.id == job)
        .flat_map(|found| &found.calls)
        .find(|call| call.recipe == recipe)
        .expect("the job runs the recipe");
    workflow.condition(&call.gate)
}

/// Each job but `changes`, in the workflow's order, with the filters that
/// start it and the recipes it runs in order, `nix develop` included: a
/// matrix job as one job per leg, named by its entry's `name` or its
/// script's first line, running its script where the step runs
/// `${{ matrix.run }}`. An output reading two filters starts its jobs on
/// either, and a job's `if:` joined by `&&` to `github.event_name != 'push'`
/// starts it on its outputs, compared with `'true'` and named in any case,
/// with or without spaces or parentheses. An output's name in a string is
/// no output, `github.event_name == 'pull_request'` always holds, and an
/// output forwarding a filter holds on it.
#[test]
fn jobs_are_read_from_the_workflow() {
    let jobs = |source: &str| {
        let workflow = Workflow::parse(source, Modules::default()).expect("the workflow parses");
        assert_eq!(CI.drifts(&workflow, &filters()), []);
        workflow
            .jobs
            .iter()
            .map(|job| {
                let calls: Vec<_> = job.calls.iter().map(|call| call.recipe.clone()).collect();
                let trigger = workflow.condition(&job.gate).to_string();
                (job.id.clone(), trigger, calls.join(", "))
            })
            .collect::<Vec<_>>()
    };
    let job = |id: &str, trigger: &str, calls: &str| {
        (id.to_owned(), trigger.to_owned(), calls.to_owned())
    };
    assert_eq!(
        jobs(WORKFLOW),
        [
            job("checks", "`deny` or `rust`", "fmt-check, audit"),
            job("rust (lint)", "`rust`", "build, lint, openapi-check"),
            job("rust (just doc-test)", "`rust`", "build, doc-test"),
            job("ui", "`ui`", "ui-check, test-playwright"),
            job("docs", "every change", "docs"),
            job("ci", "every change", ""),
        ]
    );
    let two = WORKFLOW.replace(
        "steps.filter.outputs.ui == 'true'",
        "(steps.filter.outputs.ui == 'true' || steps.filter.outputs.docs == 'true')",
    );
    assert_eq!(
        jobs(&two)[3],
        job("ui", "`docs` or `ui`", "ui-check, test-playwright")
    );
    let not_push = WORKFLOW.replace(
        "    if: needs.changes.outputs.rust == 'true' || needs.changes.outputs.deny == 'true'",
        "    if: ${{ github.event_name != 'push' && (needs.changes.outputs.rust == 'true' || \
         needs.changes.outputs.deny == 'true') }}",
    );
    assert_eq!(jobs(&not_push), jobs(WORKFLOW));
    let nits = WORKFLOW
        .replace(
            "    if: needs.changes.outputs.rust == 'true' || needs.changes.outputs.deny == 'true'",
            "    if: (needs.changes.outputs.RUST=='TRUE') || Needs.Changes.Outputs.deny == 'True'",
        )
        .replace(
            "      - run: nix develop --command just docs\n",
            "      - if: contains('needs.changes.outputs.ghost', github.head_ref)\n        run: echo\n      \
             - run: nix develop --command just docs\n",
        )
        .replace(
            "    runs-on: ubuntu-latest\n",
            "    if: github.event_name == 'pull_request'\n    runs-on: ubuntu-latest\n",
        );
    assert_eq!(jobs(&nits), jobs(WORKFLOW));
    let forwarded = WORKFLOW.replace(
        "${{ github.event_name != 'pull_request' || steps.filter.outputs.rust == 'true' }}",
        "${{ steps.filter.outputs.Rust }}",
    );
    assert_eq!(jobs(&forwarded), jobs(WORKFLOW));
    let cmd = WORKFLOW
        .replace("            run: |", "            cmd: |")
        .replace(
            "          - run: just doc-test",
            "          - cmd: just doc-test",
        )
        .replace("${{ matrix.run }}", "${{ matrix.cmd }}");
    assert_eq!(jobs(&cmd), jobs(WORKFLOW));
}

/// Each way `check-changed` can't follow a workflow, including an unknown
/// output in a step's `if:` it doesn't evaluate, an output reading a filter
/// the filters file lacks, arguments the table doesn't state the local
/// command for, a `just` named by an expression or run in another
/// `working-directory` or after a `cd`, a command that is an expression no
/// matrix entry gives, as in a matrix holding more than `include`, or after
/// `&&` or an assignment, and a job's `if:` that negates an output or joins
/// it by `||` to another condition, such as `github.ref == 'refs/heads/main'`.
#[test]
fn drifts_are_named() {
    let cases = [
        (
            "      - if: needs.changes.outputs.deny == 'true'\n",
            "      - if: needs.changes.outputs.audit == 'true'\n",
            vec![Drift::UnknownOutput {
                job: "checks".to_owned(),
                output: "audit".to_owned(),
            }],
        ),
        (
            "      - if: needs.changes.outputs.deny == 'true'\n",
            "      - if: needs.changes.outputs.typo == 'true' && github.event_name != 'push'\n",
            vec![Drift::UnknownOutput {
                job: "checks".to_owned(),
                output: "typo".to_owned(),
            }],
        ),
        (
            "  docs:\n",
            "  docs:\n    if: needs.changes.outputs.web == 'true'\n",
            vec![Drift::UnknownOutput {
                job: "docs".to_owned(),
                output: "web".to_owned(),
            }],
        ),
        (
            "steps.filter.outputs.ui == 'true'",
            "(steps.filter.outputs.ui == 'true' || steps.filter.outputs.web == 'true')",
            vec![Drift::UnknownFilter {
                output: "ui".to_owned(),
                filter: "web".to_owned(),
            }],
        ),
        (
            "      - run: just test-playwright\n",
            "",
            vec![Drift::Unused {
                recipe: PLAYWRIGHT.command,
            }],
        ),
        (
            "      - run: just fmt-check\n",
            "      - run: just fmt-check --all\n",
            vec![Drift::Arguments {
                job: "checks".to_owned(),
                recipe: "fmt-check".to_owned(),
            }],
        ),
        (
            "      - run: just test-playwright\n",
            "      - run: just test-playwright --headed\n      - run: just ${{ matrix.recipe }}\n",
            vec![Drift::Unreadable {
                job: "ui".to_owned(),
                script: "just ${{ matrix.recipe }}".to_owned(),
            }],
        ),
        (
            "      - run: just ui-check\n",
            "      - run: ${{ matrix.run }}\n      - run: ${{ inputs.check }} --fast\n      \
             - run: make && ${{ matrix.run }}\n      - run: CI=1 ${{ inputs.check }}\n",
            [
                "${{ matrix.run }}",
                "${{ inputs.check }} --fast",
                "make && ${{ matrix.run }}",
                "CI=1 ${{ inputs.check }}",
            ]
            .map(|script| Drift::Unreadable {
                job: "ui".to_owned(),
                script: script.to_owned(),
            })
            .into(),
        ),
        (
            "      - run: ${{ matrix.run }}\n",
            "      - run: ${{ matrix.command }}\n",
            ["rust (lint)", "rust (2)"]
                .map(|job| Drift::Unreadable {
                    job: job.to_owned(),
                    script: "${{ matrix.command }}".to_owned(),
                })
                .into_iter()
                .chain([LINT, OPENAPI_CHECK, DOC_TEST].map(|recipe| Drift::Unused {
                    recipe: recipe.command,
                }))
                .collect(),
        ),
        (
            "        include:\n",
            "        os: [linux]\n        include:\n",
            [Drift::Unreadable {
                job: "rust".to_owned(),
                script: "${{ matrix.run }}".to_owned(),
            }]
            .into_iter()
            .chain([LINT, OPENAPI_CHECK, DOC_TEST].map(|recipe| Drift::Unused {
                recipe: recipe.command,
            }))
            .collect(),
        ),
        (
            "  docs:\n",
            "  docs:\n    if: needs.changes.outputs.rust != 'true'\n",
            vec![Drift::Unreadable {
                job: "docs".to_owned(),
                script: "if: needs.changes.outputs.rust != 'true'".to_owned(),
            }],
        ),
        (
            "  docs:\n",
            "  docs:\n    if: github.ref == 'refs/heads/main' || needs.changes.outputs.rust == 'true'\n",
            vec![Drift::Unreadable {
                job: "docs".to_owned(),
                script:
                    "if: github.ref == 'refs/heads/main' || needs.changes.outputs.rust == 'true'"
                        .to_owned(),
            }],
        ),
        (
            "  docs:\n",
            "  docs:\n    if: always() && needs.changes.outputs.rust == 'true'\n",
            vec![Drift::Unreadable {
                job: "docs".to_owned(),
                script: "if: always() && needs.changes.outputs.rust == 'true'".to_owned(),
            }],
        ),
        (
            "    runs-on: ubuntu-latest\n",
            "    defaults:\n      run:\n        working-directory: site\n",
            vec![Drift::Unreadable {
                job: "docs".to_owned(),
                script: "nix develop --command just docs".to_owned(),
            }],
        ),
        (
            "      - run: nix develop --command just docs\n",
            "      - run: cd site && just docs\n",
            vec![Drift::Unreadable {
                job: "docs".to_owned(),
                script: "cd site && just docs".to_owned(),
            }],
        ),
        (
            "      - run: nix develop --command just docs\n",
            "      - run: builtin cd site && just docs\n",
            vec![Drift::Unreadable {
                job: "docs".to_owned(),
                script: "builtin cd site && just docs".to_owned(),
            }],
        ),
        (
            "      - run: nix develop --command just docs\n",
            "      - run: env -C site just docs\n",
            vec![Drift::Unreadable {
                job: "docs".to_owned(),
                script: "env -C site just docs".to_owned(),
            }],
        ),
    ];
    for (from, to, drifts) in cases {
        assert!(WORKFLOW.contains(from), "{from}");
        let workflow = Workflow::parse(&WORKFLOW.replace(from, to), Modules::default())
            .expect("the workflow parses");
        assert_eq!(CI.drifts(&workflow, &filters()), drifts, "{from} -> {to}");
    }
    let workflow = Workflow::parse(WORKFLOW, Modules::default()).expect("the workflow parses");
    let twice = Ci {
        recipes: &[LINT, LINT],
    };
    assert_eq!(
        twice.drifts(&workflow, &filters()),
        [Drift::Twice {
            recipe: "lint".to_owned()
        }]
    );
}

/// A step's `if:` reading `changes` outputs, bare or inside `${{ … }}`,
/// runs it only for their filters; one that always holds on a pull
/// request, whatever else it reads, runs whenever its job does, and one that
/// never holds, never.
#[test]
fn a_step_runs_when_its_own_if_holds() {
    let wrapped = WORKFLOW.replace(
        "      - if: needs.changes.outputs.deny == 'true'",
        "      - if: ${{ needs.changes.outputs.deny == 'true' }}",
    );
    for source in [WORKFLOW, &wrapped] {
        let workflow = Workflow::parse(source, Modules::default()).expect("the workflow parses");
        let audit = condition(&workflow, "checks", "audit");
        assert_eq!(audit.to_string(), "`deny`");
        assert!(audit.holds(&set(&["rust", "deny"])));
        assert!(!audit.holds(&set(&["rust"])));
        assert!(condition(&workflow, "checks", "fmt-check").holds(&set(&[])));
    }

    for (gate, holds) in [
        (
            "github.event_name != 'push' || steps.cache.outputs.cache-hit != 'true'",
            Condition::Always,
        ),
        ("${{ !github.event.pull_request.draft }}", Condition::Always),
        ("github.event_name == 'push'", Condition::Never),
        (
            "github.event_name == 'push' && steps.cache.outputs.cache-hit != 'true'",
            Condition::Never,
        ),
    ] {
        let source = WORKFLOW.replace(
            "      - if: needs.changes.outputs.deny == 'true'",
            &format!("      - if: {gate}"),
        );
        let workflow = Workflow::parse(&source, Modules::default()).expect("the workflow parses");
        assert_eq!(CI.drifts(&workflow, &filters()), [], "{gate}");
        assert_eq!(condition(&workflow, "checks", "audit"), holds, "{gate}");
    }
}

/// A recipe two steps run keeps each call in its place, with its own step's
/// `if:`: `ui-check` runs on `rust` before `test-playwright`, and again on
/// `deny` after it.
#[test]
fn a_recipe_several_steps_run_keeps_each_call() {
    let source = WORKFLOW.replace(
        "      - run: just ui-check\n      - run: just test-playwright\n",
        "      - if: needs.changes.outputs.rust == 'true'\n        run: just ui-check\n      \
         - run: just test-playwright\n      - if: needs.changes.outputs.deny == 'true'\n        \
         run: just ui-check\n",
    );
    let workflow = Workflow::parse(&source, Modules::default()).expect("the workflow parses");
    let ui = workflow
        .jobs
        .iter()
        .find(|job| job.id == "ui")
        .expect("the workflow has `ui`");
    let calls: Vec<_> = ui
        .calls
        .iter()
        .map(|call| {
            let condition = workflow.condition(&call.gate).to_string();
            (call.recipe.as_str(), condition)
        })
        .collect();
    assert_eq!(
        calls,
        [
            ("ui-check", "`rust`".to_owned()),
            ("test-playwright", "every change".to_owned()),
            ("ui-check", "`deny`".to_owned()),
        ]
    );
}

/// A `just` in quotes, a comment, a heredoc's body or another command's
/// arguments, or given only an option, calls no recipe; a quoted word after
/// `just` names none `check-changed` can read.
#[test]
fn a_quoted_or_commented_just_calls_no_recipe() {
    let workflow = WORKFLOW.replace(
        "      - run: just ui-check\n",
        "      - run: just ui-check\n      - run: echo \"then just ui-build\"\n      - run: |\n          \
         true # just ui-build\n          cat <<EOF\n          just ui-build\n          EOF\n      \
         - run: just \"arg\" ui-build\n      - run: |\n          command -v just >/dev/null\n          \
         echo just ui-build\n          cargo install just --locked\n          just --version\n",
    );
    let workflow = Workflow::parse(&workflow, Modules::default()).expect("the workflow parses");
    assert_eq!(
        CI.drifts(&workflow, &filters()),
        [Drift::Unreadable {
            job: "ui".to_owned(),
            script: "just \"arg\" ui-build".to_owned(),
        }]
    );
}

/// A table giving a module's recipe, `just web test`, its own [`Run`].
const MODULE_CI: Ci = Ci {
    recipes: &[Recipe {
        command: &["just", "web", "test"],
        run: Run::InCi("needs a browser"),
    }],
};

/// A module's recipe matches the table by its whole path, so `just web` (the
/// module's default recipe) or `just web lint` isn't `just web test`, while its
/// arguments may differ. A recipe the table doesn't give runs as `just <path>`
/// on the whole workspace, but only when CI passes it no arguments, and a
/// redirect is none. A `just` in a subshell calls its recipe, and one that
/// isn't the command word calls none; only options call none either, when one
/// only prints information, as `--list` does. A first word that is neither a
/// module nor a recipe, such as a flag, an expression after a module, or no
/// word, a redirect aside, calls nothing `check-changed` can read.
#[test]
fn a_module_recipe_matches_the_table_by_its_path() {
    let modules = || {
        serde_json::from_str::<Modules>(
            r#"{"modules": {"web": {"recipes": {"lint": {}, "test": {}}}}}"#,
        )
        .expect("the modules parse")
    };
    let unused = Drift::Unused {
        recipe: &["just", "web", "test"],
    };
    for (run, drifts) in [
        ("just web test --fast", vec![]),
        ("just web::test", vec![]),
        ("just web", vec![unused.clone()]),
        (
            "just --quiet web test",
            vec![
                Drift::Unreadable {
                    job: "web".to_owned(),
                    script: "just --quiet web test".to_owned(),
                },
                unused.clone(),
            ],
        ),
        (
            "just",
            vec![
                Drift::Unreadable {
                    job: "web".to_owned(),
                    script: "just".to_owned(),
                },
                unused.clone(),
            ],
        ),
        ("just web && just web lint # fast", vec![unused.clone()]),
        (
            "just web ${{ matrix.recipe }}",
            vec![
                Drift::Unreadable {
                    job: "web".to_owned(),
                    script: "just web ${{ matrix.recipe }}".to_owned(),
                },
                unused.clone(),
            ],
        ),
        (
            "just web lint --fix; just web test",
            vec![Drift::Arguments {
                job: "web".to_owned(),
                recipe: "web lint".to_owned(),
            }],
        ),
        ("echo just checking && just web test", vec![]),
        ("(just web test)", vec![]),
        ("just web test 2>&1 | tee log", vec![]),
        ("just web test > log", vec![]),
        ("just --list", vec![unused.clone()]),
        ("just --justfile=site/justfile --list", vec![unused.clone()]),
        ("just --list=web", vec![unused.clone()]),
        (
            "just -- --list",
            vec![
                Drift::Unreadable {
                    job: "web".to_owned(),
                    script: "just -- --list".to_owned(),
                },
                unused.clone(),
            ],
        ),
        (
            "just --quiet",
            vec![
                Drift::Unreadable {
                    job: "web".to_owned(),
                    script: "just --quiet".to_owned(),
                },
                unused.clone(),
            ],
        ),
        (
            "just -fsite/justfile",
            vec![
                Drift::Unreadable {
                    job: "web".to_owned(),
                    script: "just -fsite/justfile".to_owned(),
                },
                unused.clone(),
            ],
        ),
        (
            "just --justfile=site/justfile --working-directory=site",
            vec![
                Drift::Unreadable {
                    job: "web".to_owned(),
                    script: "just --justfile=site/justfile --working-directory=site".to_owned(),
                },
                unused.clone(),
            ],
        ),
        (
            "just >log",
            vec![
                Drift::Unreadable {
                    job: "web".to_owned(),
                    script: "just >log".to_owned(),
                },
                unused.clone(),
            ],
        ),
    ] {
        let yaml = format!(
            "jobs:\n  changes:\n    steps:\n      - id: filter\n        uses: \
             dorny/paths-filter@v4\n        with:\n          filters: .github/filters.yml\n  \
             web:\n    steps:\n      - run: {run}\n"
        );
        let workflow = Workflow::parse(&yaml, modules()).expect("the workflow parses");
        assert_eq!(MODULE_CI.drifts(&workflow, &filters()), drifts, "{run}");
    }
    let (command, run) = MODULE_CI.recipe("web test", &modules());
    assert_eq!(command, ["just", "web", "test"]);
    assert!(matches!(run, Run::InCi("needs a browser")));
    let (command, run) = MODULE_CI.recipe("web lint", &modules());
    assert_eq!(command, ["just", "web", "lint"]);
    assert!(matches!(run, Run::Workspace));
}

#[test]
fn the_quantifier_is_read_from_the_paths_filter_step() {
    let every = WORKFLOW.replace(
        "          filters:",
        "          predicate-quantifier: every\n          filters:",
    );
    let workflow = Workflow::parse(&every, Modules::default()).expect("the workflow parses");
    assert_eq!(workflow.quantifier, Quantifier::Every);

    let unknown = WORKFLOW.replace(
        "          filters:",
        "          predicate-quantifier: all\n          filters:",
    );
    assert!(matches!(
        Workflow::parse(&unknown, Modules::default()),
        Err(Error::UnknownQuantifier { found }) if found == "all"
    ));
}

#[test]
fn the_paths_filter_step_must_read_the_filters_file() {
    let inline = WORKFLOW.replace(
        "filters: .github/filters.yml",
        "filters: |\n            rust: ['**']",
    );
    assert!(matches!(
        Workflow::parse(&inline, Modules::default()),
        Err(Error::InlineFilters)
    ));
}

/// A step calling a recipe fails closed when its `if:` holds on something
/// check-changed doesn't read: an output compared otherwise than with
/// `'true'`; a function call, even a status function after an operand that
/// decides the rest, as it replaces the implicit `success()`, or one before
/// such an operand, as it may fail first; `runner.os`, or another unknown
/// comparison before such an operand; a string that isn't ASCII; text around
/// its `${{ … }}`, which CI reads as a string; or a scalar such as `false`.
/// A step calling none may have any `if:`.
#[test]
fn a_step_if_check_changed_cant_read_fails_closed() {
    for gate in [
        "needs.changes.outputs.deny == 'false'",
        "needs.changes.outputs.deny != 'true'",
        "always()",
        "failure() || needs.changes.outputs.deny == 'true'",
        "github.event_name == 'pull_request' || always()",
        "fromJSON('invalid') || github.event_name == 'pull_request'",
        "runner.os == 'Linux'",
        "steps.cache.outputs.cache-hit == 'true' || github.event_name == 'pull_request'",
        "\"'É' == 'é'\"",
        "\"${{ needs.changes.outputs.deny == 'true' }} \"",
        "false",
    ] {
        let source = WORKFLOW.replace(
            "      - if: needs.changes.outputs.deny == 'true'",
            &format!("      - if: {gate}"),
        );
        let workflow = Workflow::parse(&source, Modules::default()).expect("the workflow parses");
        let script = format!("if: {}", gate.trim_matches('"'));
        assert_eq!(
            CI.drifts(&workflow, &filters()),
            [Drift::Unreadable {
                job: "checks".to_owned(),
                script,
            }],
            "{gate}"
        );
    }
    let source = WORKFLOW.replace(
        "      - run: just fmt-check\n",
        "      - run: just fmt-check\n      - if: failure()\n        run: cat log\n",
    );
    let workflow = Workflow::parse(&source, Modules::default()).expect("the workflow parses");
    assert_eq!(CI.drifts(&workflow, &filters()), []);
}

/// A `changes` output whose definition check-changed can't read fails
/// closed once a job or step calling a recipe runs on it: one that negates
/// its filter, one that may export a string other than `true` or `false`,
/// and one with text around its `${{ … }}`. Any other output fails closed
/// only when it may fail `changes`, as a function call may, and a job
/// calling a recipe needs `changes`.
#[test]
fn an_output_check_changed_cant_read_fails_closed_when_a_recipe_runs_on_it() {
    for (definition, script) in [
        (
            "${{ steps.filter.outputs.rust != 'true' }}",
            "${{ steps.filter.outputs.rust != 'true' }}",
        ),
        (
            "${{ github.event_name == 'pull_request' && 'false' }}",
            "${{ github.event_name == 'pull_request' && 'false' }}",
        ),
        (
            "\" ${{ steps.filter.outputs.rust == 'true' }}\"",
            " ${{ steps.filter.outputs.rust == 'true' }}",
        ),
    ] {
        let source = WORKFLOW.replace(
            "      rust: ${{ github.event_name != 'pull_request' || steps.filter.outputs.rust == 'true' }}",
            &format!("      rust: {definition}"),
        );
        let workflow = Workflow::parse(&source, Modules::default()).expect("the workflow parses");
        assert_eq!(
            CI.drifts(&workflow, &filters()),
            [Drift::Unreadable {
                job: "changes".to_owned(),
                script: format!("rust: {script}"),
            }],
            "{definition}"
        );
    }
    let unread = WORKFLOW.replace(
        "    outputs:\n",
        "    outputs:\n      run: ${{ github.run_id }}\n      \
         platforms: ${{ github.event_name == 'push' && '[\"a\"]' || '[\"b\"]' }}\n",
    );
    let workflow = Workflow::parse(&unread, Modules::default()).expect("the workflow parses");
    assert_eq!(CI.drifts(&workflow, &filters()), []);
    let failing = WORKFLOW.replace(
        "    outputs:\n",
        "    outputs:\n      ignored: ${{ fromJSON('invalid') }}\n",
    );
    let workflow = Workflow::parse(&failing, Modules::default()).expect("the workflow parses");
    assert_eq!(
        CI.drifts(&workflow, &filters()),
        [Drift::Unreadable {
            job: "changes".to_owned(),
            script: "ignored: ${{ fromJSON('invalid') }}".to_owned(),
        }]
    );
}

/// The paths-filter step must run on a ready pull request when a job or
/// step calling a recipe runs on its outputs: otherwise CI leaves them
/// unset.
#[test]
fn the_paths_filter_step_must_run_on_a_pull_request() {
    let gated = |gate: &str| {
        let source = WORKFLOW.replace(
            "      - id: filter\n",
            &format!("      - if: {gate}\n        id: filter\n"),
        );
        let workflow = Workflow::parse(&source, Modules::default()).expect("the workflow parses");
        CI.drifts(&workflow, &filters())
    };
    assert_eq!(gated("github.event_name == 'pull_request'"), []);
    assert_eq!(
        gated("github.event_name == 'push'"),
        [Drift::Unreadable {
            job: "changes".to_owned(),
            script: "if: github.event_name == 'push'".to_owned(),
        }]
    );
    let ungated = "jobs:\n  changes:\n    outputs:\n      rust: ${{ steps.filter.outputs.rust }}\n    \
                   steps:\n      - if: github.event_name == 'push'\n        id: filter\n        \
                   uses: dorny/paths-filter@v4\n        with:\n          filters: .github/filters.yml\n  \
                   docs:\n    needs: changes\n    steps:\n      - run: just docs\n";
    let workflow = Workflow::parse(ungated, Modules::default()).expect("the workflow parses");
    assert_eq!(Ci { recipes: &[] }.drifts(&workflow, &filters()), []);
}

/// A job calling a recipe may need only `changes`, which must run on every
/// ready pull request, as check-changed doesn't plan the order and outcome
/// of other jobs; and its `if:` reads `needs.changes.outputs` only when it
/// needs `changes` itself, as CI gives it nothing otherwise. A job calling
/// none may need any job.
#[test]
fn a_job_calling_a_recipe_needs_only_changes() {
    let docs = |docs: &str| {
        let source = WORKFLOW.replace(
            "  docs:\n    needs: changes\n",
            &format!(
                "  prepare:\n    needs: changes\n    if: needs.changes.outputs.rust == 'true'\n    \
                 steps:\n      - run: echo\n  docs:\n{docs}"
            ),
        );
        let workflow = Workflow::parse(&source, Modules::default()).expect("the workflow parses");
        CI.drifts(&workflow, &filters())
    };
    let unreadable = |script: &str| {
        vec![Drift::Unreadable {
            job: "docs".to_owned(),
            script: script.to_owned(),
        }]
    };
    assert_eq!(docs("    needs: changes\n"), []);
    assert_eq!(
        docs("    needs: [changes, prepare]\n"),
        unreadable("needs: prepare")
    );
    assert_eq!(
        docs("    needs: prepare\n    if: needs.changes.outputs.rust == 'true'\n"),
        unreadable("if: needs.changes.outputs.rust == 'true'")
    );
    let source = WORKFLOW.replace(
        "    outputs:\n",
        "    if: github.event_name == 'push'\n    outputs:\n",
    );
    let skipped = WORKFLOW.replace(
        "  changes:\n    outputs:\n",
        "  prepare:\n    if: github.event_name == 'push'\n    steps:\n      - run: echo\n  \
         changes:\n    needs: prepare\n    outputs:\n",
    );
    for source in [source, skipped] {
        let workflow = Workflow::parse(&source, Modules::default()).expect("the workflow parses");
        assert!(
            CI.drifts(&workflow, &filters())
                .contains(&Drift::Unreadable {
                    job: "docs".to_owned(),
                    script: "needs: changes".to_owned(),
                }),
            "{source}"
        );
    }
}

/// A step or job calling a recipe whose `continue-on-error:` isn't `false`
/// fails closed, as a failure there doesn't stop what follows in CI.
#[test]
fn continue_on_error_fails_closed() {
    let drifts = |from: &str, to: &str| {
        assert!(WORKFLOW.contains(from), "{from}");
        let workflow = Workflow::parse(&WORKFLOW.replace(from, to), Modules::default())
            .expect("the workflow parses");
        CI.drifts(&workflow, &filters())
    };
    let step = "      - run: just fmt-check\n";
    assert_eq!(
        drifts(
            step,
            "      - continue-on-error: false\n        run: just fmt-check\n"
        ),
        []
    );
    assert_eq!(
        drifts(
            step,
            "      - continue-on-error: true\n        run: just fmt-check\n"
        ),
        [Drift::Unreadable {
            job: "checks".to_owned(),
            script: "continue-on-error: true".to_owned(),
        }]
    );
    assert_eq!(
        drifts(
            "  docs:\n",
            "  docs:\n    continue-on-error: ${{ github.event_name == 'push' }}\n"
        ),
        [Drift::Unreadable {
            job: "docs".to_owned(),
            script: "continue-on-error: ${{ github.event_name == 'push' }}".to_owned(),
        }]
    );
}
