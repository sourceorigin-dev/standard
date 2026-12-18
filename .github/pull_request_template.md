<!-- Title: a conventional commit that says what changes for whoever uses the
crate, such as `feat(check-changed): negated globs match as paths-filter's do`.
Keep the pull request to one change; stack dependent ones. -->

## What and why

<!-- What was wrong, what this changes, and the Linear issue it closes ("Fixes PQD-123"). -->

## Testing

<!-- How you tested it, including what you didn't test. -->

## Measured

<!-- For a pull request that adds or changes a rule or lint: run it on each
repository that uses the standard and list every hit the change adds or
removes, each judged as `true positive` or `false positive: <what this
pull request does about it>`. Write "No hits" when it makes none.

| Repository | Hit (file:line) | Verdict |
| --- | --- | --- |
| piqueld | crates/daemon/src/main.rs:12 | true positive | -->

## Checklist

- [ ] The crate's README (its documentation on docs.rs) shows the change, and a repository's xtask can still follow it.
- [ ] A change to the public API is noted for the next release, with what each repository's xtask must change.
- [ ] `just check-changed` passes.
- [ ] A refactor: no behaviour changes, so the README and the API stay as they were.
