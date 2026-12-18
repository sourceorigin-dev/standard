# sourceorigin-standard

The engineering standard of piqueld, sourceorigin, origin and DirkEngine, as code. Each of those repositories'
`tools/xtask` depends on this crate from crates.io and runs its checks, so a
rule fails a check instead of living in prose. A rule is enforced by the
first of these that can express it: types, rustc and Clippy settings, a check
in this crate, a CI check on the pull request, a cleanup-pass skill.

- `crates/sourceorigin-standard`: the published library. Its README is its
  documentation and shows how a repository's xtask uses it.
- `crates/sourceorigin-standard/skills`: the agent skills (`standard`,
  `cleanup`, `docs`, `review-pass`) the crate embeds and each repository
  syncs into `.agents/skills` with `cargo xtask standard skills`. Change
  them here, never in a synced copy, this repository's included.
- `tools/xtask`: this repository's own `cargo xtask`, which uses the crate
  as the other repositories do.
- `.github/workflows/pr-checks.yml`: the reusable workflow that checks a
  pull request itself (its title, description and the exceptions
  it adds), which each repository calls and this one dogfoods from
  `pr.yml`. Its logic is in `.github/pr-checks`, Node scripts without
  dependencies, tested by `just test-pr-checks`.
- `lints`: the rules that need types, as one Dylint library the
  repositories load from this repository's git: a crate of its own, on a
  pinned nightly. Its README lists the lints and shows how a repository runs
  them.

Terms that are easy to mix up:

- **Filter:** a named list of path globs in a repository's
  `.github/filters.yml`, which CI's `changes` job matches with
  dorny/paths-filter. **Output:** a `changes` job output, built from one or
  more filters, that a job's `if:` reads.
- **Job and recipe:** a job is a job of the repository's `ci.yml`; a recipe
  is one of the `just` commands it runs.
- **Rule, violation and deviation:** a rule is one check of the standard; a
  violation is a place a repository breaks it; a deviation is a rule a
  repository's `standard.toml` departs from, with its reason.

## Scope: do what was asked, nothing more

**Scope creep is the most common way an agent's work goes wrong here. Watch for it at every step and push back on it, including when a reviewer or your own curiosity suggests it.**

- **One task, one change.** Do the task you were given. A pull request is one change and holds nothing else.
- **No drive-by changes.** No refactors, renames, reformatting, dependency bumps, "while I'm here" fixes or extra features the task didn't ask for.
- **Found something else?** Say so in your report, or file an issue. Don't fix it in this change.
- **Review findings outside the change are follow-ups.** Reviewers, council included, report only defects in the change and regressions it causes. A finding about code the change doesn't touch goes to an issue, not into the PR.
- **Ask before widening.** If doing the task well really needs a wider change, stop and ask the owner first, and say why.
- **Check before handing back.** Reread your diff. Every hunk must be needed for the task; remove any that isn't.
- **Be ambitious inside the scope.** Finish the task completely and well. Ambition is never a reason to widen it.

## Hazards

Other agents work in parallel worktrees on this machine, and the developer
uses it too. Before anything destructive, ask what else it touches.

- **Publish to crates.io only with the owner's permission** (`cargo publish`
  without `--dry-run`): ask for it, and never publish otherwise. A version
  can't be deleted, only yanked, and four repositories depend on it. `just
  package` is the dry run.
- **Never change piqueld, sourceorigin, origin or DirkEngine from here**, even
  to try the crate out: they move to a new version in their own pull requests.
- **Processes:** stop only a process you started, by the PID you captured.
  Never kill by name or pattern (`pkill -f`, `killall`): your own agent
  process has the worktree's path in its arguments, and other worktrees run
  the same binaries.
- **Shared machine:** build with `CARGO_BUILD_JOBS=3` and `nice -n 10`;
  other agents compile on the same cores.

## Conventions

This repository follows the standard it ships: the crate's README states
its rules, and the checks enforce them here as everywhere. Library code
returns `thiserror` errors that keep their sources; `anyhow` stays in
`tools/xtask`.

## Validation

`just check-changed [branch]` runs CI's checks for only what changed since
the merge base with `origin/main` (or the branch named), counting uncommitted
and untracked files; it is this crate's own feature, through `tools/xtask`.
Run it before handing work back. `just validate` (or `just` alone) formats
the code and runs every check: run it when a change is workspace-wide or
when asked. While iterating, run only what you changed, such as
`just test -p sourceorigin-standard`. If a step can't run, report the exact
command and why.

`just standard` runs `cargo xtask standard`, which checks the repository
against the standard's rules (`cargo xtask standard rules` lists them), with
`standard.toml` holding how a repository applies them; CI runs it on every
change. A new rule is a
variant of `Rule` in `crates/sourceorigin-standard/src/rules/mod.rs`, whose
doc comment is the rule's text, and a method on its `Repository`; `just
readme` then writes the rules into the crate's README, which is the written
standard, and a test fails until it does.

`check-changed` reads its jobs and recipes from `.github/workflows/ci.yml`;
`tools/xtask/src/ci.rs` holds only the recipes that don't run on the whole
workspace, and its `ci_matches_the_workflow` test fails while
`check-changed` can't follow `ci.yml`.

`just lints` checks `lints/` (formatting, Clippy, the UI tests and the
audit), then runs the lints on this repository. It runs in CI only, and
`check-changed` prints it: it needs the nightly `lints/rust-toolchain.toml`
pins, and `cargo-dylint` and `dylint-link` at the version
`lints/Cargo.toml` pins. A new lint ships at `Allow` for one release,
report-only, then `Warn`: `lints/README.md` says how.

A new worktree runs `just setup-worktree`, which builds the workspace at low
priority on half the cores.

## Surfaces

A change reaches every place it applies to. Before handing one back, walk
this list and say which entries applied:

- the public API, with a doc comment on every public item;
- the crate's README, whose example is how a repository's xtask wires it in;
- the skills, when a change alters how an agent fixes, challenges or adds a
  rule, or what the cleanup pass reads;
- the pull request's note of what each repository's xtask must change when
  the API breaks;
- this repository's own `tools/xtask`, which uses the crate as the others do;
- for `pr-checks.yml`, the README's caller workflow and `[pr-checks]`
  settings, and this repository's own `pr.yml` and `standard.toml`;
- for a lint, the table in `lints/README.md`;
- every consumer, once the change is released: the `propagate` skill says how.

## Issues, commits & pull requests

Issues live in GitHub Issues. Titles of issues and pull requests follow
Conventional Commits and say what changes for whoever uses the crate; pull
requests are squash-merged, so the title becomes the commit on `main`, and a
stacked pull request is rebased onto `main` once the one below it merges. No
`Co-authored-by` trailers.

Keep pull requests small and focused: one change each, which a reviewer can
read in one sitting. Split refactors from behaviour changes, and stack
dependent pull requests, each on the last. Open them as drafts while
iterating.

## Documentation

The crate's README is its documentation (`#![doc = include_str!(...)]`):
`just doc` builds it with warnings denied, and `just doc-test` compiles its
example. Documentation changes in the same pull request as the code.

Read a dependency's real source, at the version `Cargo.lock` pins, in
`~/.cargo/registry/src`, rather than trusting what you remember of its API.

If a rule here fights the task, say so plainly, and get the owner's sign-off
before breaking it.
