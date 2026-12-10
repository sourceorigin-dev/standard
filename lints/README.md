# The standard's Dylint lints

The rules that need types or name resolution, which Clippy's settings and the
crate's syntax checks can't express, as one [Dylint](https://github.com/trailofbits/dylint)
library, `standard_lints`. Each lint's message says what to write instead,
and how to challenge the lint when it is wrong.

| Lint | Flags |
| --- | --- |
| [`wildcard_enum_local`](src/wildcard_enum_local.rs) | a `_` arm, or a catch-all binding arm that doesn't forward its binding, in a `match` on an enum `dylint.toml` lists, outside tests; an entry that names no enum is flagged at the root of the crate it names |
| [`error_source_not_marked`](src/error_source_not_marked.rs) | an error field (`Option`-wrapped included) of a `thiserror` struct or variant that has no source and isn't `#[error(transparent)]` |
| [`error_logged_with_debug`](src/error_logged_with_debug.rs) | an error a `tracing` event formats through `Debug` (`?error`, `{error:?}`), or, when `dylint.toml` sets `chain_helper`, through a bare `Display` (`%error`, `{error}`) that isn't wrapped in it; an event an attribute macro writes, such as `#[instrument(err)]`'s, passes |
| [`free_fn_with_owner`](src/free_fn_with_owner.rs) | a free function whose first parameter is a type of the crate defined in the function's own module, which should be its method |
| [`boxed_dyn_error_in_api`](src/boxed_dyn_error_in_api.rs) | an owned `dyn Error` (`Box<dyn Error>`, `Arc<dyn Error>`) in a library's public API |
| [`map_err_ignore`](src/map_err_ignore.rs) | a `map_err(\|_\| …)` on a `Result` whose error carries something, outside tests; an error whose type is zero-sized, such as tokio's `Elapsed`, passes; it replaces Clippy's lint of that name |
| [`runtime_checked_constant`](src/runtime_checked_constant.rs) | an `.expect()` or `.unwrap()` on a constructor (`new`, `try_new`, `try_from`, `from_str`, `parse…`), `.parse()` or `.try_into()` whose receiver and arguments are all literals or `const`s, when the constructor is a stable `const fn` or code inside the workspace's root, outside tests, benchmarks and `const` contexts; report-only (`Allow`) for one release |

## In a repository

The workspace's `Cargo.toml` loads the library at a commit, so a new lint or
a changed one reaches a repository only through a pull request there that
moves `rev`. It also declares the `dylint_lib` cfg its exceptions use:

```toml
[workspace.metadata.dylint]
libraries = [{ git = "https://github.com/sourceorigin-dev/standard", rev = "<commit>", pattern = "lints" }]

[workspace.lints.rust]
unexpected_cfgs = { level = "warn", check-cfg = ["cfg(dylint_lib, values(any()))"] }
```

A repository's `just lint` runs them with warnings denied, as `cargo dylint`
only warns and exits 0 otherwise, and passes `--locked` to the `cargo check`
it runs; it needs `cargo install cargo-dylint dylint-link`:

```sh
DYLINT_RUSTFLAGS='-D warnings' cargo dylint --all -- --locked --all-targets
```

When cargo can't fetch the library's git repository but the `git` command
can, prefix the command with `CARGO_NET_GIT_FETCH_WITH_CLI=true`, so cargo
fetches with `git`.

A CI job runs that recipe, with `cargo-dylint` and `dylint-link` installed at
the version this crate's `Cargo.toml` pins `dylint_linting` to. The
standard's `dylint-lints` rule fails a repository that doesn't load the
library at a commit or tag, declare the cfg, run `cargo dylint` in a recipe,
or install `cargo-dylint` in `.github/workflows/ci.yml`.

An exception names the lint and says why it is wrong there, and compiles
without Dylint too:

```rust
#[cfg_attr(dylint_lib = "standard_lints", expect(wildcard_enum_local, reason = "..."))]
```

A lint that is wrong more than once is changed here instead.

To move a repository to a new commit of the lints:

1. Set `rev` to the commit.
2. Delete `target/dylint`. Dylint keeps the library it built there, and can
   go on running the old lints.
3. Remove every exception that names a lint the new commit removes, in
   `#[expect(...)]` and in `#[cfg_attr(dylint_lib = "standard_lints",
   expect(...))]`. rustc warns about an unknown lint, and `just lint`'s
   `-D warnings` fails on it. For example, `string_literal_logic`, removed
   in [#151](https://github.com/sourceorigin-dev/standard/pull/151), fails
   every file that still expects it. Then lower `budget.toml` with
   `cargo xtask standard --fix`.

A lint that replaces Clippy's (`map_err_ignore`) does so
because Clippy's can't be configured to spare what it spares, such as an
error that carries nothing. The
workspace sets Clippy's to `allow` in `[workspace.lints.clippy]`, as the
crate's `workspace-lints` rule requires of a workspace with
`[workspace.metadata.dylint]`, and an exception names the Dylint lint:
`#[expect(clippy::map_err_ignore)]` becomes the `cfg_attr` form above.
`map_err_ignore` now holds in every repository that loads the library,
where it was a Clippy restriction lint each repository could turn on.

`dylint.toml`, beside the workspace's `Cargo.toml`, configures the lints:

```toml
[error_logged_with_debug]
# The type that displays an error with its source chain. The help names it,
# and setting it also flags an error logged through a bare `Display`.
chain_helper = "ErrorChain"

[wildcard_enum_local]
# The enums whose matches name every variant, by the path of their definition
# or a re-export in the crate that defines them; with none, the lint flags
# nothing.
enums = ["my_crate::events::Event"]
```

List an enum when a new variant must force a decision wherever code
matches on it, such as a state machine's states or a protocol's messages.
An entry that names no enum fails the crate its first segment names, so
renaming the enum or its module can't leave it stale; one whose first
segment names no crate of the workspace, such as `my-crate` for
`my_crate`, is never checked. A package's library and binary share a crate
name, so an enum of a `main.rs` beside a `lib.rs` fails the library: move it
into the library to list it. A binary that never names its library doesn't
load it, so the library's entries fail the binary: name the library there,
as `use my_crate as _;` does.

## Developing

`lints/` is a crate of its own, on the nightly `rust-toolchain.toml` pins
with `rustc-dev`: Dylint, `clippy_utils` and that nightly move together.
Each lint is a module of `src/`, registered in `src/lib.rs`; `report`,
`error` and `code` hold what several lints share. A lint's doc says what it
flags and what to write instead, and `Report` adds how to challenge it.

A pull request that loosens or removes a lint names what each repository
can undo, as the `standard` skill's "Loosen or remove a rule or lint" says.

`just lints`, from the repository's root, checks formatting, runs Clippy,
the UI tests and the audit, then runs the lints on this repository with
warnings denied. It runs in CI only, as it needs the pinned nightly and
`cargo-dylint` and `dylint-link` at the version `Cargo.toml` pins.

Each lint's UI cases are an example, `ui/<lint>.rs`, with flagged and
allowed cases, and `ui/<lint>.stderr` the diagnostics they produce with the
library's other lints allowed and the `dylint.toml` the lint needs;
`tests/ui.rs` runs one test per lint. A case that needs other flags or
another `dylint.toml` has its own example and test, `ui/<lint>_<case>.rs`.
When a test fails, compiletest saves the actual output, and its path is in
the failure.

### A new lint, or a stricter one

A new lint ships report-only for one release, so it runs on the
repositories' code before anyone has to satisfy it. Its `declare_lint!`
level is `Allow`, and its UI example turns it on with `#![warn(<lint>)]`.
When a repository moves to that release, it runs the lint without
enforcing it:

```sh
DYLINT_RUSTFLAGS='-W <lint>' cargo dylint --all -- --locked --all-targets
```

The repository passes its other lints, so every warning is the new lint's.
Its pull request reports them, a count and a sample, without fixing them,
and what the lint gets wrong is fixed here. The next release declares the
lint `Warn`, and only then do the repositories fix what it flags.

A change that makes a lint flag code it didn't before lists, in its pull
request, the new findings in each repository, so the owner sees the sweep
before merging: run the changed library on a local checkout of each,
without changing the checkout:

```sh
CARGO_TARGET_DIR=<a directory of its own> cargo dylint --path <this repository>/lints -- --locked --all-targets
```
