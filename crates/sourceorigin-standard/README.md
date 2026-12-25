# sourceorigin-standard

The engineering standard of piqueld, sourceorigin, origin and DirkEngine, as
code. Every rule below is a check that each repository runs with
`cargo xtask standard`, so the standard is what the checks enforce, not
prose that drifts beside the code.

Rules exist to help people and agents write better code, never to hold them
back. Every violation says how to fix it and how to challenge the rule: when
a rule gets in the way, stop and ask the user why, and with their approval
add a deviation, with its reason, to the repository's `standard.toml`, or
change the rule here, in the same pull request.

A repository adopts the standard in seven steps:

1. Its `tools/xtask` depends on this crate from crates.io and runs
   [`rules::run`] as `cargo xtask standard`, as
   [below](#wiring-it-into-a-repositorys-xtask) shows.
2. `just standard` runs `cargo xtask standard`, and CI runs it in a job of
   its own on every change, since the rules read more than the Rust
   sources.
3. `[workspace.lints]` sets every lint the standard requires to `warn`, and
   `just lint` passes `-D warnings`; a lint outside that set may be `allow`
   there, in one reviewed place. Each Clippy lint the standard turns off is
   `allow` there, and counts against no budget: `too_many_lines`, as it caps
   no function's length, `trivially_copy_pass_by_ref`, as serde passes a
   field by reference to the functions its attributes name, and those it
   replaces with a rule or one of its
   [Dylint lints](https://github.com/sourceorigin-dev/standard/tree/main/lints),
   as Clippy's can't be configured to match.
4. It runs those
   [Dylint lints](https://github.com/sourceorigin-dev/standard/tree/main/lints#in-a-repository):
   its root manifest loads them from this repository's git at a commit or
   tag and declares the cfg their exceptions use, a recipe such as
   `just lint` runs them with warnings denied, and a CI job installs
   `cargo-dylint` and `dylint-link` and runs that recipe. The
   `dylint-lints` rule checks each.
5. It commits `standard.toml` when it needs settings or deviations, and
   `budget.toml`, under `CODEOWNERS`, when it has `#[expect]` attributes,
   `// INVARIANT:`, `// wall-clock:` or `// EXTERNAL:` comments.
6. A workflow of its own calls this repository's pull request checks, as
   [below](#pull-request-checks) shows, on `main` (where GitHub reads it
   from), and its ruleset requires two
   checks: `ci`, for the code, and `standard / pr-checks`, for the pull
   request.
7. It runs `cargo xtask standard skills` and commits the
   [skills](#skills) it writes into `.agents/skills`.

## Workspace files

The standard lists tracked files and non-ignored new files relative to the
workspace root. It omits files deleted from the working tree. Git resolves
attributes and tells fixes which skill files it tracks and which have local
edits.

## The rules

<!-- rules:start: generated from the docs of `Rule` by `just readme` -->
- `workspace-lints`: In every Cargo workspace whose root manifest the standard lists, each crate's manifest has `[lints] workspace = true`, and `[workspace.lints]` sets each lint the standard requires (the `rust` and `clippy` lints of its lint block) to `warn`, Clippy's `all` and `pedantic` groups at a negative priority, so a single lint can override them, each Clippy lint it turns off to `allow`, and every other lint to `warn` or `allow`. It turns off `too_many_lines`, as it caps no function's length, `trivially_copy_pass_by_ref`, as serde passes fields by reference, and those a rule or Dylint lint replaces: `self_named_module_files` and, with the Dylint lints, `map_err_ignore`.
- `dylint-lints`: The root manifest's `[workspace.metadata.dylint]` loads the standard's Dylint lints from `https://github.com/sourceorigin-dev/standard` at a commit hash (`rev`) or a `tag`, with `pattern = "lints"`, and `unexpected_cfgs` in `[workspace.lints.rust]` lists `cfg(dylint_lib, values(any()))`, the cfg their exceptions use, in its `check-cfg`. A recipe of a justfile (or `*.just` file) runs `cargo dylint` as a command, and a step of `.github/workflows/ci.yml` names `cargo-dylint` in its `run` or a `with` input, to install it.
- `rust-syntax`: Every Rust file the standard lists is UTF-8 text and parses as Rust.
- `config-syntax`: The crates' manifests, `budget.toml`, each workspace's cargo-deny configuration and toolchain file, `rustfmt.toml`, `clippy.toml`, `.config/nextest.toml`, `.cargo/config.toml`, every `.github` YAML file and `t3.json` parse, and `just --dump` reads the justfile. Each file a rule reads is UTF-8 text; one that isn't is one violation, and the rules go on. When `cargo metadata` can't read the workspace, the file cargo names, or else the root manifest, is the only violation, with cargo's whole message.
- `unsafe-modules`: `#[expect(unsafe_code, …)]` sits only inside the modules `standard.toml`'s `unsafe-modules` lists, such as `my_crate::ffi` or `build_script_build` (a target's root module is its crate's name), and every listed module holds one.
- `safety-section`: Every `unsafe fn` outside generated files, private, nested, a trait's methods and those an `unsafe extern` block declares `unsafe` included, has a `Safety` heading in its docs, at any level (`# Safety`, `## Safety`) and outside code blocks, saying what a caller must uphold. A trait impl's methods take their trait's. Clippy's `missing_safety_doc` checks only public items.
- `budget`: Each crate's `#[expect]` lints (each lint an `#[expect]` names, inner, outer, through `cfg_attr` or in a `macro_rules!` body) number exactly what `budget.toml`'s `[expect]` table gives it, its lines starting `// INVARIANT:` what `[invariant]` does, `// wall-clock:` what `[wall-clock]` does and `// EXTERNAL:` what `[external]` does, in the files its targets reach; each manifest's `allow`ed lints, but those `workspace-lints` requires, what `[allow]` gives its path. Zero for one a table doesn't list. Other workspaces' crates count too, but not a Dylint library's UI cases, nor test code's `#[expect]` of `expect_used`, `panic` and `dbg_macro`, benchmarks and integration tests included.
- `generated-lints`: Rust files `.gitattributes` marks `linguist-generated` contain no lint attribute (`allow`, `expect`, `warn`, `deny` or `forbid`, inner or outer): their exceptions sit on their `mod` declaration.
- `rust-comments`: Rust files that aren't generated hold only doc comments (`///`, `//!`), `// SAFETY:` comments, `// INVARIANT:` comments, `// wall-clock: <why>` comments, which say why the test below has to poll or sleep, and `// EXTERNAL:` comments, which state a fact forced on the code by a dependency, platform, vendor or protocol it can't change, with a link to the issue, RFC or vendor document that shows it. With a `book.toml`, a comment whose every line is an mdBook anchor, `// ANCHOR: <name>` or `// ANCHOR_END: <name>`, passes too. Any other `//` or `/* */` comment, or an `// EXTERNAL:` line whose part of the comment holds no link (`://`), fails.
- `doc-length`: The prose of each item's or module's docs, in a file that isn't generated, spans at most `standard.toml`'s `[comments] doc-lines` lines (10 by default). Code blocks and a crate root's `//!` docs don't count.
- `config-comments`: In every `Cargo.toml`, justfile (and `*.just`) and `.github` YAML file, each block of `#` comment lines spans at most `standard.toml`'s `[comments] block-lines` (6 by default), and the file holds at most `[comments] file-lines` comment lines (40 by default).
- `workspace-manifest`: Each workspace's root manifest, as `workspace-lints` finds them, sets `resolver = "3"` in `[workspace]` and `edition = "2024"` in `[workspace.package]`, and every crate of it inherits the edition with `edition.workspace = true`.
- `msrv`: When the root manifest's `[workspace.package]` sets `rust-version`, every crate of the root workspace that can be published inherits it with `rust-version.workspace = true`, and `just msrv` runs `cargo xtask standard msrv`, itself or through a recipe it runs, as does a recipe a step of `.github/workflows/ci.yml` runs. The command installs that Rust, with the targets `rust-toolchain.toml` lists, fails unless `rustc` is then that Rust, and runs `cargo check --locked` with it on those crates.
- `layout`: Every workspace crate lives under `crates/`, `apps/` or `tools/`, the `xtask` crate in `tools/xtask`, and `.cargo/config.toml` aliases `cargo xtask` to `run --locked --package xtask --`.
- `cargo-locked`: Every `cargo build`, `check`, `clippy`, `doc`, `llvm-cov`, `nextest`, `publish`, `run` and `test` run by a justfile's recipe (and a `*.just` file's), a workflow's or composite action's `run:`, or a `t3.json` command passes `--locked` (or `--frozen`). Cargo runs only as a command word, after any `NAME=value`, a keyword such as `if`, `!` or `{`, `nix develop --command`, and `env`, `exec`, `time`, `nice`, `sudo` or `timeout`, by name or path, with their options, including in a `$(…)`, backticks or a subshell; quoted text, a comment and a heredoc's body are no command, and a folded `run: >` block is one.
- `agent-files`: `AGENTS.md` sits at the root, and no `CLAUDE.md` exists. Each skill is `.agents/skills/<name>/SKILL.md`, its frontmatter's `name` is `<name>`, and `.claude/skills` is a symlink to `../.agents/skills`.
- `agents-md`: AGENTS.md names every workspace crate, by its name in backticks or its directory, and holds at most 150 lines.
- `toolchain`: `rust-toolchain.toml`, and each other workspace's own, if it has one rather than the root's, pins `channel = "stable"` and installs at least the `rustfmt` and `clippy` components. No workspace has a toolchain file under the legacy name `rust-toolchain`.
- `rustfmt-config`: `rustfmt.toml` sets `edition = "2024"`, `newline_style = "Unix"` and `use_field_init_shorthand = true`.
- `clippy-config`: `clippy.toml` sets `allow-expect-in-tests`, `allow-panic-in-tests` and `allow-dbg-in-tests` to `true`, never `allow-unwrap-in-tests`, and lists `std::sync::Mutex` and `std::sync::RwLock` in `disallowed-types`, so code locks with `parking_lot`'s.
- `nextest-config`: `.config/nextest.toml`'s default profile sets a `slow-timeout`, every `slow-timeout` in it has a `terminate-after`, and no profile or override sets `retries`.
- `workspace-dependencies`: Every dependency of a crate, of every kind and target, is inherited with `workspace = true` from its workspace's `[workspace.dependencies]`, where each `path` dependency also has a `version` unless its crate sets `publish = false`. A crate's dependency on itself, as its tests take to turn on a feature, stays in its own manifest.
- `deny-config`: `deny.toml` (or the first of `.deny.toml`, `.cargo/deny.toml` and `.config/deny.toml` cargo-deny finds), and each other workspace's own, if it has one rather than the root's, sets `unknown-registry` and `unknown-git` under `[sources]`, and `wildcards` under `[bans]`, to `"deny"`, allows at least one license, and gives every ignored advisory a `reason`: `{ id = "…", reason = "…" }`.
- `anyhow-edges`: No library depends on `anyhow` (dev-dependencies aside), unless `standard.toml`'s `anyhow-crates` lists it as a binary's edge, such as a crate holding a CLI's commands. Each listed name is a workspace crate.
- `crate-boundaries`: No crate a `[[crate-boundaries]]` entry of `standard.toml` bounds depends on a crate its `forbidden` lists, of the workspace or not. Its normal and build dependencies count, directly or through workspace crates; its own dev-dependencies count only when the entry sets `dev-dependencies = true`. Each bounded crate is a workspace crate. The rule doesn't follow the dependencies of external crates: ban those in `deny.toml`.
- `recipes`: The justfile has the recipes `validate`, `fmt`, `fmt-check`, `lint`, `standard`, `test`, `doc`, `doc-test`, `audit`, `unused` and `check-changed`. `just` alone runs `validate` or `check-changed`; `validate` runs `fmt` first (or `fmt-check`, so that it changes no files, but never both), then at least `lint`, `standard`, `test`, `doc`, `doc-test`, `audit` and `unused`; `test` takes `*ARGS`, defaulting to `--workspace`.
- `lint-crates`: `just lint` runs `cargo xtask standard lint-crates`, itself or through a recipe it runs, as does a recipe a step of `.github/workflows/ci.yml` runs. The command runs Clippy on each crate alone, warnings denied: the workspace's run unifies the features its crates turn on, so a crate that builds only with another's passes there.
- `recipes-only`: Every script of `t3.json` runs `just` first. No line of a workflow's or composite action's `run:` runs `cargo` in any of its commands, including in a `$(…)`, backticks or a subshell, read as `cargo-locked` reads them, unless `standard.toml`'s `cargo-in-ci` lists the whole line that holds `cargo`. Each listed line is one a `run:` holds.
- `t3-setup`: A recipe `t3.json` runs on worktree creation that runs Cargo, itself or through the recipes it runs with `just` as a command word, read as `cargo-locked` reads them (as in `just build` or `nix develop --command just build`), sets `CARGO_BUILD_JOBS` to a default, half the cores, that a set one overrides (or exports it only when `cargo config get build.jobs` finds no setting), and runs the build with `nice -n 10`, both in its own body.
- `ci-shape`: `.github/workflows/ci.yml` runs on `merge_group`, and has a `ci` job that runs `if: always()` or `if: ${{ !cancelled() }}`, the second skipping it in a cancelled run (a skipped required check counts as passing, so cancelling a run by hand lets its pull request merge), and so only `always()` beside a job calling the standard's `fail-fast.yml`, which cancels a failed run. `ci` needs every other job but those that need it, directly or through other jobs, and so run after it, and never that call, which watches it from outside: with `standard / pr-checks`, it is one of the repository's two required checks.
- `actions-pinned`: Every `uses:` of a workflow or composite action naming another repository's action or workflow pins it to a 40-character commit SHA, followed by a `# v…` comment giving its version.
- `workflow-permissions`: Every workflow's top-level `permissions` is exactly `contents: read`, or `{}`; a job that needs more sets its own.
- `job-timeouts`: Every job of a workflow sets `timeout-minutes`, except one calling a reusable workflow.
- `cache-saves`: Every `Swatinem/rust-cache` step's `save-if` is `false` or `${{ github.ref == 'refs/heads/main' }}`, and no composite action, nor workflow run by `pull_request`, `pull_request_target` or `merge_group`, uses `actions/cache`, which saves on a miss: they use `actions/cache/restore`, saving with `actions/cache/save` from `main`.
- `scheduled-audit`: A workflow runs `just audit` (or `cargo deny`) on a `schedule` at least weekly: a cron whose day of the month and month are `*`.
- `pr-template`: `.github/pull_request_template.md` has the headings `## What and why` and `## Testing`.
- `docs-summary`: With a `book.toml`, every Markdown page under its `src` is linked from its `SUMMARY.md`, or included in a page with `{{#include …}}`.
- `docs-check`: With a `book.toml`, `just docs` runs `cargo xtask standard docs`, itself or through a recipe it runs, as does a recipe a step of `.github/workflows/ci.yml` runs, and `[workspace.package]` names the repository, `repository = "https://github.com/<owner>/<name>"`. The command builds the book, failing on any mdBook warning, then checks the links of every Markdown file and of the built book offline with lychee, failing a link to the repository on GitHub that doesn't point at `main`.
- `docs-images`: Every image in a Markdown file, outside code and the skills synced from this crate, has alt text: `![what it shows](…)`, or an `<img>` with a non-empty `alt`.
- `crate-readme`: When `standard.toml` sets `crate-readme = true`, each library crate of the root workspace has a `README.md` beside its manifest, and its library's root includes it as the crate's docs: `#![doc = include_str!("../README.md")]`, the path relative to the root. Only that plain form counts, not one in a `cfg_attr` or built with `concat!` or `env!`.
- `wording`: No Markdown file but a synced skill's, nor `///` or `//!` comment in a Rust file that isn't generated, holds, as a word of its prose (not code, a link's destination, an HTML tag or a URL, nor part of a name such as `my_lib`, `lib.rs` or `lib@example.com`), a spelling the crate's defaults reject, such as `utilize` for `use` or `in order to` for `to`, or that `standard.toml`'s `[wording]` does, such as `"Source Origin" = "SourceOrigin"`.
- `childless-mod-rs`: A module is `foo/mod.rs` only when its directory holds another Rust file, parsed or not; otherwise it is `foo.rs`. A `mod.rs` beside an integration test's, benchmark's or example's root, such as `tests/common/mod.rs`, passes, and so does one under `src/bin`, where binaries share modules.
- `parent-mod-rs`: A module with a child module outside test code is `foo/mod.rs`, not `foo.rs` beside `foo/`: a `foo.rs` whose only children are test code, as `inline-limits` defines it, such as the `foo/tests.rs` its `#[cfg(test)] mod tests;` declares, passes, and so does a target's root. A file no target reaches is no child.
- `inline-tests`: An inline `#[cfg(test)] mod … { }` (or one whose `cfg` requires a feature named for tests) at the top level of a file a target reaches outside test code spans fewer than 50 lines or at most 30% of the file's; a larger one is a file of its own, `mod tests;`.
- `inline-limits`: `Duration::from_*` with a number, or arithmetic on numbers, sits only in a `const` or `static` item, a `const fn` or test code: a limit, timeout or size is a named constant. Test code is the item, a macro invocation's included, statement (a `let`, a macro, or an expression such as an `if`, a block or a call), match arm, field, variant or field value a test attribute such as `#[tokio::test]`, or a `cfg` requiring `test` or a feature named for tests (`test-util`), marks, the files such a module declares, and integration tests and benchmarks. No rule that walks a file's syntax, this one included, reads a Dylint library's UI cases, a lint's inputs.
- `no-json-macro`: Code outside tests, in the crates `standard.toml`'s `no-json-macro` lists, invokes no `json!`: it serializes structs. Each name there is a workspace crate.
- `errors-module`: When `standard.toml` sets `errors-module = true`, each library's `enum Error` deriving `Error`, such as `thiserror::Error`, in a module its library target reaches outside test code, is `pub` and lives in `src/errors.rs` (or `src/errors/mod.rs`), beside a generic `pub type Result` naming that `Error` (as `Error`, `self::Error` or `crate::errors::Error`), as its argument or its default: `Result<T, E = Error>` counts. A module's own error, such as `ParseVersionError`, may live in its module, and a binary's `Error` isn't checked.
- `test-sleeps`: In test code, as `inline-limits` defines it, each call of a function named `sleep` or `sleep_until`, such as `std::thread::sleep` or `tokio::time::sleep`, sits in a statement directly under a `// wall-clock: <why>` comment: a test waits on the event that shows what it waits for, and says why when nothing signals it. Calls in a function whose test attribute sets `start_paused = true` pass.
- `route-literals`: When `standard.toml`'s `route-modules` lists modules, such as `my_app::routes`, code outside them, tests and examples passes no string literal starting with `/` to `Router::route`, `route_service`, `nest` or `nest_service`, or to a `Redirect` constructor: it uses the paths those modules name. Each listed module is a file of a library or binary.
- `owned-literals`: Code outside test code, as `inline-limits` defines it, generated files and each listed enum's own module (whose `as_str` or `FromStr` spells its values) writes no value of an enum `standard.toml`'s `owned-literals` lists as a string literal, or between single quotes in one: it names the variant. A value is a variant's serde `rename`, its name in a `snake_case` or `SCREAMING_SNAKE_CASE` `rename_all`, or the string after its name in an enum a macro declares (`Variant => "value"`). Only values holding a `_` count. A macro's literals count, such as `json!`'s, unless it declares an enum; attributes and doc comments don't. Each listed enum has such a value.
- `duplicate-items`: No function body outside test code with at least 20 tokens repeats another, token for token once its local bindings (parameters and the names its patterns bind) are renamed in the order they appear; paths, fields, methods and types stay as written.
- `unit-error`: Outside test code, as `inline-limits` defines it, and generated files, no `Result` has `()` as its error, nor does an impl set `type Err = ()` or `type Error = ()`: an error says what failed, and an `Option` stands for an absence. Clippy's `result_unit_err` checks only public functions, not trait impls.
- `tracing-fields`: Outside tests, no `tracing` event or span macro (`info!`, `info_span!`, `event!`, …) records a field whose name, or a run of its dotted parts, `standard.toml`'s `denied-fields` lists: `query` denies `db.query.text`, `url.query` only `url.query` and `http.url.query`. Nor does an `#[instrument]` function in its `fields(…)`, and each one outside tests has `skip_all`: it records each argument it doesn't skip, which can hold a secret its name doesn't show. Any attribute named `instrument` counts, since an alias hides whose it is: another crate's needs a deviation.
- `skills-synced`: Each skill in `.agents/skills` that comes from sourceorigin-standard (`standard`, `cleanup`, `docs` and `review-pass`, and any other whose `SKILL.md` says it is synced) matches the crate's copy, file for file, and `.gitattributes` marks its files `linguist-generated`, so GitHub collapses them in diffs. `cargo xtask standard skills` writes them, and appends a missing `.agents/skills/<name>/** linguist-generated` line. When another `.gitattributes` unsets `linguist-generated` on a copy, it appends nothing: remove the line that unsets it.
<!-- rules:end -->

Each rule is a variant of [`Rule`]: its name is the one `standard.toml` and
violations use, and its doc is the text above.

## Configuration

A repository applies the standard in `standard.toml` at its root. Every key
is optional, and a missing file means the defaults. An unknown key, or a
rule name that doesn't exist, fails with the parser's message naming it.

```toml
# The modules that may expect `unsafe_code`, on the smallest item inside
# them that needs it. A target's root module is its crate's name, such as
# `build_script_build` for a build script.
unsafe-modules = ["my_crate::ffi"]

# The libraries that may depend on `anyhow`, each a binary's edge, such as
# a crate holding a CLI's commands. A crate with no library may anyway.
anyhow-crates = ["my-cli"]

# The lines of workflows' `run:` that run Cargo rather than a recipe, each
# whole, such as a check on the minimum supported Rust version.
cargo-in-ci = ["cargo +1.85 check --locked --workspace"]

# The crates whose code outside tests serializes structs instead of invoking
# `json!`.
no-json-macro = ["my_protocol"]

# Each library's `enum Error` lives in `src/errors.rs`, `pub`, beside a
# `Result` naming it. Unset, the crates' errors aren't checked.
errors-module = true

# Each library crate's README.md is its docs, through
# `#![doc = include_str!("../README.md")]`. Off by default; a crate without
# one takes a deviation naming it in `crates`.
crate-readme = true

# The modules that name the HTTP paths routers and redirects use; code
# elsewhere passes them no `/…` literal. Unset, paths aren't checked.
route-modules = ["my_app::routes"]

# The enums that own a set of strings, each as `<module>::<enum>`; code
# outside each enum's module names its variants rather than writing its
# values. Unset, values aren't checked.
owned-literals = ["my_api::error::ErrorCode"]

# The field names `tracing` events, spans and `#[instrument]` functions
# outside tests never record, as a name or a run of its dotted parts. Unset,
# fields aren't checked.
denied-fields = ["token", "secret", "cookie", "user_agent", "ip"]

# A crate that must not depend on the crates `forbidden` names, of the
# workspace or not, directly or through workspace crates; its tests may,
# unless `dev-dependencies = true` counts its own dev-dependencies too.
# The reason says what the crate is, completing "but it …".
[[crate-boundaries]]
crate = "my-core"
forbidden = ["my-server", "axum", "sqlx"]
dev-dependencies = true
reason = "holds the shared contracts, without a server or database"

# Rules the repository departs from, each with its reason: everywhere, or
# only in the files `paths` matches and the crates `crates` names. A
# deviation, or an entry of its scope, that excuses no violation is one.
[deviations]
rule-name = "why the repository departs from it everywhere"
other-rule = { reason = "why", paths = ["crates/generated/**"], crates = ["vendored"] }

[comments]
# The most lines of prose an item's or module's docs may span, code blocks
# and a crate root's `//!` docs aside.
doc-lines = 10
# The most lines a `#` comment in a manifest, justfile or `.github` YAML
# file may span, and the most comment lines such a file may hold.
block-lines = 6
file-lines = 40

# Spellings the docs and doc comments reject, each with the one to write
# instead, on top of the crate's defaults. An entry replaces the default for
# its spelling, and one preferring a default's spelling to itself keeps it,
# in that case only.
[wording]
"Source Origin" = "SourceOrigin"
"leverage" = "leverage"

[check-changed]
# Crates that build another without depending on it, such as a build
# script compiling a crate it embeds: a change to `built` reaches `builder`.
builds = [{ builder = "daemon", built = "dashboard" }]

[pr-checks]
# The pull request checks' settings, which they read and validate
# themselves (see below).
scopes = ["daemon", "cli"]
```

`wording` also rejects, by default, words a doc can do without, each with a
plain one that `--fix` swaps in without changing the sentence around it,
such as `utilize` for `use`. The list is `DEFAULT_WORDING`, in
[`src/config/mod.rs`](https://github.com/sourceorigin-dev/standard/blob/main/crates/sourceorigin-standard/src/config/mod.rs).
A repository that needs one of them, as a word of its domain, keeps it in
`[wording]`, listing each case it writes. A deviation scoped to `paths`
turns the whole rule off in those files instead.

`budget.toml`, beside it, holds each crate's number of `#[expect]` lints
(an `#[expect(a, b)]` counts two), of `// INVARIANT:` lines, which state a
fact the code relies on that neither the types nor a test can hold, of
`// wall-clock:` lines, which say why the test below has to poll or sleep,
and of `// EXTERNAL:` lines, which state a fact forced on the code by a
dependency, platform, vendor or protocol it can't change, with a link that
shows it, in the files its targets reach, a crate of another workspace in the
repository (such as one on its own toolchain) included, but not a Dylint library's UI
cases, whose `#[expect]`s are what they test. It also holds each manifest's
number of lints set to `allow`, by its path. Each count must equal its
budget: more fails until the number is raised, which the owner reviews
through `CODEOWNERS`, and fewer fails until it is lowered, which `--fix`
does with no approval needed. So every new exception shows as a raised
number. A crate or manifest a table doesn't list has none:

```toml
[expect]
piqueld = 3
piquelctl = 1

[invariant]
piqueld = 2

[wall-clock]
piqueld = 4

[external]
piqueld = 1

[allow]
"Cargo.toml" = 1
```

## Commands

[`rules::run`] is the whole `cargo xtask standard` command line, given the
arguments after `standard`, and `--help` prints its usage:

- `cargo xtask standard`, which `just standard` and CI run, runs
  [`rules::check`] and prints each violation with its location, rule and
  fix, then how to challenge the rule, suggesting a deviation scoped to its
  file.
- `cargo xtask standard --fix` first runs [`rules::fix`], which makes the
  fixes that need no judgement and prints each, such as adding
  `[lints] workspace = true`, making a workspace lint at `deny` or `forbid`
  `warn` (never an `allow`), making a Clippy lint the standard turns off
  `allow`, adding a required or turned-off lint the workspace lacks,
  making a crate inherit the workspace's edition or its `rust-version`,
  setting a budget of `budget.toml` to what the crate holds, moving a
  childless `foo/mod.rs` to `foo.rs` when that can't change what it reads,
  moving inline tests over their share of a file to a file of their own
  (`cargo fmt` then reflows the lines a move made shorter), removing a
  stale deviation or entry of one, or syncing the skills. It edits each
  TOML file as a document, so its layout and comments stay. A deviation
  keeps it from fixing what its scope excuses, and two fixes that conflict
  on one file stop it before it changes anything.
- `cargo xtask standard report` prints [`rules::report`] as JSON: each
  rule's violations and deviation, deviated or not, with the repository's
  `#[expect]` attributes by lint and reason, its `// INVARIANT:`,
  `// wall-clock:` and `// EXTERNAL:` lines, counted over the files the
  `budget` rule counts, and the lints `[workspace.lints]` allows, but those
  the standard turns off. The
  monthly cleanup pass aggregates them across repositories to find the rules
  causing the most friction.
- `cargo xtask standard rules` prints [`rules::describe`], the list above.
- `cargo xtask standard skills` runs [`rules::sync_skills`], which writes
  the crate's [skills](#skills) into `.agents/skills`, marks them
  `linguist-generated` in `.gitattributes`, and prints each file it
  changed.
- `cargo xtask standard msrv [options]` installs the Rust
  `[workspace.package]`'s `rust-version` promises, with the targets
  `rust-toolchain.toml` lists, fails unless `rustc` is then that Rust (a
  `cargo` that isn't rustup's proxy, such as a Nix shell's, would check
  with its own), and runs `cargo check --locked` with it on every crate
  that can be published, passing the options on, such as
  `--all-features`. The `msrv` rule wants `just msrv` to run it, and CI to
  run it through a recipe, so no repository reads `rust-version` or lists
  its published crates in a script of its own.
- `cargo xtask standard docs` builds the book with `mdbook build`, failing
  on any warning, then checks the links of every Markdown file (but the
  book's `SUMMARY.md`, which mdBook checks) and of the built book with
  `lychee --offline`, which reads the repository's `lychee.toml`. A link
  to the repository's GitHub, from `[workspace.package]`'s `repository`,
  resolves to the checkout when it points at `main`, and fails on any
  other branch or commit. The `docs-check` rule wants `just docs` to run
  it, and CI to run it through a recipe.
- `cargo xtask standard lint-crates [--package <crate>]...` runs `cargo
  clippy --locked --package <crate> --all-targets -- -D warnings` on each
  crate it names, or on every crate of the workspace, one at a time. Cargo
  unifies the features the crates of one run turn on, so a crate that
  builds only with a feature another enables passes the workspace's run
  and fails here. The `lint-crates` rule wants `just lint` to run it, and
  CI to run it through a recipe.

[`Rule`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/rules/enum.Rule.html
[`rules::run`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/rules/fn.run.html
[`rules::check`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/rules/fn.check.html
[`rules::fix`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/rules/fn.fix.html
[`rules::report`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/rules/fn.report.html
[`rules::describe`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/rules/fn.describe.html
[`rules::sync_skills`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/rules/fn.sync_skills.html

## Skills

The crate ships the agent skills every repository shares, so they are
written once and can't drift apart:

- `standard`: how an agent fixes a violation, uses `--fix`, and asks the
  user instead of working around a rule; and how to add a rule here.
- `cleanup`: the monthly cleanup pass. It measures the repository, ranks the
  rules by friction from `cargo xtask standard report`, finds the missing
  ones from the mistakes agents repeat, answers the
  judgement checks no rule can enforce, and runs one agent per area, with
  reviews, a boundary lane and a fix PR per bug.
- `docs`: how to write the user guide, the developer guide's recipes and
  doc comments, and the brief of the doc comment review a fresh subagent
  runs before a pull request opens.
- `review-pass`: a read-only review of the repository for dead, redundant
  and unnecessary code, handling of cases that can't happen, and simpler
  designs. One reviewer per area reports each finding with its evidence, a
  second model tries to refute it, and the owner picks from one ranked list
  which suggestions ship as pull requests.

`cargo xtask standard skills` writes each into `.agents/skills/<name>/`,
its `SKILL.md` saying it is synced and where to change it, and appends
`.agents/skills/<name>/** linguist-generated` to `.gitattributes` where no
line marks it, so GitHub collapses the copies in diffs. The
`skills-synced` rule fails while a copy is missing, differs from the
crate's or isn't marked generated, or the crate no longer ships it, and
`--fix` syncs them. What differs per repository comes from the
repository's own files: its issue tracker, surfaces and hazards from
`AGENTS.md`, its documentation page, and its areas from the workspace's
layout. Skills of the repository's own, without the marker, are left alone.

## Pull request checks

Some rules are about a pull request itself rather than the code, so
`.github/workflows/pr-checks.yml` in this repository checks them, reading
the pull request through the GitHub API, without a checkout or a toolchain.
Each check is a job, and a finding says what to fix and how to challenge the
check: a deviation in `standard.toml`, or a change to the check here.

- `pr-title`: the title is a Conventional Commit, `type(scope)!: subject`,
  of type `feat`, `fix`, `refactor`, `docs`, `test`, `chore`, `ci`, `perf`,
  `build` or `revert`, and of a scope the repository allows, if any.
- `pr-body`: the description has every heading of the repository's
  `.github/pull_request_template.md`, each with more than the template's
  comments under it, but `## Measured`, which `measured` checks. An issue
  link is optional; one that closes an issue reads `Fixes #123`, or
  `Fixes PQD-123` where issues live in Linear.
- `new-dependency`: a pull request that adds an entry to
  `[workspace.dependencies]`, or an exception to `deny.toml` (an ignored
  advisory, an allowed license, a skipped duplicate, an allowed source),
  has a `## Dependencies` section in its description saying why.
- `lint-exceptions`: a pull request that loosens a rule needs approval:
  any change to `standard.toml`, `clippy.toml`, `deny.toml`, `dylint.toml`
  or `.cargo/config.toml`, under its name or the one it is renamed from, and
  a budget of `budget.toml` that rises or appears. A change to
  `standard.toml` that only tightens it needs none: one that removes
  deviations, removes entries from a deviation's `paths` or `crates`,
  rewords a reason, or moves a `[pr-checks]` setting to its stricter side
  (fewer `scopes`, more `measured-paths`, `enforce-lint-exceptions`
  turned on), and changes nothing else; a change to `approvers`,
  `issue-prefix` or `frozen-files` always needs approval. As each budget equals its count, every new
  `#[expect]`, `// INVARIANT:`, `// wall-clock:`,
  `// EXTERNAL:` or lint a manifest sets to `allow` shows as one. Approval is the
  `approved-exception` label, added by one of the `approvers`. It stands
  while every file the check flags, and every Rust file or manifest whose
  exceptions the pull request changes, reads the same at the head commit as
  at the commit that was the head when the label was added: a push that
  changes only other files keeps it, and one that changes such a file, such
  as `budget.toml` or a file holding an approved `#[expect]`, needs it added
  again, a rebase onto a `main` that changed one of them included. A file
  holds exceptions when a line of the pull request's diff of it, changed or
  one of the three shown around a change, starts an exception attribute or
  gives its `reason`, holds a marker, or allows a lint or opens a lints
  table in a manifest. The head
  repository's activity log for the pull request's branch dates each push,
  and its newest entry must have moved the branch to its head commit. With
  no such entry,
  as for a fork the job's token can't read, there is no approval. The job's
  summary lists every exception, approved or not.
- `frozen-files`: a file matching a glob of `frozen-files` that exists on
  the base branch, such as an applied migration, is not modified, renamed
  or deleted, and a new one starts with a comment saying what it changes. A
  deliberate change to an existing one needs the same approval as a lint
  exception, which stands while the files it flags don't change. Only a
  pull request can check this: on `main` there is nothing to compare with.
- `measured`: a pull request that changes a file matching a glob of
  `measured-paths`, such as a rule's or a lint's source, or renames one
  from such a path, lists every hit the change adds or removes on the
  repositories it runs on under a `## Measured` heading of its
  description, so its author sees each false positive before it ships.
  Each hit is a row of a `| Repository | Hit (file:line) | Verdict |`
  table, whose verdict is `true positive` or `false positive: <what this
  pull request does about it>`; a change that makes none says `No hits`.
  Deleting such a file makes no hit, so needs neither. With no
  `measured-paths`, the default, it checks nothing.

A repository calls it from `.github/workflows/pr.yml`, pinned to a commit of
this repository's `main`, with the crate's version in the comment. It runs
on `pull_request_target`, so GitHub takes the workflow and its scripts from
the default branch, the checks read their settings at the pull request's
base, and a pull request can't loosen the checks it is checked by. That is
safe: no step checks out or runs the pull request's code, and the token
only reads. In a public repository, its `pull_request_target` runs start
only once an Actions event policy allows that event for `pr.yml`. Labels
re-run it, as some checks accept one:

```yaml
name: PR

on:
  pull_request_target:
    types: [opened, edited, synchronize, reopened, labeled, unlabeled]
  merge_group:

concurrency:
  group: ${{ github.workflow }}-${{ github.event.pull_request.number || github.ref }}
  cancel-in-progress: true

permissions:
  contents: read

jobs:
  standard:
    uses: sourceorigin-dev/standard/.github/workflows/pr-checks.yml@<sha> # v0.3.0
    permissions:
      contents: read
      pull-requests: read
      issues: read
```

Its settings are the `[pr-checks]` table of `standard.toml`, read at the
pull request's base; an unknown key or a value of the wrong kind fails
every check, naming its line:

```toml
[pr-checks]
# The scopes a title may take. Without them, a title takes none.
scopes = ["daemon", "cli", "web"]
# What precedes an issue's number where the repository's issues live: `#`
# by default, or a Linear team's key and a dash.
issue-prefix = "PQD-"
# Who may approve an exception with the `approved-exception` label.
approvers = ["PiquelChips"]
# `false` only reports exceptions, as a repository adopting the check
# starts; `true` by default.
enforce-lint-exceptions = true
# The files that never change once on the base branch.
frozen-files = ["crates/*/migrations/*.sql"]
# The files, such as a rule's or a lint's source, whose change lists and
# judges each hit under `## Measured`: here, as an example, the standard's
# own rule and lint sources.
measured-paths = ["crates/sourceorigin-standard/src/rules/*.rs", "lints/src/*.rs"]

# The checks the repository departs from, each with its reason: their
# findings pass as notices.
[pr-checks.deviations]
pr-title = "why the repository departs from it"
```

The repository's ruleset requires two checks: `ci`, the summary of
`ci.yml`, for the code, and `standard / pr-checks`, the summary of these
checks, for the pull request. They can't share one: editing a description
or labelling re-runs these checks, and `ci.yml` re-running on each would
either rebuild everything or replace a failed `ci` with one that skipped
the code. A merge group passes them, its pull requests having passed.
`CODEOWNERS` gives the owner the files that loosen a rule:

```text
/standard.toml @PiquelChips
/budget.toml   @PiquelChips
/clippy.toml   @PiquelChips
/deny.toml     @PiquelChips
```

## Failing fast in the merge queue

A merge group's CI run can stop at its first failed job, so the queue drops
that group and moves on without waiting for the rest. Call
`.github/workflows/fail-fast.yml` as a job of `ci.yml`, pinned as `pr.yml`
pins the pull request checks. The job grants its token `actions: write`,
all the workflow asks for:

```yaml
jobs:
  # Merge queue: cancels the run at the first failed job.
  fail-fast:
    uses: sourceorigin-dev/standard/.github/workflows/fail-fast.yml@<sha> # v0.3.0
    permissions:
      actions: write
```

On `merge_group` only, its `fail-fast / cancel` job polls the run every 30
seconds and cancels it once a job fails, is cancelled or times out. It
stops polling once the `ci` job starts, which reports the run's result from
then on, and after 60 minutes. The `ci` job doesn't need it, since it
waits on `ci`, and `ci-shape` fails a `ci` that does. `ci-shape` spares a
job calling it from `sourceorigin-dev/standard`, never a local copy. `ci`
then runs `if: always()`: cancelling the run skips a `ci` running
`if: ${{ !cancelled() }}`, and a skipped required check counts as passing,
so `ci-shape` fails that pair.

## `check-changed`

Run `just check-changed [base]` at the repository root. In Git this checks
changes since the merge base of `HEAD` and `base` (default `origin/main`).
It includes staged and unstaged edits, deletions, both names of a rename
and non-ignored new files. A missing base fails the command.

An xtask that computes its own comparison can pass the base description
and a set of changed paths to [`Ci::run_with_paths`]. Use paths relative to
the repository root with `/` separators and no `.` or `..` components.
A leading `./` is ignored. Include both names of a rename and deleted paths.
Propagate comparison errors before calling the runner. An empty set means
nothing changed.

- It reads `.github/filters.yml`, the path filters CI's `changes` job passes
  to dorny/paths-filter, and matches the changed paths as paths-filter does:
  picomatch globs with `dot: true`, YAML anchors resolved, `!` negating a
  pattern, and the `predicate-quantifier` (`some`, `every` or
  `some-with-excludes`) of the workflow's paths-filter step.
- It reads each job of `.github/workflows/ci.yml` in order: the filters
  that start it, and the `just` recipes its steps' `run:` scripts call,
  each call in its order, a recipe two steps run twice. It plans a ready
  pull request's run: it evaluates each `if:`, bare or inside a `${{ … }}`
  that is the whole value, with `github.event_name` as `pull_request` and
  `github.event.pull_request.draft` as false. A job with no `if:` runs on
  every change.
- An `if:` it reads is a boolean built from comparisons with `==` or `!=`
  of properties and string literals, `!`, and `&&`, `||` and parentheses,
  read left to right as GitHub reads them, with no function call. An ASCII
  string compares ignoring case, and so do identifiers such as output
  names. `needs.changes.outputs.<name> == 'true'` holds on the filters the
  output holds on, when the job needs `changes` itself. Two outputs join by
  `||`; by `&&`, only when one's filters hold the other's. Any other
  comparison, such as `runner.os == 'Linux'`, is unknown, and drops out
  only when an operand before it decides the result:
  `github.event_name != 'push' || <unknown>` always holds, and
  `github.event_name == 'push' && <unknown>` never. So
  `github.event_name != 'push' && (needs.changes.outputs.rust == 'true' ||
  needs.changes.outputs.deny == 'true')` starts a job on `rust` or `deny`.
- An output's definition is read the same way, as a whole `${{ … }}`
  with nothing around it, with `steps.<id>.outputs.<filter> == 'true'`
  holding on the filter, so that it exports `true` or `false`; or it is a
  whole `${{ steps.<id>.outputs.<filter> }}`, which paths-filter sets to
  `true` or `false`. The paths-filter step must run on a ready pull request
  when a job or step calling a recipe runs on its outputs. A job that calls
  a recipe may need only `changes`, which must need no job and run on
  every ready pull request: `check-changed` doesn't plan the order of jobs,
  nor skip a job after one it needs fails. A matrix job whose legs run the
  same steps, such as one per `os`, plans once, as a local run is on one
  machine.
- It reads each script as the
  shell does: only a `just` that is a command word calls a recipe, as in
  `(just lint)` or `nix develop --command just docs`, not one in quotes, a
  comment, a heredoc or another command's arguments, as in
  `echo just lint`, and `just --version` or `just --list=web`, given only
  options, before any `--`, of which one only prints information, calls
  none.
  Each `${{ … }}` is one word, which GitHub fills in before the shell runs.
  A matrix job whose step runs
  `${{ matrix.<key> }}`, and whose `strategy.matrix` is only a non-empty
  `include`, is one job per entry, as CI runs its legs in parallel: each
  runs its entry's `<key>` script at that step, and is named after the
  entry's `name`, such as `rust (lint)`, else its script's first line, else
  its position.
  A job that runs no recipe, such as the `ci` summary job or one that runs
  `cargo` or a reusable workflow, runs nothing here, and the summary lists
  it as left to CI.
- It runs the recipes of each job the matched filters start, but those
  whose step has an `if:` of its own that the change doesn't meet: a job
  that audits dependencies only when they change carries
  `if: needs.changes.outputs.deny == 'true'` on its `just audit` step, and
  `check-changed` reads that from `ci.yml`. It reads a step's `if:` as it
  reads a job's. Each recipe runs as
  `just <recipe>` on the whole workspace, unless the repository's table
  gives it. Recipes that take crates run on the crates the change touches
  and every crate depending on them, from `cargo metadata`, plus the
  `builds` edges of `standard.toml`. A path the filters cover but no crate
  owns, such as `Cargo.lock`, widens them to the whole workspace.
- A failed check skips the rest of its job, as a failed step does in CI
  unless it has `continue-on-error`, which `check-changed` doesn't follow
  for a step or job that calls a recipe. The other jobs, and the other
  legs of a matrix job, still run.
- It leaves slow jobs to CI and prints their commands, prints a summary of
  every check (passed, FAILED, skipped or left to CI, with the reason), and
  fails if a check failed.

The repository's xtask holds only what `ci.yml` can't say: a [`Ci`] table
of the [`Recipe`]s that run otherwise than as `just <recipe>` on the whole
workspace, each with its local command and its [`Run`]: on the crates the
change reaches, only when it reaches named crates, or only in CI, with the
reason. The whole workspace is the default, so a [`Run::Workspace`] entry
only gives the local command of a recipe CI passes arguments, as
`check-changed` can't tell which to run here: `just publish` without CI's
`--dry-run` would publish. A recipe applies in every job that runs it, so the
table gives it once, and compares by its path through the justfile's
modules, which `just --dump` lists: `just web test --fast` runs `web test`,
which `just web` doesn't. [`Ci::check_workflow`], called from a unit test,
fails when `check-changed` can't follow the workflow:

- a job or step whose `if:` reads an output `changes` doesn't set, even
  in an `if:` it doesn't evaluate but not in a string, or an output that
  reads a filter `.github/filters.yml` doesn't have;
- a job that calls a recipe, or a step that calls one, whose `if:` it can't
  read as above: one whose truth stays unknown, such as
  `needs.changes.outputs.rust != 'true'`, `runner.os == 'Linux'`, or
  `needs.changes.outputs.rust == 'true'` in a job that doesn't need
  `changes`; one that calls a function, such as `always()`, `failure()` or
  `fromJSON(…)`, as a status function replaces the implicit `success()`;
  one comparing a string that isn't ASCII; a scalar such as `false`; or
  text around its `${{ … }}`, which CI reads as a string;
- a job that calls a recipe and needs a job other than `changes`, even one
  calling none, or needs a `changes` that needs a job or whose `if:` may
  skip it;
- a job that calls a recipe, or a step that calls one, with a
  `continue-on-error:` other than `false`;
- a paths-filter step whose `if:` may skip it on a ready pull request, when
  a job or step calling a recipe runs on its outputs;
- a `changes` output that a job or step calling a recipe runs on, whose
  definition it can't read, such as `${{ steps.filter.outputs.rust !=
  'true' }}`, or `${{ github.event_name == 'pull_request' && 'false' }}`,
  which exports a string; and, when a job calling a recipe needs `changes`,
  any output whose definition may fail it, such as one calling a function;
- a `just` it can't read as a recipe: one followed by an expression, such
  as `just ${{ matrix.recipe }}` or `just web ${{ matrix.recipe }}`, by a
  flag or assignment, such as `just --quiet lint`, by a quoted word, by a
  word that is neither a recipe nor a module of the justfile, by
  nothing but redirects, or by only options none of which only prints
  information, such as `just --quiet` or `just -fsite/justfile`, each of
  which runs a default recipe, or by `--` and a word, as in
  `just -- --list`;
- a `just`, or a command that is an expression, in a `working-directory`
  other than `.`, from the step, the job's `defaults.run` or the
  workflow's, after a `cd` or `pushd` in its script, even one that
  returns to the root, as in `cd site && just docs` or
  `builtin cd site && just docs`, or in a wrapper that changes directory,
  as in `env -C site just docs`, where `just` may read another justfile;
- a command that is an expression, even after `&&` or an assignment, as in
  `make && ${{ matrix.run }}`, but for a whole `run:` script
  `${{ matrix.<key> }}` whose matrix is only a non-empty `include` whose
  entries each hold `<key>`;
- a recipe CI passes arguments that the table doesn't give;
- a recipe of the table that no job runs, or that the table gives twice.

[`Ci::run`] checks the same before running anything.

[`Ci`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/check_changed/struct.Ci.html
[`Recipe`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/check_changed/struct.Recipe.html
[`Run`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/check_changed/enum.Run.html
[`Run::Workspace`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/check_changed/enum.Run.html#variant.Workspace
[`Ci::check_workflow`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/check_changed/struct.Ci.html#method.check_workflow
[`Ci::run_with_paths`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/check_changed/struct.Ci.html#method.run_with_paths
[`Ci::run`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/check_changed/struct.Ci.html#method.run

## Wiring it into a repository's xtask

The repository's `tools/xtask` depends on the crate from crates.io, hands
the arguments after `standard` to [`rules::run`], and gives `check-changed`
the recipes of `ci.yml` that don't run as `just <recipe>` on the whole
workspace. Here the `lint`, `test` and `doc-test` recipes take
`--package=<crate>` arguments, and CI runs `just build --release`, which
runs here as `just build`:

```rust,no_run
use std::process::ExitCode;

use sourceorigin_standard::check_changed::{Ci, DEFAULT_BASE, Recipe, Run};
use sourceorigin_standard::{rules, workspace};

/// The recipes of .github/workflows/ci.yml that don't run as
/// `just <recipe>` on the whole workspace.
const CI: Ci = Ci {
    recipes: &[
        Recipe { command: &["just", "build"], run: Run::Workspace },
        Recipe { command: &["just", "lint"], run: Run::Crates { libraries_only: false } },
        Recipe { command: &["just", "test"], run: Run::Crates { libraries_only: false } },
        Recipe { command: &["just", "doc-test"], run: Run::Crates { libraries_only: true } },
        Recipe { command: &["just", "openapi-check"], run: Run::Only(&["daemon"]) },
        Recipe { command: &["just", "test-browser"], run: Run::InCi("slow, so drafts skip it too") },
    ],
};

/// `cargo xtask standard [--fix | report | rules | skills | msrv [options] | docs | lint-crates [--package <crate>]...]` and
/// `cargo xtask check-changed [base]`. A real xtask parses its tasks with
/// clap or by hand, and wraps errors with anyhow's context.
fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let root = workspace!().root();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["standard", rest @ ..] => Ok(rules::run(root, rest)?),
        ["check-changed", base @ ..] => {
            Ok(CI.run(root, base.first().copied().unwrap_or(DEFAULT_BASE))?)
        }
        _ => Err("usage: cargo xtask (standard [--fix | report | rules | skills | msrv [options] | docs | lint-crates [--package <crate>]...] | check-changed [base])".into()),
    }
}

/// Fails while `check-changed` can't follow ci.yml with the table.
#[test]
fn ci_matches_the_workflow() {
    CI.check_workflow(workspace!().root()).expect("check-changed follows ci.yml and filters.yml");
}
```

An xtask parsing its tasks with clap takes them as a trailing list and
leaves `--help` to [`rules::run`]:

```rust,ignore
/// Check the engineering standard's rules, or run one of its commands.
#[command(disable_help_flag = true)]
Standard {
    /// `--fix`, `report`, `rules`, `skills` or `--help`.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    args: Vec<String>,
},
```

Its justfile runs the rules as `just standard`, which CI runs in a job of
its own on every change, and `check-changed` as `just check-changed`:

```just
# The standard's rules; `cargo xtask standard rules` lists them.
standard:
    @cargo xtask standard

# CI's quick checks, for only what changed since the merge base with a branch.
[positional-arguments]
check-changed *ARGS:
    @cargo xtask check-changed "$@"
```

## Running commands from an xtask

An xtask's own tasks, such as a release or a benchmark, run their commands
through the crate's [`Workspace`], as its checks do:

```rust,no_run
use sourceorigin_standard::{CommandExt, workspace};

fn bench() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = workspace!();
    workspace
        .command("cargo")
        .args(["build", "--locked", "--release", "--package", "my-cli"])
        .run()?;
    let binary = workspace.target_dir()?.join("release/my-cli");
    let commit = workspace.command("git").args(["rev-parse", "HEAD"]).read()?;
    println!("benchmarking {} at {commit}", binary.display());
    Ok(())
}
```

- [`workspace!`] is the repository's root, from the xtask's own
  `CARGO_MANIFEST_DIR`, two directories up, where the `layout` rule puts
  `tools/xtask`. Its path holds no `..`, so it equals the paths git prints.
- [`Workspace::command`] runs a program from the root, without the
  `CARGO_PKG_*` and `CARGO_MANIFEST_DIR` variables `cargo run` gave the
  xtask: build scripts that track them would make every nested build, and
  the next ordinary one, recompile. Cargo takes `--locked` after the
  subcommand: before it, an external subcommand such as `llvm-cov` never
  sees it.
- [`Workspace::target_dir`] is the directory Cargo builds into, as
  `cargo metadata` names it, `CARGO_TARGET_DIR` and Cargo's configuration
  included.
- [`CommandExt::run`] runs a command with the terminal's streams, and
  [`CommandExt::read`] returns its standard output without trailing
  whitespace. Each fails with a [`CommandError`] naming the command, its
  exit status and, for `read`, its standard error.

### Coverage per crate

[`Workspace::coverage`] runs the workspace's tests with
`cargo llvm-cov nextest --locked --workspace`, the arguments it is given
following, then prints each workspace crate's covered lines and functions,
and their total. The arguments go to the test run only, so one that picks
the build, such as `--release`, makes the table show another build's
coverage, stale or zero, without failing:

```rust,no_run
/// `cargo xtask coverage [ARGS]`: `just coverage` passes the arguments on.
fn coverage(args: &[String]) -> Result<(), sourceorigin_standard::CoverageError> {
    let args = args.iter().map(String::as_str);
    sourceorigin_standard::workspace!().coverage(["--all-features", "--html"].into_iter().chain(args))
}
```

```text
crate                                    lines                functions
my-core                        504/6795   7.4%           73/1158   6.3%
xtask                              5/58   8.6%              1/10  10.0%
total                          509/6853   7.4%           74/1168   6.3%
```

It names each file's crate from `cargo metadata`, so a crate needs no
setup. What a repository's tests need first, such as a scratch database,
stays in its recipe. `cargo-llvm-cov` and `cargo-nextest` must be
installed.

[`Workspace::coverage`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/struct.Workspace.html#method.coverage

### Release steps

The repositories release differently, so the crate ships the steps they
share, in [`release`], rather than one command. A `cargo xtask release`
orders them and adds its own:

```rust,no_run
use sourceorigin_standard::release::{Release, Version};
use sourceorigin_standard::workspace;

/// `cargo xtask release [version] [--dry-run]`, from the latest `main`.
fn release(requested: Option<Version>, dry_run: bool) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = workspace!();
    let release = Release::new(workspace, dry_run);
    let version = release.next_version(requested)?;
    release.set_version(version)?;
    release.check_clean()?;
    release.step(workspace.command("cargo").args(["publish", "--locked", "--workspace"]))?;
    release.tag(version, &format!("my-project {version}"))?;
    release.close_milestone(version)?;
    Ok(())
}
```

When `set_version` changes files, the run stops at `check_clean`: merge the
version, then run it again from `main`. When the workspace has the version
already, as before a first release, the run publishes it. A dry run prints
the steps of both runs.

- [`Version`] is `major.minor.patch`, parsed with `str::parse`. Its
  [`tag`] is `v<version>`, and its [`milestone`] is `v<major>.<minor>`.
- [`Release::check_clean`] fails while the working tree has uncommitted or
  untracked changes. A caller with an `--allow-dirty` flag skips the call.
- [`Release::next_version`] is the version to release: the one requested,
  else the workspace's until it has a tag on `origin`, else the next minor
  version. A first release takes the version the workspace starts with. It
  fails for a version already released or lower than the workspace's.
- [`Release::set_version`] sets `version` in the root manifest's
  `[workspace.package]`, in each path dependency of
  `[workspace.dependencies]` that has a version and whose crate has
  `version.workspace = true`, and in `Cargo.lock`. A `=` before a requirement
  stays, and so does the version of a crate that has its own. It changes
  nothing once they have the version, so it can run again. Committing the
  change is up to the repository.
- [`Release::previous`] is the version released before another, or `None` for
  a first release. It fetches that version's tag.
- [`Release::tag`] tags `HEAD` `v<version>`, annotated, and pushes the tag.
- [`Release::close_milestone`] closes the version's open milestone with
  `gh`, or prints that none is open, as for a patch release.
- [`Release::step`] runs any other command that changes something outside
  the checkout, such as `cargo publish` or `gh release create`, as the
  others do.

In a dry run, each step that changes something outside the checkout prints
its command, quoted as a shell takes it, instead of running it, and
`set_version` changes no file. The others only read, or fetch a tag, so they
run either way. Tags count as releases only when they are `v` and a
[`Version`], so a nightly's never does.

### Release notes

[`Notes::draft`] drafts a release's notes in Markdown from the squash
commits since the previous release, for a person to review before they
ship:

```rust,no_run
use sourceorigin_standard::release::{FirstRelease, Notes, Release, Style, Version};
use sourceorigin_standard::workspace;

const NOTES: Notes<'static> = Notes {
    project: "my-project",
    audience: "developers who use its CLI",
    style: Style::Full,
    first_release: FirstRelease::History,
};

/// The draft of `version`'s notes, to commit or print for review.
fn draft_notes(version: Version) -> Result<String, Box<dyn std::error::Error>> {
    let workspace = workspace!();
    let previous = Release::new(workspace, false).previous(version)?.map(Version::tag);
    let key = std::env::var("OPENAI_API_KEY").ok();
    Ok(NOTES.draft(workspace, previous.as_deref(), key.as_deref())?)
}
```

- `audience` completes "release notes for …" in the request.
- `style` is [`Style::Full`], up to five highlights, then every feature and
  notable fix by area, or [`Style::Brief`], up to seven highlights.
- `first_release` is what the notes hold when there is no previous release:
  [`FirstRelease::Text`], such as an introduction or nothing, or
  [`FirstRelease::History`], a description of the project drafted from its
  whole history. A first release has no upgrade notes.

With a key, such as `OPENAI_API_KEY`'s, each commit's subject and up to 500
characters of its description, 4,000 for a breaking change, are sent to
`api.openai.com`. Pass `None` to send nothing.

A commit is breaking when its subject has a `!` before the colon, or its
description has one of these:

- a `BREAKING CHANGE:` or `BREAKING-CHANGE:` footer;
- a **Breaking change** or **Upgrade note** heading, singular or plural;
- a bold label starting with **Breaking**, **Upgrade note:** or **Upgrade
  impact:**.

The notes list every breaking change. One the model leaves out is added with
its subject, its pull request, and the instructions under the footer, heading
or label. One it covers has the steps it wrote, so check them against the
pull request. Without a key, or when a request fails, the notes are those
breaking changes and a count of the fixes, or empty when nothing breaks. So a
release never needs the model. It prints a warning of whatever the model
didn't write.

[`Notes::breaking_since`] lists the breaking changes that landed after a
commit, to stop a release whose notes were reviewed before them.

### Stable releases, reviewed as a draft

A stable release's notes live in a draft GitHub release, where a person
reviews and edits them, until publishing that same release. They are never in
the repository or a pull request. GitHub Actions drafts them, so the key stays
an Actions secret and no machine that releases needs one:

```rust,no_run
use std::path::PathBuf;

use sourceorigin_standard::release::{FirstRelease, Notes, Release, Style, Version};
use sourceorigin_standard::workspace;

const NOTES: Notes<'static> = Notes {
    project: "my-project",
    audience: "developers who use its CLI",
    style: Style::Full,
    first_release: FirstRelease::History,
};

/// `cargo xtask draft-notes`, which the notes' workflow runs with the key and
/// the previous tag, empty for a first release, in its environment.
fn draft_notes() -> Result<(), Box<dyn std::error::Error>> {
    let key = std::env::var("OPENAI_API_KEY").ok();
    let previous = std::env::var("PREVIOUS").ok().filter(|tag| !tag.is_empty());
    let release = Release::new(workspace!(), false);
    release.save_notes(&NOTES, previous.as_deref(), key.as_deref())?;
    Ok(())
}

/// `cargo xtask release-pr [version] [--dry-run]`, from the latest `main`:
/// drafts the release, and opens the pull request that sets its version.
fn release_pr(requested: Option<Version>, dry_run: bool) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = workspace!();
    let release = Release::new(workspace, dry_run);
    let version = release.next_version(requested)?;
    let previous = release.previous(version)?;
    let draft = release.draft(version, &format!("my-project {version}"), || {
        release.request_notes(previous)
    })?;
    if release.version()? == version {
        println!("review {draft}, then run `cargo xtask release`");
        return Ok(());
    }
    release.check_clean()?;
    let title = format!("chore: release {version}");
    let branch = format!("release/{}", version.tag());
    let body = format!("Review and edit the notes of {draft} before this merges.");
    release.step(workspace.command("git").args(["switch", "--create", &branch]))?;
    release.set_version(version)?;
    release.step(workspace.command("git").args(["commit", "--all", "--message", &title]))?;
    release.step(workspace.command("git").args(["push", "--set-upstream", "origin", &branch]))?;
    release.step(
        workspace
            .command("gh")
            .args(["pr", "create", "--draft", "--head", &branch])
            .args(["--title", &title, "--body", &body]),
    )?;
    Ok(())
}

/// `cargo xtask release [--dry-run]`, from `main` once that pull request
/// merged.
fn release(dry_run: bool) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = workspace!();
    let release = Release::new(workspace, dry_run);
    release.check_clean()?;
    let version = release.version()?;
    release.check_notes(version)?;
    release.step(workspace.command("cargo").args(["publish", "--locked", "--workspace"]))?;
    release.tag(version, &format!("my-project {version}"))?;
    release.close_milestone(version)?;
    Ok(())
}

/// `cargo xtask publish-stable <files>`, which the workflow of the version's
/// tag runs once it built `files`.
fn publish_stable(files: &[PathBuf]) -> Result<(), Box<dyn std::error::Error>> {
    Release::new(workspace!(), false).publish_stable(files)?;
    Ok(())
}
```

1. [`Release::draft`] creates the draft release, with the notes
   [`Release::request_notes`] gets from GitHub Actions. When the version has a
   draft already, it keeps it, edits included, and drafts nothing. To start
   over, delete the draft on GitHub.
2. A person edits the notes on GitHub, and marks the version's pull request
   ready once they are right. Don't press **Publish release** there: GitHub
   would create the version's tag before its version is on `main`. Nor
   **Generate release notes**: publishing adds that list.
3. [`Release::check_notes`] stops the release while the notes aren't ready,
   before the first step that can't be undone.
4. Pushing the tag starts the workflow that builds the files, and
   [`Release::publish_stable`] publishes the draft with them. Its last request
   adds GitHub's list of pull requests to the notes and publishes them at once,
   so the list is there once, and a run that fails before it leaves the notes
   as they were reviewed. Run again after it, it only moves the `stable` tag.
   It publishes edits saved while the files upload, and fails when the draft
   was replaced meanwhile.

The first line of the draft's notes, `<!-- through <commit> -->`, is the commit
they cover, and isn't published. `check_notes` fails when a breaking change
landed after it. Add how to upgrade to the notes, then put the commit you
reviewed on that line.

Give the pull request the headings of the repository's template, or its
`pr-body` check fails. A repository that waits for the pull request and merges
it itself keeps doing so, between the two commands.

The notes' workflow is `.github/workflows/release-notes.yml`. It only reads the
repository; the draft is created by who runs the release:

```yaml
name: Release notes
run-name: Release notes of ${{ inputs.commit }}

on:
  workflow_dispatch:
    inputs:
      commit:
        description: The commit to release, on main
        required: true
      previous:
        description: The previous stable release's tag, empty for a first release

permissions:
  contents: read

jobs:
  draft:
    runs-on: ubuntu-latest
    timeout-minutes: 30
    steps:
      - uses: actions/checkout@<hash> # v<version>
        with:
          ref: ${{ inputs.commit }}
          fetch-depth: 0
          persist-credentials: false
      # Only reviewed code gets the key.
      - run: git merge-base --is-ancestor HEAD origin/main || { echo "::error::the commit isn't on main"; exit 1; }
      - uses: taiki-e/install-action@<hash> # v<version>
        with:
          tool: just
      - run: just draft-notes
        env:
          OPENAI_API_KEY: ${{ secrets.OPENAI_API_KEY }}
          PREVIOUS: ${{ inputs.previous }}
      - uses: actions/upload-artifact@<hash> # v<version>
        with:
          name: release-notes
          path: target/release-notes
          if-no-files-found: error
```

To adopt it:

1. Add the workflow, `draft-notes` to the xtask, and a recipe that runs `cargo
   xtask draft-notes` to the justfile. They must be on `main` before the first
   release that uses them.
2. Set the Actions secret `OPENAI_API_KEY` on the repository.
3. Call [`Release::draft`] where the release opens its pull request,
   [`Release::check_notes`] before it publishes, and
   [`Release::publish_stable`] in the tag's workflow. Who releases needs a `gh`
   that is logged in and can start workflows and write releases. `gh run watch`
   doesn't take a fine-grained token.
4. Delete the notes the repository keeps in files, and what reads them.

- [`Release::request_notes`] asks GitHub for the run it starts, so it never
  picks up another one. It takes only that run's notes, and only of the commit
  it asked for: [`Release::save_notes`] names their file after the commit it
  drafted them from.
- When the run fails, or has no notes of that commit, the release stops before
  it creates the draft, with the run's URL printed. Running it again starts a
  new run.
- When the key is missing or the model fails, the run still passes, with the
  notes a release has without a model. Those notes, and any that lost a
  breaking change, a feature the model had listed, or a malformed part of its
  answer, start with a warning that says what to check. The release prints one
  too, and `check_notes` fails until a person deletes it. A change the model
  never listed, as it does with internal work, gives no warning: compare the
  notes with the commits.

### Nightly and stable builds

A repository that ships builds has up to two channels, `stable` and
`nightly`: tags on their newest build's commit. [`Release::publish_stable`]
publishes a version's reviewed draft and moves the first,
[`Release::publish_nightly`] creates a nightly's release and moves the second.
What a build holds, and when it is made, is up to the repository:

```rust,no_run
use std::path::PathBuf;

use sourceorigin_standard::release::{Channel, FirstRelease, Notes, Release, Style};
use sourceorigin_standard::workspace;

const NIGHTLY_NOTES: Notes<'static> = Notes {
    project: "my-project",
    audience: "developers who use its CLI",
    style: Style::Brief,
    first_release: FirstRelease::Text(""),
};

/// `cargo xtask needs-nightly`, before building one: whether `HEAD` is newer.
fn needs_nightly() -> Result<(), Box<dyn std::error::Error>> {
    let release = Release::new(workspace!(), false);
    let build = release.build(Channel::Nightly)?;
    println!("needed={}", !release.is_published(&build)?);
    Ok(())
}

/// `cargo xtask publish-nightly <files>`, once `files` are built.
fn publish_nightly(files: &[PathBuf]) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = workspace!();
    let release = Release::new(workspace, false);
    let build = release.build(Channel::Nightly)?;
    let previous = release.previous_build(&build)?;
    let key = std::env::var("OPENAI_API_KEY").ok();
    let notes = NIGHTLY_NOTES.draft(workspace, previous.as_deref(), key.as_deref())?;
    release.publish_nightly(&format!("my-project {}", build.version), &notes, files)?;
    Ok(())
}
```

- [`Release::build`] is the build of `HEAD` for a channel, with its version,
  commit and commit time, for a repository to compile in. A nightly's version
  is the next minor version with its commit's time in UTC, such as
  `0.3.0-nightly.20261125T143012` after 0.2.x.
- [`Release::is_published`] is whether the channel is at that commit, or has a
  newer nightly. Checked before building, it skips a night without changes.
- [`Release::previous_build`] is the tag the notes start from: the channel's
  previous build, or for a first nightly the newest release.
- [`Release::publish_nightly`] uploads the files, with the notes above GitHub's
  list of pull requests. A nightly is a prerelease, so GitHub's latest release
  stays the stable one, and publishing one deletes the older nightlies published
  over 14 days ago or left as drafts. After a failure, run it again: it replaces
  a draft of the nightly, and keeps the release once published.

[`Release::archive`] packs what a build holds, the same way on Linux and
macOS, as `dist/<name>.tar.gz` in Cargo's target directory, under one
directory of that name:

```rust,no_run
use std::path::PathBuf;

use sourceorigin_standard::release::{Build, Release};
use sourceorigin_standard::workspace;

/// The archive of the CLI, from `cargo build --release`.
fn pack(build: &Build) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let workspace = workspace!();
    let name = format!("my-cli-{}-x86_64-linux", build.version);
    let files = [
        (workspace.target_dir()?.join("release/my-cli"), "my-cli"),
        (workspace.root().join("assets"), "assets"),
        (workspace.root().join("LICENSE"), "LICENSE"),
    ];
    Ok(Release::new(workspace, false).archive(&name, &files)?)
}
```

Publishing needs the whole history, `gh` with a token that can write the
repository's contents, and one publish of a channel at a time. In a workflow
of the nightly's:

```yaml
on:
  schedule:
    - cron: "7 0 * * *"
  workflow_dispatch:

permissions:
  contents: read

jobs:
  check:
    if: github.ref == 'refs/heads/main'
    runs-on: ubuntu-latest
    timeout-minutes: 10
    outputs:
      needed: ${{ steps.check.outputs.needed }}
    steps:
      - uses: actions/checkout@<hash> # v<version>
      - uses: taiki-e/install-action@<hash> # v<version>
        with:
          tool: just
      - id: check
        run: just needs-nightly >>"$GITHUB_OUTPUT"
  # `build` needs `check`, runs `if: needs.check.outputs.needed == 'true'`,
  # packs the files and uploads them as artifacts.
  publish:
    needs: build
    runs-on: ubuntu-latest
    timeout-minutes: 30
    concurrency:
      group: nightly
      cancel-in-progress: false
    permissions:
      contents: write
      # For the attestation, which `gh attestation verify` checks.
      id-token: write
      attestations: write
    steps:
      - uses: actions/checkout@<hash> # v<version>
        with:
          fetch-depth: 0
      - uses: taiki-e/install-action@<hash> # v<version>
        with:
          tool: just
      - uses: actions/download-artifact@<hash> # v<version>
        with:
          path: target/dist
          merge-multiple: true
      - run: sha256sum -- * >SHA256SUMS
        working-directory: target/dist
      - uses: actions/attest-build-provenance@<hash> # v<version>
        with:
          subject-path: target/dist/*
      - run: just publish-nightly target/dist/*
        env:
          GH_TOKEN: ${{ github.token }}
          OPENAI_API_KEY: ${{ secrets.OPENAI_API_KEY }}
```

Its recipes run the two xtask commands above. A stable build's workflow is the
same without `check` and the key, on `push` of the tags `v*` except
`v*-nightly.*`, and runs `publish-stable`. Pushing the version's tag with
[`Release::tag`] starts it.

[`Notes::draft`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Notes.html#method.draft
[`Notes::breaking_since`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Notes.html#method.breaking_since
[`Release::request_notes`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.request_notes
[`Release::save_notes`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.save_notes
[`Style::Full`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/enum.Style.html#variant.Full
[`Style::Brief`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/enum.Style.html#variant.Brief
[`FirstRelease::Text`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/enum.FirstRelease.html#variant.Text
[`FirstRelease::History`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/enum.FirstRelease.html#variant.History
[`release`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/index.html
[`Version`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Version.html
[`tag`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Version.html#method.tag
[`milestone`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Version.html#method.milestone
[`Release::check_clean`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.check_clean
[`Release::next_version`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.next_version
[`Release::set_version`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.set_version
[`Release::previous`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.previous
[`Release::tag`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.tag
[`Release::close_milestone`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.close_milestone
[`Release::step`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.step
[`Release::build`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.build
[`Release::is_published`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.is_published
[`Release::previous_build`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.previous_build
[`Release::publish_stable`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.publish_stable
[`Release::publish_nightly`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.publish_nightly
[`Release::draft`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.draft
[`Release::check_notes`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.check_notes
[`Release::archive`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/release/struct.Release.html#method.archive
[`Workspace`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/struct.Workspace.html
[`workspace!`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/macro.workspace.html
[`Workspace::command`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/struct.Workspace.html#method.command
[`Workspace::target_dir`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/struct.Workspace.html#method.target_dir
[`CommandExt::run`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/trait.CommandExt.html#tymethod.run
[`CommandExt::read`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/trait.CommandExt.html#tymethod.read
[`CommandError`]: https://docs.rs/sourceorigin-standard/latest/sourceorigin_standard/enum.CommandError.html

## Requirements

- `.github/workflows/ci.yml` has a `changes` job whose dorny/paths-filter
  step has an `id` and reads `filters: .github/filters.yml`. The other jobs
  and their steps read its outputs as `needs.changes.outputs.<name>` in
  their `if:`, and each output reads
  the filters it is built from as `steps.<id>.outputs.<filter>`.
- The filters are globs or lists of them. paths-filter's maps from change
  types to globs (`added: '**'`) and picomatch's extglobs (`!(docs)/**`) are
  rejected rather than matched differently.
- The repository's root is its Cargo workspace's root, and `just` and `git`
  are installed.
- Drafting release notes with an API key needs `curl` 8.3 or newer.
