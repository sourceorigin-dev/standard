use super::super::change::{Outcome, Scope, Step};
use super::{DOC_TEST, LINT, OPENAPI_CHECK, PLAYWRIGHT, Recipe, Run, crates};

const FMT_CHECK: Recipe = Recipe {
    command: &["just", "fmt-check"],
    run: Run::Workspace,
};
const UI_CHECK: Recipe = Recipe {
    command: &["just", "ui-check"],
    run: Run::Workspace,
};

/// The command and outcome of `recipe` in the job `id`, for a change
/// reaching `scope`, or not running its step.
fn plan(id: &'static str, recipe: &Recipe, scope: Option<&Scope>) -> (String, Outcome) {
    let command = recipe.command.iter().map(ToString::to_string).collect();
    let step = Step::plan(
        id,
        command,
        recipe.run,
        scope.ok_or_else(|| "why".to_owned()),
    );
    (step.command.join(" "), step.outcome)
}

#[test]
fn checks_narrow_to_the_crates_the_change_reaches() {
    let scope = crates(&[("cli", true), ("xtask", false)]);
    let cases = [
        ("checks", FMT_CHECK, "just fmt-check", Outcome::ToRun),
        (
            "rust",
            LINT,
            "just lint --package=cli --package=xtask",
            Outcome::ToRun,
        ),
        (
            "rust",
            DOC_TEST,
            "just doc-test --package=cli",
            Outcome::ToRun,
        ),
        ("rust", OPENAPI_CHECK, "just openapi-check", Outcome::ToRun),
        (
            "ui",
            PLAYWRIGHT,
            "just test-playwright",
            Outcome::LeftToCi("slow, so drafts skip it too"),
        ),
    ];
    for (job, recipe, command, outcome) in cases {
        assert_eq!(
            plan(job, &recipe, Some(&scope)),
            (command.to_owned(), outcome),
            "{command}"
        );
    }
}

#[test]
fn checks_the_change_doesnt_need_are_skipped() {
    let xtask = crates(&[("xtask", false)]);
    assert_eq!(
        plan("rust", &DOC_TEST, Some(&xtask)).1,
        Outcome::Skipped("no crate the change reaches has a library".to_owned())
    );
    assert_eq!(
        plan("rust", &OPENAPI_CHECK, Some(&xtask)).1,
        Outcome::Skipped("the change reaches none of daemon, cli".to_owned())
    );
    assert_eq!(
        plan("ui", &UI_CHECK, None).1,
        Outcome::Skipped("why".to_owned())
    );
}

#[test]
fn checks_run_on_the_workspace_when_a_change_reaches_it() {
    let scope = Scope::Workspace {
        path: "Cargo.lock".to_owned(),
    };
    assert_eq!(
        plan("rust", &LINT, Some(&scope)),
        ("just lint".to_owned(), Outcome::ToRun)
    );
}
