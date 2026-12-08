---
name: review-pass
description: >
  Review the whole repository, or the paths the owner names, for code that
  shouldn't be there: dead code, redundant checks and logic, abstractions
  and options nothing needs, handling for cases that can't happen, and
  designs that could be simpler. Reviewers read every file, a second model
  tries to refute each finding, and the owner gets one ranked list of
  suggestions, then picks the ones to ship as pull requests. Use when asked
  for a review pass, a code review of the repository or an area, or what
  could be removed or simplified. Not for a single pull request's diff, nor
  for the monthly cleanup, which refactors without asking whether the
  behaviour should exist.
---

<!-- Synced from the sourceorigin-standard crate by `cargo xtask standard skills`: change it there, not here. -->

# Review pass

You orchestrate a read-only review of the repository, then ship what the
owner picks. The cleanup pass keeps behaviour and makes the code simpler;
this pass asks whether the code, and the behaviour, should exist at all.
Its value is in suggestions the owner can trust, so every finding carries
its evidence and survives a second model's attempt to refute it before the
owner sees it.

The repository's own facts come from its files, as in the `cleanup` skill:
`AGENTS.md` for the issue tracker, the surfaces, the hazards and the files
nobody edits, and `cargo metadata` for its crates.

Delegates run on the cleanup pass's two models. The review model, the
latest Gemini Neon, reviews the areas. The implementation model, the latest
Claude Opus, verifies the findings and writes the fixes, so each finding is
checked by a model that didn't make it. Call `orchestrator_capabilities`
once, at the start, for their current names.

Work from a checkout of `origin/main` that contains this skill. Keep a
ledger in your scratchpad, and recover lost delegates, as the `cleanup`
skill's opening section says.

## Review

1. Split the scope into areas as the cleanup pass's Split section does:
   the whole repository unless the owner names paths, one area per crate or
   top-level directory, large ones split along a module boundary, and a
   tooling area for the rest. Every file has exactly one reviewer.
2. Run `just unused` once and keep its output: each reviewer starts from
   it.
3. For each area, start a `delegate_task` on the review model with
   `role: "review"`, `isolation: "worktree"` and
   `target.options: { thought_level: "high" }`. The task says to follow
   `.agents/skills/review-pass/references/reviewer.md`, names the area and
   its paths, what the other areas hold, the `just unused` lines in the
   area, and the cleanup agent brief's rule on subagents and pending work.
   Run at most 8 at a time.
4. Merge each report into the ledger as it arrives. Number each finding
   `REVIEW-1`, `REVIEW-2` and so on, never `#1`, which GitHub links to an
   issue or PR. Merge duplicates, and findings from several areas that are
   one change.

## Verify

For each area's findings, start one `delegate_task` on the implementation
model with `role: "research"` and `isolation: "worktree"`. Its task gives
the findings with their evidence, says to work read-only without pushing
or commenting, and asks it to refute each one:

- "Unused": find a use the reviewer missed, across every language, crate
  and generated file, and by name in strings: serde names, routes, CLI
  flags, config keys, environment variables, SQL and templates.
- "Can't happen": find an input or caller that reaches the case, from
  outside the process too: a user, the network, a file, a database row
  written by an older version, another process.
- "Redundant": find a case where the two places disagree, or where removing
  one changes an error, its message or which error wins.
- "Unnecessary": find the user, test or doc that needs it, and why it was
  added (`git log -S`, the pull request that added it). A reason that still
  holds refutes it.

It reports each finding as holds, refuted (with the evidence) or the
owner's call (with the question), and corrects the proposed change where
it is wrong. Drop the refuted findings, and list them at the end of the
report, so the owner sees what was checked.

## Report

Send the owner one report, in this order:

1. The findings that hold, ranked by what they remove or simplify against
   the risk of the change. Each gives its number, `file:line`, its kind,
   what is wrong, the evidence, the proposed change, the lines it removes,
   and whether it changes behaviour, and for whom.
2. The owner's calls, each with its question and your recommendation.
3. Bugs found along the way: `file:line`, what goes wrong and how to
   reproduce it. A vulnerability goes to the owner only, never into an
   issue, PR or commit (`SECURITY.md`).
4. Patterns: a kind of finding that recurs across areas or repositories is
   a missing rule. Name it, with the places, as a candidate issue in
   sourceorigin-dev/standard.
5. The refuted findings, one line each.

Open nothing yet. The owner picks.

## Ship

For the findings the owner picks:

1. Open one issue for the pass where `AGENTS.md` says issues live, and note
   its id `<n>`.
2. Group them into focused PRs: one kind of change in one part of the
   code each, no two sharing a file unless one is stacked on the other.
   Start no task on files another task holds.
3. For each group, start a `delegate_task` on the implementation model with
   `isolation: "worktree"` and `role: "implementation"`, on
   `refactor/review-<YYYY-MM>-<topic>` from a freshly fetched `origin/main`.
   Its task gives the findings, their evidence and the verifier's notes,
   and follows the cleanup agent brief's Rules, Checks and Delivery, with
   these differences: the findings are its area, it changes only the
   behaviour the owner approved, and its title takes the type of what it
   changes, `refactor` when no behaviour changes, with `!` when it removes
   something a user or a published crate's caller could reach. Its
   description says `Part of <n>` and, for each finding, what it removed
   and the evidence that nothing needed it.
4. Review and ship each PR as the cleanup pass's Review section says. A PR
   that changes no behaviour is reviewed with the cleanup review brief. The
   reviewer of any other works at the head SHA without pushing or
   commenting, checks that each change is the one the owner approved and
   nothing else changed, and reports findings with severity and
   `file:line`.
5. Each bug the owner wants fixed gets an issue and a fix PR, as the
   cleanup pass's Bugs section says.

When every PR is reviewed and green, report the PRs with their links, lines
added and removed, merge order and stacks. The owner merges.
