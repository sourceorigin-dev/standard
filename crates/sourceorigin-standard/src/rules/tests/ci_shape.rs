use super::{Fixture, INHERITS};
use crate::rules::Rule;

/// A CI workflow of the standard's shape.
const CI: &str = "\
on:
  pull_request:
  merge_group:
jobs:
  changes:
    steps:
      - id: filter
        uses: dorny/paths-filter@ceb8a2b8f2d89434be7ff52d3de7ec3738c5cc9d # v4.0.3
        with:
          filters: .github/filters.yml
  rust:
    needs: changes
  ci:
    if: always()
    needs: [changes, rust]
";

/// The violation of a `ci` job whose `needs`, at `line`, misses `job`.
fn unneeded(line: usize, job: &str) -> String {
    format!(
        ".github/workflows/ci.yml:{line}: the `ci` job doesn't need `{job}`: add it to `needs`; \
         a job that cancels the run on a failure calls the standard's fail-fast workflow instead \
         (ci-shape)"
    )
}

#[test]
fn ci_has_a_changes_job_and_one_status_the_queue_waits_on() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write(".github/workflows/ci.yml", CI);
    assert_eq!(fixture.violations(Rule::CiShape), Vec::<String>::new());

    fixture.write(
        ".github/workflows/ci.yml",
        &CI.replace("if: always()", "if: ${{ !cancelled() }}"),
    );
    assert_eq!(fixture.violations(Rule::CiShape), Vec::<String>::new());

    fixture.write(
        ".github/workflows/ci.yml",
        "on:\n  pull_request:\njobs:\n  changes:\n    runs-on: ubuntu-latest\n  rust:\n    \
         needs: changes\n  docs:\n    needs: changes\n  ci:\n    needs:\n      - changes\n",
    );
    assert_eq!(
        fixture.violations(Rule::CiShape),
        [
            ".github/workflows/ci.yml:2: CI doesn't run on `merge_group`: add the trigger, so \
             the merge queue runs it (ci-shape)",
            ".github/workflows/ci.yml:11: the `ci` job doesn't run `if: always()` or \
             `if: ${{ !cancelled() }}`: add one, so a failure upstream fails it (ci-shape)",
            &unneeded(12, "rust"),
            &unneeded(12, "docs"),
        ]
    );
    fixture.fix_rule(Rule::CiShape);
    assert_eq!(fixture.violations(Rule::CiShape).len(), 3);
}

/// A job that needs `ci`, directly or through another job, runs after it,
/// so `ci` needing it would deadlock.
#[test]
fn ci_doesnt_need_the_jobs_that_run_after_it() {
    let fixture = Fixture::new();
    fixture.add_crate("core", INHERITS).write(
        ".github/workflows/ci.yml",
        &format!(
            "{CI}  report:\n    needs: ci\n  publish:\n    needs: [rust, report]\n  docs:\n    \
             runs-on: ubuntu-latest\n"
        ),
    );
    assert_eq!(fixture.violations(Rule::CiShape), [unneeded(15, "docs")]);
}

/// A job calling the standard's fail-fast workflow watches `ci` from
/// outside, so `ci` needn't need it; a job running its own copy is no
/// such call, nor is the workflow's local path outside the standard's own
/// repository. Cancelling the run would skip a `ci` running
/// `if: ${{ !cancelled() }}`.
#[test]
fn ci_doesnt_need_the_fail_fast_workflow() {
    let jobs = |condition: &str| {
        format!(
            "{}  fail-fast:\n    uses: sourceorigin-dev/standard/.github/workflows/\
             fail-fast.yml@0123456789abcdef0123456789abcdef01234567 # v0.2.0\n  cancel:\n    \
             uses: ./.github/actions/fail-fast\n  local:\n    \
             uses: ./.github/workflows/fail-fast.yml\n",
            CI.replace("always()", condition)
        )
    };
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write(".github/workflows/ci.yml", &jobs("always()"));
    assert_eq!(
        fixture.violations(Rule::CiShape),
        [unneeded(15, "cancel"), unneeded(15, "local")]
    );

    fixture.write(".github/workflows/ci.yml", &jobs("${{ !cancelled() }}"));
    assert_eq!(
        fixture.violations(Rule::CiShape),
        [
            ".github/workflows/ci.yml:14: the `ci` job runs `if: ${{ !cancelled() }}`, but \
             `fail-fast` cancels the run at a failure, which skips `ci`, and a skipped required \
             check counts as passing: run it `if: always()` (ci-shape)"
                .to_owned(),
            unneeded(15, "cancel"),
            unneeded(15, "local"),
        ]
    );

    fixture
        .add_crate("sourceorigin-standard", INHERITS)
        .write(".github/workflows/ci.yml", &jobs("always()"));
    assert_eq!(fixture.violations(Rule::CiShape), [unneeded(15, "cancel")]);

    fixture.write(
        ".github/workflows/ci.yml",
        &jobs("always()").replace("[changes, rust]", "[changes, rust, cancel, fail-fast]"),
    );
    assert_eq!(
        fixture.violations(Rule::CiShape),
        [
            ".github/workflows/ci.yml:15: the `ci` job needs `fail-fast`, which runs until `ci` \
             starts, so a merge group that passes waits out its timeout and fails: drop it from \
             `needs` (ci-shape)"
        ]
    );
}

#[test]
fn a_ci_workflow_that_doesnt_parse_is_left_to_config_syntax() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write(".github/workflows/ci.yml", "on: [\n");
    assert_eq!(fixture.violations(Rule::CiShape), Vec::<String>::new());
    assert_eq!(fixture.violations(Rule::ConfigSyntax).len(), 1);
}
