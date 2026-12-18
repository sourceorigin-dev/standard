//! The standard's rules, each a check over a repository.
//!
//! [`check`] runs every [`Rule`] and returns its [`Violation`]s, skipping the
//! rules `standard.toml` deviates from. [`describe`] lists the rules with
//! their docs, and [`sync_skills`] writes the crate's agent skills into a
//! repository. [`run`] is `cargo xtask standard`'s whole command line.

mod actions_pinned;
mod agent_files;
mod agents_md;
mod anyhow_edges;
mod budget;
mod cache_saves;
mod cargo_locked;
mod childless_mod_rs;
mod ci_shape;
mod clippy_config;
mod command;
mod comments;
mod config_comments;
mod config_syntax;
mod crate_boundaries;
mod crate_readme;
mod deny_config;
mod docs_check;
mod docs_images;
mod docs_summary;
mod duplicate_items;
mod dylint_lints;
mod errors_module;
mod fix;
mod generated_lints;
mod inline_limits;
mod inline_tests;
mod job_timeouts;
mod justfile;
mod layout;
mod level;
mod lint_crates;
mod manifest;
mod markdown;
mod modules;
mod msrv;
mod nextest_config;
mod no_json_macro;
mod owned_literals;
mod parent_mod_rs;
mod pr_template;
mod recipes;
mod recipes_only;
mod report;
mod route_literals;
mod rustfmt_config;
mod safety_section;
mod scheduled_audit;
mod settings;
mod skills;
mod source;
mod t3;
mod t3_setup;
mod test_code;
mod test_sleeps;
#[cfg(test)]
mod tests;
mod text_file;
mod toml_file;
mod toolchain;
mod tracing_fields;
mod unit_error;
mod unsafe_modules;
mod walk;
mod wording;
mod workflow_permissions;
mod workflows;
mod workspace_dependencies;
mod workspace_lints;
mod workspace_manifest;
mod workspaces;
mod yaml;

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::ReadError;
use crate::config::{self, Config, ConfigError, Stale};
use crate::metadata::{Metadata, MetadataError};
use crate::vcs::Files;
use crate::workspace::{CommandError, Workspace};
use agent_files::AgentFiles;
use budget::Budget;
pub use command::{RunError, run};
use config_comments::Commented;
use config_syntax::Unreadable;
use docs_summary::Book;
use fix::Checked;
pub use fix::Fix;
use justfile::Justfile;
use layout::CargoConfig;
use nextest_config::NextestConfig;
pub use report::{Report, RuleReport};
use settings::Settings;
use skills::Synced;
use source::{Source, Unparsed};
use t3::T3;
use text_file::TextFile;
use toml_file::TomlFile;
use workflows::Workflow;
use workspaces::CargoWorkspace;

/// Declares the rules: each variant's doc comment is the doc [`Rule::doc`]
/// returns, its string its stable name, and its method the check it runs on
/// a [`Repository`].
macro_rules! rules {
    ($($(#[doc = $doc:literal])+ $rule:ident = $name:literal => $check:ident,)*) => {
        /// A rule of the standard. `cargo xtask standard rules` prints each
        /// with its doc.
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Deserialize, serde::Serialize,
        )]
        pub enum Rule {
            $($(#[doc = $doc])+ #[serde(rename = $name)] $rule,)*
        }

        impl Rule {
            /// Every rule, in the order they run.
            pub const ALL: &'static [Self] = &[$(Self::$rule),*];

            /// Its stable name, as `standard.toml` and violations name it.
            #[must_use]
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$rule => $name,)*
                }
            }

            /// What it enforces: what it reads, and what fails.
            #[must_use]
            pub fn doc(self) -> &'static str {
                match self {
                    $(Self::$rule => concat!($($doc, "\n"),+),)*
                }
            }

            /// Where `repository` breaks it.
            fn check(self, repository: &Repository) -> Checked {
                match self {
                    $(Self::$rule => repository.$check().into(),)*
                }
            }
        }
    };
}

rules! {
    /// In every Cargo workspace whose root manifest the standard lists,
    /// each crate's manifest has `[lints] workspace = true`, and
    /// `[workspace.lints]` sets each lint the standard requires (the `rust` and
    /// `clippy` lints of its lint block) to `warn`, Clippy's `all` and
    /// `pedantic` groups at a negative priority, so a single lint can override
    /// them, each Clippy lint it turns off to `allow`, and every other lint to
    /// `warn` or `allow`. It turns off `too_many_lines`, as it caps no
    /// function's length, `trivially_copy_pass_by_ref`, as serde passes fields
    /// by reference, and those a rule or Dylint lint replaces:
    /// `self_named_module_files` and, with the Dylint lints, `map_err_ignore`.
    WorkspaceLints = "workspace-lints" => workspace_lints,
    /// The root manifest's `[workspace.metadata.dylint]` loads the standard's
    /// Dylint lints from `https://github.com/sourceorigin-dev/standard` at a
    /// commit hash (`rev`) or a `tag`, with `pattern = "lints"`, and
    /// `unexpected_cfgs` in `[workspace.lints.rust]` lists
    /// `cfg(dylint_lib, values(any()))`, the cfg their exceptions use, in its
    /// `check-cfg`. A recipe of a justfile (or `*.just` file) runs
    /// `cargo dylint` as a command, and a step of `.github/workflows/ci.yml`
    /// names `cargo-dylint` in its `run` or a `with` input, to install it.
    DylintLints = "dylint-lints" => dylint_lints,
    /// Every Rust file the standard lists is UTF-8 text and parses
    /// as Rust.
    RustSyntax = "rust-syntax" => rust_syntax,
    /// The crates' manifests, `budget.toml`, each workspace's cargo-deny
    /// configuration and toolchain file, `rustfmt.toml`, `clippy.toml`,
    /// `.config/nextest.toml`, `.cargo/config.toml`, every `.github` YAML file
    /// and `t3.json` parse, and `just --dump` reads the justfile. Each file a
    /// rule reads is UTF-8 text; one that isn't is one violation, and the rules
    /// go on. When `cargo metadata` can't read the workspace, the file cargo
    /// names, or else the root manifest, is the only violation, with cargo's
    /// whole message.
    ConfigSyntax = "config-syntax" => config_syntax,
    /// `#[expect(unsafe_code, …)]` sits only inside the modules
    /// `standard.toml`'s `unsafe-modules` lists, such as `my_crate::ffi` or
    /// `build_script_build` (a target's root module is its crate's name),
    /// and every listed module holds one.
    UnsafeModules = "unsafe-modules" => unsafe_modules,
    /// Every `unsafe fn` outside generated files, private, nested, a trait's
    /// methods and those an `unsafe extern` block declares `unsafe` included,
    /// has a `Safety` heading in its docs, at any level (`# Safety`,
    /// `## Safety`) and outside code blocks, saying what a caller must
    /// uphold. A trait impl's methods take their trait's. Clippy's
    /// `missing_safety_doc` checks only public items.
    SafetySection = "safety-section" => safety_section,
    /// Each crate's `#[expect]` lints (each lint an `#[expect]` names, inner,
    /// outer, through `cfg_attr` or in a `macro_rules!` body) number exactly
    /// what `budget.toml`'s `[expect]` table gives it, its lines starting
    /// `// INVARIANT:` what `[invariant]` does, `// wall-clock:` what
    /// `[wall-clock]` does and `// EXTERNAL:` what `[external]` does, in the
    /// files its targets reach; each manifest's `allow`ed lints, but those
    /// `workspace-lints` requires, what `[allow]` gives its path. Zero for one
    /// a table doesn't list. Other workspaces' crates count too, but not a
    /// Dylint library's UI cases, nor test code's `#[expect]` of `expect_used`,
    /// `panic` and `dbg_macro`, benchmarks and integration tests included.
    Budget = "budget" => budget,
    /// Rust files `.gitattributes` marks `linguist-generated` contain no lint
    /// attribute (`allow`, `expect`, `warn`, `deny` or `forbid`, inner or
    /// outer): their exceptions sit on their `mod` declaration.
    GeneratedLints = "generated-lints" => generated_lints,
    /// Rust files that aren't generated hold only doc comments (`///`,
    /// `//!`), `// SAFETY:` comments, `// INVARIANT:` comments,
    /// `// wall-clock: <why>` comments, which say why the test below has to
    /// poll or sleep, and `// EXTERNAL:` comments, which state a fact forced
    /// on the code by a dependency, platform, vendor or protocol it can't
    /// change, with a link to the issue, RFC or vendor document that shows
    /// it. With a `book.toml`, a comment whose every line is an mdBook anchor,
    /// `// ANCHOR: <name>` or `// ANCHOR_END: <name>`, passes too. Any other
    /// `//` or `/* */` comment, or an `// EXTERNAL:` line whose part of the
    /// comment holds no link (`://`), fails.
    RustComments = "rust-comments" => rust_comments,
    /// The prose of each item's or module's docs, in a file that isn't
    /// generated, spans at most `standard.toml`'s `[comments] doc-lines`
    /// lines (10 by default). Code blocks and a crate root's `//!` docs
    /// don't count.
    DocLength = "doc-length" => doc_length,
    /// In every `Cargo.toml`, justfile (and `*.just`) and `.github` YAML file,
    /// each block of `#` comment lines spans at most `standard.toml`'s
    /// `[comments] block-lines` (6 by default), and the file holds at most
    /// `[comments] file-lines` comment lines (40 by default).
    ConfigComments = "config-comments" => config_comments,
    /// Each workspace's root manifest, as `workspace-lints` finds them, sets
    /// `resolver = "3"` in `[workspace]` and `edition = "2024"` in
    /// `[workspace.package]`, and every crate of it inherits the edition
    /// with `edition.workspace = true`.
    WorkspaceManifest = "workspace-manifest" => workspace_manifest,
    /// When the root manifest's `[workspace.package]` sets `rust-version`,
    /// every crate of the root workspace that can be published inherits it
    /// with `rust-version.workspace = true`, and `just msrv` runs `cargo
    /// xtask standard msrv`, itself or through a recipe it runs, as does a
    /// recipe a step of `.github/workflows/ci.yml` runs. The command installs that
    /// Rust, with the targets `rust-toolchain.toml` lists, fails unless
    /// `rustc` is then that Rust, and runs `cargo check --locked` with it on
    /// those crates.
    Msrv = "msrv" => msrv,
    /// Every workspace crate lives under `crates/`, `apps/` or `tools/`, the
    /// `xtask` crate in `tools/xtask`, and `.cargo/config.toml` aliases
    /// `cargo xtask` to `run --locked --package xtask --`.
    Layout = "layout" => layout,
    /// Every `cargo build`, `check`, `clippy`, `doc`, `llvm-cov`,
    /// `nextest`, `publish`, `run` and `test` run by a justfile's recipe
    /// (and a `*.just` file's), a workflow's or composite action's `run:`,
    /// or a `t3.json` command passes `--locked` (or `--frozen`). Cargo runs
    /// only as a command word, after any `NAME=value`, a keyword such as
    /// `if`, `!` or `{`, `nix develop --command`, and `env`, `exec`,
    /// `time`, `nice`, `sudo` or `timeout`, by name or path, with their
    /// options, including in a `$(…)`, backticks or a
    /// subshell; quoted text, a comment and a heredoc's body are no command,
    /// and a folded `run: >` block is one.
    CargoLocked = "cargo-locked" => cargo_locked,
    /// `AGENTS.md` sits at the root, and no `CLAUDE.md` exists. Each skill
    /// is `.agents/skills/<name>/SKILL.md`, its frontmatter's `name` is
    /// `<name>`, and `.claude/skills` is a symlink to `../.agents/skills`.
    AgentFiles = "agent-files" => agent_files,
    /// AGENTS.md names every workspace crate, by its name in backticks or
    /// its directory, and holds at most 150 lines.
    AgentsMd = "agents-md" => agents_md,
    /// `rust-toolchain.toml`, and each other workspace's own, if it has one
    /// rather than the root's, pins `channel = "stable"` and installs at
    /// least the `rustfmt` and `clippy` components. No workspace has a
    /// toolchain file under the legacy name `rust-toolchain`.
    Toolchain = "toolchain" => toolchain,
    /// `rustfmt.toml` sets `edition = "2024"`, `newline_style = "Unix"` and
    /// `use_field_init_shorthand = true`.
    RustfmtConfig = "rustfmt-config" => rustfmt_config,
    /// `clippy.toml` sets `allow-expect-in-tests`, `allow-panic-in-tests`
    /// and `allow-dbg-in-tests` to `true`, never `allow-unwrap-in-tests`,
    /// and lists `std::sync::Mutex` and `std::sync::RwLock` in
    /// `disallowed-types`, so code locks with `parking_lot`'s.
    ClippyConfig = "clippy-config" => clippy_config,
    /// `.config/nextest.toml`'s default profile sets a `slow-timeout`, every
    /// `slow-timeout` in it has a `terminate-after`, and no profile or
    /// override sets `retries`.
    NextestConfig = "nextest-config" => nextest_config,
    /// Every dependency of a crate, of every kind and target, is inherited
    /// with `workspace = true` from its workspace's
    /// `[workspace.dependencies]`, where each `path` dependency also has a
    /// `version` unless its crate sets `publish = false`. A crate's
    /// dependency on itself, as its tests take to turn on a feature, stays
    /// in its own manifest.
    WorkspaceDependencies = "workspace-dependencies" => workspace_dependencies,
    /// `deny.toml` (or the first of `.deny.toml`, `.cargo/deny.toml` and
    /// `.config/deny.toml` cargo-deny finds), and each other workspace's
    /// own, if it has one rather than the root's, sets `unknown-registry` and `unknown-git` under
    /// `[sources]`, and `wildcards` under `[bans]`, to `"deny"`, allows at
    /// least one license, and gives every ignored advisory a `reason`:
    /// `{ id = "…", reason = "…" }`.
    DenyConfig = "deny-config" => deny_config,
    /// No library depends on `anyhow` (dev-dependencies aside), unless
    /// `standard.toml`'s `anyhow-crates` lists it as a binary's edge, such
    /// as a crate holding a CLI's commands. Each listed name is a workspace
    /// crate.
    AnyhowEdges = "anyhow-edges" => anyhow_edges,
    /// No crate a `[[crate-boundaries]]` entry of `standard.toml` bounds
    /// depends on a crate its `forbidden` lists, of the workspace or not.
    /// Its normal and build dependencies count, directly or through
    /// workspace crates; its own dev-dependencies count only when the entry
    /// sets `dev-dependencies = true`. Each bounded crate is a workspace
    /// crate. The rule doesn't follow the dependencies of external
    /// crates: ban those in `deny.toml`.
    CrateBoundaries = "crate-boundaries" => crate_boundaries,
    /// The justfile has the recipes `validate`, `fmt`, `fmt-check`, `lint`,
    /// `standard`, `test`, `doc`, `doc-test`, `audit`, `unused` and
    /// `check-changed`. `just` alone runs `validate` or `check-changed`;
    /// `validate` runs `fmt` first (or `fmt-check`, so that it changes no
    /// files, but never both), then at least `lint`, `standard`, `test`,
    /// `doc`, `doc-test`, `audit` and `unused`; `test` takes `*ARGS`,
    /// defaulting to `--workspace`.
    Recipes = "recipes" => recipes,
    /// `just lint` runs `cargo xtask standard lint-crates`, itself or
    /// through a recipe it runs, as does a recipe a step of
    /// `.github/workflows/ci.yml` runs. The command runs Clippy on each
    /// crate alone, warnings denied: the workspace's run unifies the
    /// features its crates turn on, so a crate that builds only with
    /// another's passes there.
    LintCrates = "lint-crates" => lint_crates,
    /// Every script of `t3.json` runs `just` first. No line of a workflow's
    /// or composite action's `run:` runs `cargo` in any of its commands,
    /// including in a `$(…)`, backticks or a subshell, read as
    /// `cargo-locked` reads them, unless `standard.toml`'s `cargo-in-ci`
    /// lists the whole line that holds `cargo`.
    /// Each listed line is one a `run:` holds.
    RecipesOnly = "recipes-only" => recipes_only,
    /// A recipe `t3.json` runs on worktree creation that runs Cargo, itself
    /// or through the recipes it runs with `just` as a command word, read
    /// as `cargo-locked` reads them (as in `just build` or `nix develop
    /// --command just build`), sets `CARGO_BUILD_JOBS` to a
    /// default, half the cores, that a set one overrides (or exports it only
    /// when `cargo config get build.jobs` finds no setting), and runs the
    /// build with `nice -n 10`, both in its own body.
    T3Setup = "t3-setup" => t3_setup,
    /// `.github/workflows/ci.yml` runs on `merge_group`, and has a `ci` job
    /// that runs `if: always()` or `if: ${{ !cancelled() }}`, the second
    /// skipping it in a cancelled run (a skipped required check counts as
    /// passing, so cancelling a run by hand lets its pull request merge),
    /// and so only `always()` beside a job calling the standard's
    /// `fail-fast.yml`, which cancels a failed run. `ci` needs every other
    /// job but those that need it, directly or through other jobs, and so
    /// run after it, and never that call, which watches it from outside: with
    /// `standard / pr-checks`, it is one of the repository's two required
    /// checks.
    CiShape = "ci-shape" => ci_shape,
    /// Every `uses:` of a workflow or composite action naming another
    /// repository's action or workflow pins it to a 40-character commit
    /// SHA, followed by a `# v…` comment giving its version.
    ActionsPinned = "actions-pinned" => actions_pinned,
    /// Every workflow's top-level `permissions` is exactly
    /// `contents: read`, or `{}`; a job that needs more sets its own.
    WorkflowPermissions = "workflow-permissions" => workflow_permissions,
    /// Every job of a workflow sets `timeout-minutes`, except one calling a
    /// reusable workflow.
    JobTimeouts = "job-timeouts" => job_timeouts,
    /// Every `Swatinem/rust-cache` step's `save-if` is `false` or
    /// `${{ github.ref == 'refs/heads/main' }}`, and no composite action, nor workflow run by
    /// `pull_request`, `pull_request_target` or `merge_group`, uses
    /// `actions/cache`, which saves on a miss: they use
    /// `actions/cache/restore`, saving with `actions/cache/save` from `main`.
    CacheSaves = "cache-saves" => cache_saves,
    /// A workflow runs `just audit` (or `cargo deny`) on a `schedule` at
    /// least weekly: a cron whose day of the month and month are `*`.
    ScheduledAudit = "scheduled-audit" => scheduled_audit,
    /// `.github/pull_request_template.md` has the headings `## What and
    /// why` and `## Testing`.
    PrTemplate = "pr-template" => pr_template,
    /// With a `book.toml`, every Markdown page under its `src` is linked
    /// from its `SUMMARY.md`, or included in a page with `{{#include …}}`.
    DocsSummary = "docs-summary" => docs_summary,
    /// With a `book.toml`, `just docs` runs `cargo xtask standard docs`,
    /// itself or through a recipe it runs, as does a recipe a step of
    /// `.github/workflows/ci.yml` runs, and `[workspace.package]` names the
    /// repository, `repository = "https://github.com/<owner>/<name>"`. The
    /// command builds the book, failing on any mdBook warning, then checks
    /// the links of every Markdown file and of the built book offline with
    /// lychee, failing a link to the repository on GitHub that doesn't
    /// point at `main`.
    DocsCheck = "docs-check" => docs_check,
    /// Every image in a Markdown file, outside code and the skills synced
    /// from this crate, has alt text: `![what it shows](…)`, or an `<img>`
    /// with a non-empty `alt`.
    DocsImages = "docs-images" => docs_images,
    /// When `standard.toml` sets `crate-readme = true`, each library crate
    /// of the root workspace has a `README.md` beside its manifest, and its
    /// library's root includes it as the crate's docs:
    /// `#![doc = include_str!("../README.md")]`, the path relative to the
    /// root. Only that plain form counts, not one in a `cfg_attr` or built
    /// with `concat!` or `env!`.
    CrateReadme = "crate-readme" => crate_readme,
    /// No Markdown file but a synced skill's, nor `///` or `//!` comment in
    /// a Rust file that isn't generated, holds, as a word of its prose (not
    /// code, a link's destination, an HTML tag or a URL, nor part of a name
    /// such as `my_lib`, `lib.rs` or `lib@example.com`), a spelling the
    /// crate's defaults reject, such as `utilize` for `use` or `in order to`
    /// for `to`, or that `standard.toml`'s `[wording]` does, such as
    /// `"Source Origin" = "SourceOrigin"`.
    Wording = "wording" => wording,
    /// A module is `foo/mod.rs` only when its directory holds another Rust
    /// file, parsed or not; otherwise it is `foo.rs`. A `mod.rs` beside an
    /// integration test's, benchmark's or example's root, such as
    /// `tests/common/mod.rs`, passes, and so does one under `src/bin`, where
    /// binaries share modules.
    ChildlessModRs = "childless-mod-rs" => childless_mod_rs,
    /// A module with a child module outside test code is `foo/mod.rs`, not
    /// `foo.rs` beside `foo/`: a `foo.rs` whose only children are test
    /// code, as `inline-limits` defines it, such as the `foo/tests.rs` its
    /// `#[cfg(test)] mod tests;` declares, passes, and so does a target's
    /// root. A file no target reaches is no child.
    ParentModRs = "parent-mod-rs" => parent_mod_rs,
    /// An inline `#[cfg(test)] mod … { }` (or one whose `cfg` requires a
    /// feature named for tests) at the top level of a file a target reaches
    /// outside test code spans fewer than 50 lines or at most 30% of the
    /// file's; a larger one is a file of its own, `mod tests;`.
    InlineTests = "inline-tests" => inline_tests,
    /// `Duration::from_*` with a number, or arithmetic on numbers, sits only
    /// in a `const` or `static` item, a `const fn` or test code: a limit,
    /// timeout or size is a named constant. Test code is the item, a macro
    /// invocation's included, statement (a `let`, a macro, or an expression
    /// such as an `if`, a block or a call), match arm, field, variant or
    /// field value a test attribute such as `#[tokio::test]`, or a `cfg`
    /// requiring `test` or a feature named for tests (`test-util`), marks,
    /// the files such a module declares, and integration tests and
    /// benchmarks. No rule that walks a file's syntax, this one included,
    /// reads a Dylint library's UI cases, a lint's inputs.
    InlineLimits = "inline-limits" => inline_limits,
    /// Code outside tests, in the crates `standard.toml`'s `no-json-macro`
    /// lists, invokes no `json!`: it serializes structs. Each name there is
    /// a workspace crate.
    NoJsonMacro = "no-json-macro" => no_json_macro,
    /// When `standard.toml` sets `errors-module = true`, each library's
    /// `enum Error` deriving `Error`, such as `thiserror::Error`, in a
    /// module its library target reaches outside test code, is `pub` and
    /// lives in `src/errors.rs` (or `src/errors/mod.rs`), beside a generic
    /// `pub type Result` naming that `Error` (as `Error`, `self::Error` or
    /// `crate::errors::Error`), as its argument or its default:
    /// `Result<T, E = Error>` counts. A module's own error, such as
    /// `ParseVersionError`, may live in its module, and a binary's `Error`
    /// isn't checked.
    ErrorsModule = "errors-module" => errors_module,
    /// In test code, as `inline-limits` defines it, each call of a function
    /// named `sleep` or `sleep_until`, such as `std::thread::sleep` or
    /// `tokio::time::sleep`, sits in a statement directly under a
    /// `// wall-clock: <why>` comment: a test waits on the event that shows
    /// what it waits for, and says why when nothing signals it. Calls in a
    /// function whose test attribute sets `start_paused = true` pass.
    TestSleeps = "test-sleeps" => test_sleeps,
    /// When `standard.toml`'s `route-modules` lists modules, such as
    /// `my_app::routes`, code outside them, tests and examples passes no
    /// string literal starting with `/` to `Router::route`, `route_service`,
    /// `nest` or `nest_service`, or to a `Redirect` constructor: it uses the
    /// paths those modules name. Each listed module is a file of a library
    /// or binary.
    RouteLiterals = "route-literals" => route_literals,
    /// Code outside test code, as `inline-limits` defines it, generated files
    /// and each listed enum's own module (whose `as_str` or `FromStr` spells its
    /// values) writes no value of an enum `standard.toml`'s `owned-literals`
    /// lists as a string literal, or between single quotes in one: it names the
    /// variant. A value is a variant's serde `rename`, its name in a
    /// `snake_case` or `SCREAMING_SNAKE_CASE` `rename_all`, or the string after
    /// its name in an enum a macro declares (`Variant => "value"`). Only values
    /// holding a `_` count. A macro's literals count, such as `json!`'s, unless
    /// it declares an enum; attributes and doc comments don't. Each listed enum
    /// has such a value.
    OwnedLiterals = "owned-literals" => owned_literals,
    /// No function body outside test code with at least 20 tokens repeats
    /// another, token for token once its local bindings (parameters and
    /// the names its patterns bind) are renamed in the order they appear;
    /// paths, fields, methods and types stay as written.
    DuplicateItems = "duplicate-items" => duplicate_items,
    /// Outside test code, as `inline-limits` defines it, and generated
    /// files, no `Result` has
    /// `()` as its error, nor does an impl set `type Err = ()` or
    /// `type Error = ()`: an error says what failed, and an `Option` stands
    /// for an absence. Clippy's `result_unit_err` checks only public
    /// functions, not trait impls.
    UnitError = "unit-error" => unit_error,
    /// Outside tests, no `tracing` event or span macro (`info!`,
    /// `info_span!`, `event!`, …) records a field whose name, or a run of its
    /// dotted parts, `standard.toml`'s `denied-fields` lists: `query` denies
    /// `db.query.text`, `url.query` only `url.query` and `http.url.query`.
    /// Nor does an `#[instrument]` function in its `fields(…)`, and each one
    /// outside tests has `skip_all`: it records each argument it doesn't skip,
    /// which can hold a secret its name doesn't show. Any attribute named
    /// `instrument` counts, since an alias hides whose it is: another crate's
    /// needs a deviation.
    TracingFields = "tracing-fields" => tracing_fields,
    /// Each skill in `.agents/skills` that comes from sourceorigin-standard
    /// (`standard`, `cleanup`, `docs` and `review-pass`, and any other whose
    /// `SKILL.md` says it is synced) matches the crate's copy, file for file,
    /// and `.gitattributes` marks its files `linguist-generated`, so GitHub
    /// collapses them in diffs. `cargo xtask standard skills` writes them,
    /// and appends a missing `.agents/skills/<name>/** linguist-generated`
    /// line. When another `.gitattributes` unsets `linguist-generated` on a
    /// copy, it appends nothing: remove the line that unsets it.
    SkillsSynced = "skills-synced" => skills_synced,
}

/// Why the rules couldn't be checked.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// `standard.toml` couldn't be loaded.
    #[error(transparent)]
    Config(#[from] ConfigError),
    /// `cargo metadata` couldn't list the workspace's crates.
    #[error(transparent)]
    Metadata(#[from] MetadataError),
    /// A file a rule reads couldn't be read, or isn't UTF-8 text.
    #[error(transparent)]
    Read(#[from] ReadError),
    /// The Origin working copy or an ignore file could not be read.
    #[error("list Origin workspace files")]
    Walk(#[from] ignore::Error),
    /// A workspace path cannot be represented as text.
    #[error("workspace path {0:?} isn't UTF-8")]
    NonUtf8Path(PathBuf),
    /// A path supplied to [`check_with_paths`] isn't repository-relative.
    #[error("expected a repository-relative file path, got {0:?}")]
    InvalidPath(String),
    /// A file selector could not be compiled.
    #[error("compile workspace file glob")]
    Glob(#[from] globset::Error),
    /// A command failed.
    #[error(transparent)]
    Command(#[from] crate::CommandError),
    /// What `just --dump --dump-format json` printed doesn't fit what the
    /// rules read.
    #[error(transparent)]
    JustDump(#[from] crate::JustDumpError),
    /// Two fixes would change one file in ways that conflict, such as two
    /// edits of the same lines.
    #[error("`--fix` would change {} twice: {first}, and {second}", path.display())]
    Conflict {
        /// The file, from the repository's root.
        path: PathBuf,
        /// What the first fix changes.
        first: String,
        /// What the second changes.
        second: String,
    },
    /// A fix couldn't write or delete a file or directory.
    #[error("write {}", path.display())]
    Write {
        /// The file.
        path: PathBuf,
        /// Why it couldn't be written.
        #[source]
        source: std::io::Error,
    },
    /// A file `--fix` edits, or a command of [`run`] reads, isn't valid TOML.
    #[error("parse {}", path.display())]
    Toml {
        /// The file, from the repository's root.
        path: PathBuf,
        /// Where and why it doesn't parse.
        #[source]
        source: Box<toml_edit::TomlError>,
    },
}

/// A place a repository breaks a rule. It prints its location, rule and
/// fix, then the two ways to challenge the rule instead.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Violation {
    /// The rule it breaks.
    pub rule: Rule,
    /// The file, from the repository's root.
    pub path: PathBuf,
    /// The line, from 1.
    pub line: usize,
    /// What is wrong, and how to fix it.
    pub message: String,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rule = self.rule.name();
        let path = self.path.display();
        write!(
            f,
            "{path}:{}: [{rule}] {}\n  If the rule is wrong here, ask the user, then add \
             `{rule} = {{ reason = \"<why>\", paths = [\"{path}\"] }}` under `[deviations]` \
             in {} (a bare reason applies it to the whole repository), or change the rule in \
             sourceorigin-standard for all.",
            self.line,
            self.message,
            config::PATH
        )
    }
}

/// A place a rule's check finds the repository breaks it.
#[derive(Debug)]
struct Finding {
    path: PathBuf,
    line: usize,
    message: String,
}

impl Repository {
    /// Each Rust file that doesn't parse.
    fn rust_syntax(&self) -> Vec<Finding> {
        self.unparsed
            .iter()
            .map(|unparsed| Finding {
                path: unparsed.path.clone(),
                line: unparsed.line,
                message: format!(
                    "{}: fix it, or deviate by path for a fixture that mustn't parse",
                    unparsed.message
                ),
            })
            .collect()
    }
}

impl Stale {
    /// The violation of `rule` that this stale entry of its deviation,
    /// given for `reason`, is.
    fn violation(self, rule: Rule, reason: &str) -> Violation {
        let name = rule.name();
        let (line, message) = match self {
            Self::Whole(line) => (
                line,
                format!("the repository follows `{name}`: remove its deviation (\"{reason}\")"),
            ),
            Self::Path(listed) | Self::Crate(listed) => (
                listed.line,
                format!(
                    "`{}` in the deviation from `{name}` (\"{reason}\") excuses no \
                     violation: remove it",
                    listed.value
                ),
            ),
        };
        Violation {
            rule,
            path: PathBuf::from(config::PATH),
            line,
            message,
        }
    }
}

impl Finding {
    fn of(self, rule: Rule) -> Violation {
        Violation {
            rule,
            path: self.path,
            line: self.line,
            message: self.message,
        }
    }
}

/// The repository the rules check, loaded once and shared by every rule.
struct Repository {
    config: Config,
    /// The root's Cargo workspace.
    workspace: CargoWorkspace,
    /// The other Cargo workspaces the repository holds.
    other_workspaces: Vec<CargoWorkspace>,
    /// Every Rust file the standard lists that parses, by path.
    sources: Vec<Source>,
    /// Every one that doesn't.
    unparsed: Vec<Unparsed>,
    /// Every file the standard lists, from the root.
    files: BTreeSet<PathBuf>,
    /// The configuration files that don't parse.
    unreadable: Unreadable,
    /// Each crate's budget of exceptions.
    budget: Budget,
    /// Each manifest's lints set to `allow`, by its path.
    manifest_allows: BTreeMap<String, usize>,
    /// The justfiles, whose recipes the rules read.
    justfiles: Vec<TextFile>,
    /// The workflows and composite actions.
    workflows: Vec<Workflow>,
    /// `t3.json`.
    t3: Option<T3>,
    /// The manifests, justfiles and workflows, with their comments.
    commented: Vec<Commented>,
    /// `.cargo/config.toml`.
    cargo_config: Option<TomlFile<CargoConfig>>,
    /// `AGENTS.md`, any `CLAUDE.md`, and the skills.
    agent_files: AgentFiles,
    /// `rustfmt.toml`, empty when missing, and `None` when it doesn't
    /// parse.
    rustfmt: Option<TomlFile<Settings>>,
    /// `clippy.toml`, empty when missing, and `None` when it doesn't
    /// parse.
    clippy: Option<TomlFile<Settings>>,
    /// `.config/nextest.toml`, empty when missing, and `None` when it
    /// doesn't parse.
    nextest: Option<TomlFile<NextestConfig>>,
    /// The justfile, as `just` describes it.
    justfile: Option<Justfile>,
    /// The pull request template.
    pr_template: Option<TextFile>,
    /// mdBook's `book.toml`.
    book: Option<TomlFile<Book>>,
    /// Every Markdown file.
    markdown: Vec<TextFile>,
    /// The skills it holds from the crate.
    synced: Synced,
}

/// What the rules read of a repository: everything, or the file that keeps
/// `cargo metadata` from describing its workspace, such as a manifest that
/// doesn't parse, which is then the one violation.
enum Loaded {
    Repository(Box<Repository>),
    Unreadable(Unparsed),
}

impl Loaded {
    /// The violations of every rule, or the one of the file that doesn't
    /// parse.
    fn violations(&self) -> Vec<Violation> {
        match self {
            Self::Repository(repository) => repository.violations(),
            Self::Unreadable(unparsed) => vec![unparsed.finding().of(Rule::ConfigSyntax)],
        }
    }
}

impl Repository {
    /// Loads everything the rules read, so the rules themselves can't
    /// fail.
    fn load(root: &Path) -> Result<Loaded, Error> {
        Self::load_with_paths(root, None)
    }

    /// Loads the repository using the caller's file list when supplied.
    fn load_with_paths(root: &Path, paths: Option<BTreeSet<String>>) -> Result<Loaded, Error> {
        let metadata = match Metadata::load(Workspace::new(root)) {
            Ok(metadata) => metadata,
            Err(MetadataError::Command(CommandError::Failed { stderr, .. })) => {
                return Ok(Loaded::Unreadable(Unparsed::cargo(root, &stderr)?));
            }
            Err(error) => return Err(error.into()),
        };
        let workspace = Workspace::new(root);
        let files = match paths {
            Some(paths) => workspace.with_paths(paths),
            None => workspace.inventory("**")?,
        };
        let (sources, unparsed) = Source::load_all(&files)?;
        let mut unreadable = Unreadable::default();
        let budget = Budget::load(root, &mut unreadable)?;
        let other_workspaces =
            CargoWorkspace::others(&files, &metadata, &sources, &mut unreadable)?;
        let workspace = CargoWorkspace::root(root, metadata, &sources, &mut unreadable)?;
        let manifest_allows =
            budget::manifest_allows(root, &workspace, &other_workspaces, &mut unreadable)?;
        let justfiles = TextFile::load_all(&files, &cargo_locked::JUSTFILES, &mut unreadable)?;
        unreadable.check_others(&files)?;
        Ok(Loaded::Repository(Box::new(Self {
            config: Config::load(root)?,
            budget,
            workspace,
            other_workspaces,
            manifest_allows,
            cargo_config: TomlFile::load(root, layout::CARGO_CONFIG, &mut unreadable)?,
            workflows: Workflow::load_all(&files, &mut unreadable)?,
            t3: T3::load(root, &mut unreadable)?,
            agent_files: AgentFiles::load(&files, &mut unreadable)?,
            rustfmt: TomlFile::load_or_empty(root, rustfmt_config::PATH, &mut unreadable)?,
            clippy: TomlFile::load_or_empty(root, clippy_config::PATH, &mut unreadable)?,
            nextest: TomlFile::load_or_empty(root, nextest_config::PATH, &mut unreadable)?,
            justfile: Justfile::load(root)?,
            pr_template: TextFile::load_all(&files, &[pr_template::PATH], &mut unreadable)?.pop(),
            book: TomlFile::load(root, docs_summary::BOOK, &mut unreadable)?,
            markdown: TextFile::load_all(&files, &["**/*.md"], &mut unreadable)?,
            commented: Commented::load_all(&files, &mut unreadable)?,
            justfiles,
            synced: Synced::load(&files)?,
            files: files.paths.into_iter().map(PathBuf::from).collect(),
            sources,
            unparsed,
            unreadable,
        })))
    }

    /// The violations of every rule, by file and line. A rule
    /// `standard.toml` deviates from yields none, unless the repository
    /// follows it anyway: then the deviation is stale, and that is the
    /// violation.
    fn violations(&self) -> Vec<Violation> {
        let mut violations = Vec::new();
        for &rule in Rule::ALL {
            let (kept, stale) = self.deviate(rule, rule.check(self).findings);
            violations.extend(kept.into_iter().map(|finding| finding.of(rule)));
            if let Some(deviation) = self.config.deviation(rule) {
                violations.extend(
                    stale
                        .into_iter()
                        .map(|stale| stale.violation(rule, &deviation.reason)),
                );
            }
        }
        violations.sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
        violations
    }

    /// The fixes of every rule, as [`Repository::fixes_of`] gives each.
    fn fixes(&self) -> Vec<Fix> {
        Rule::ALL
            .iter()
            .flat_map(|&rule| self.fixes_of(rule))
            .collect()
    }

    /// The fixes of `rule`, except those resolving a file or crate its
    /// deviation excuses, and the removal of each entry of the deviation,
    /// or the whole of it, that excuses nothing.
    fn fixes_of(&self, rule: Rule) -> Vec<Fix> {
        let checked = rule.check(self);
        let Some(deviation) = self.config.deviation(rule) else {
            return checked.fixes;
        };
        let mut fixes: Vec<Fix> = checked
            .fixes
            .into_iter()
            .filter(|fix| !deviation.excuses(&fix.resolves, self.crate_of(&fix.resolves)))
            .collect();
        let (_, stale) = self.deviate(rule, checked.findings);
        if !stale.is_empty() {
            fixes.push(Fix::stale(rule, deviation, &stale));
        }
        fixes
    }

    /// The findings of `rule` its deviation doesn't excuse, and the entries
    /// of the deviation that excuse none of them: none while a file that
    /// doesn't parse is unexcused, as a rule leaves it to `config-syntax`
    /// and may withhold findings it can't make, and the run fails on it
    /// anyway. One that `config-syntax`'s deviation excuses, such as a
    /// fixture, counts for nothing.
    fn deviate(&self, rule: Rule, findings: Vec<Finding>) -> (Vec<Finding>, Vec<Stale>) {
        let Some(deviation) = self.config.deviation(rule) else {
            return (findings, Vec::new());
        };
        let (excused, kept): (Vec<Finding>, Vec<Finding>) = findings
            .into_iter()
            .partition(|finding| deviation.excuses(&finding.path, self.crate_of_finding(finding)));
        let excused: Vec<(&Path, Option<&str>)> = excused
            .iter()
            .map(|finding| (finding.path.as_path(), self.crate_of_finding(finding)))
            .collect();
        if self.unreadable_unexcused().next().is_some() {
            return (kept, Vec::new());
        }
        (kept, deviation.stale(&excused))
    }

    /// Each file that doesn't parse and that `config-syntax`'s deviation
    /// doesn't excuse, from the repository's root.
    fn unreadable_unexcused(&self) -> impl Iterator<Item = &Path> {
        let deviation = self.config.deviation(Rule::ConfigSyntax);
        self.unreadable.paths().filter(move |path| {
            deviation.is_none_or(|deviation| !deviation.excuses(path, self.crate_of(path)))
        })
    }

    /// The crate `finding` is about: the one owning its file, or for one
    /// in `budget.toml`, the crate its line budgets.
    fn crate_of_finding(&self, finding: &Finding) -> Option<&str> {
        self.crate_of(&finding.path).or_else(|| {
            (finding.path == Path::new(budget::PATH))
                .then(|| self.budget.key_at(finding.line))
                .flatten()
        })
    }

    /// Every Rust file, from the repository's root, whether it parses or
    /// not.
    fn rust_files(&self) -> impl Iterator<Item = &Path> {
        self.sources
            .iter()
            .map(|source| source.path.as_path())
            .chain(self.unparsed.iter().map(|unparsed| unparsed.path.as_path()))
    }

    /// The name of the crate owning `path`, from the repository's root.
    fn crate_of(&self, path: &Path) -> Option<&str> {
        self.workspace
            .metadata
            .package_of(&path.to_string_lossy())
            .map(|package| package.name.as_str())
    }
}

/// Checks the repository at `root` against every rule, except those its
/// `standard.toml` deviates from, and returns the violations by file and
/// line. A repository's `cargo xtask standard` calls it, and fails when it
/// returns any.
///
/// # Errors
///
/// When `standard.toml` or a file a rule reads can't be loaded.
pub fn check(root: &Path) -> Result<Vec<Violation>, Error> {
    Ok(Repository::load(root)?.violations())
}

/// Checks the same rules as [`check`] and reads file contents from disk.
/// Pass every tracked file still present, even if ignored, and all
/// non-ignored new files. Paths must be relative to `root` with `/`
/// separators and no empty, `.` or `..` components.
///
/// # Errors
///
/// As for [`check`], or if a supplied path isn't repository-relative.
pub fn check_with_paths(root: &Path, paths: BTreeSet<String>) -> Result<Vec<Violation>, Error> {
    if let Some(path) = paths.iter().find(|path| {
        path.split('/').any(|part| matches!(part, "" | "." | "..")) || Path::new(path).has_root()
    }) {
        return Err(Error::InvalidPath(path.clone()));
    }
    Ok(Repository::load_with_paths(root, Some(paths))?.violations())
}

/// Makes every mechanical fix the rules know in the repository at `root`,
/// such as adding `[lints] workspace = true` or lowering a budget of
/// `budget.toml` to what the crate holds, and returns them. Each is an edit
/// to a TOML document, which keeps the file's layout and comments, or to a
/// line of another file, such as a justfile. What needs judgement stays a
/// violation for [`check`] to report.
///
/// # Errors
///
/// When a file a rule reads can't be loaded, or a fixed file written or
/// deleted.
pub fn fix(root: &Path) -> Result<Vec<Fix>, Error> {
    let Loaded::Repository(repository) = Repository::load(root)? else {
        return Ok(Vec::new());
    };
    let mut fixes = repository.fixes();
    Fix::apply_all(root, &mut fixes)?;
    Ok(fixes)
}

/// The report of the repository at `root`: each rule's violations and
/// deviation, the `#[expect]`s and marked comments the `budget` rule counts,
/// and the lints `[workspace.lints]` allows. `cargo xtask standard report`
/// prints it as JSON.
///
/// # Errors
///
/// When `standard.toml` or a file a rule reads can't be loaded.
pub fn report(root: &Path) -> Result<Report, Error> {
    Ok(match Repository::load(root)? {
        Loaded::Repository(repository) => repository.report(),
        Loaded::Unreadable(unparsed) => {
            Report::unreadable(unparsed.finding().of(Rule::ConfigSyntax))
        }
    })
}

/// Writes the crate's skills (`standard`, `cleanup`, `docs` and
/// `review-pass`) into `.agents/skills` of the repository at `root`, appends
/// to `.gitattributes` a `linguist-generated` line for each skill it doesn't
/// mark yet, and returns what it changed. It removes obsolete files only
/// when the workspace can confirm a tracked copy.
/// `cargo xtask standard skills` calls it; [`fix`] does it too.
///
/// # Errors
///
/// When workspace files can't be listed, read, written or removed.
pub fn sync_skills(root: &Path) -> Result<Vec<Fix>, Error> {
    let inventory = Workspace::new(root).inventory(&format!("{}/**", skills::DIR))?;
    let mut fixes = Synced::load(&inventory)?.checked().fixes;
    Fix::apply_all(root, &mut fixes)?;
    Ok(fixes)
}

/// Every rule with its doc, as a Markdown list: what
/// `cargo xtask standard rules` prints.
#[must_use]
pub fn describe() -> String {
    Rule::ALL
        .iter()
        .map(|rule| {
            let doc: Vec<&str> = rule.doc().lines().map(str::trim).collect();
            format!("- `{}`: {}\n", rule.name(), doc.join(" "))
        })
        .collect::<Vec<_>>()
        .concat()
}
