# The standard's Dylint lints

The rules that need types or name resolution, which Clippy's settings and the
crate's syntax checks can't express, as one [Dylint](https://github.com/trailofbits/dylint)
library, `standard_lints`. Each lint's message says what to write instead,
and how to challenge the lint when it is wrong.

| Lint | Flags |
| --- | --- |
| [`wildcard_enum_local`](src/wildcard_enum_local.rs) | a `_` arm, or a catch-all binding arm that doesn't forward its binding, in a `match` on an enum of the workspace, outside tests, unless its value is a constant (`false`, `None`, `Columns::NONE`) other than `()` |
| [`string_literal_logic`](src/string_literal_logic.rs) | comparing or matching a value against a string literal or constant, or an item of an array of them (`["a", "b"].iter().any(…)`), outside parsing, validating, display, tests and test support, unless the value comes from outside the crate: a URL, an HTTP header, the environment, command output or a dependency's struct; parsing into an enum that names one string is flagged too |
| [`error_source_not_marked`](src/error_source_not_marked.rs) | an error field of a `thiserror` type that isn't `#[source]` or `#[from]` |
| [`error_logged_with_debug`](src/error_logged_with_debug.rs) | an error a `tracing` event formats through `Debug` (`?error`, `{error:?}`) |
| [`free_fn_with_owner`](src/free_fn_with_owner.rs) | a free function whose first parameter is a type of the crate defined in the function's own module, which should be its method |
| [`boxed_dyn_error_in_api`](src/boxed_dyn_error_in_api.rs) | an owned `dyn Error` (`Box<dyn Error>`) in a library's public API |
| [`too_many_lines`](src/too_many_lines.rs) | a function whose body holds more than 100 lines of code, outside tests, unless the body is only a `match`; it replaces Clippy's lint of that name |
| [`map_err_ignore`](src/map_err_ignore.rs) | a `map_err(\|_\| …)` on a `Result` whose error carries something, outside tests; an error whose type is zero-sized, such as tokio's `Elapsed`, passes; it replaces Clippy's lint of that name |

## Fixing `string_literal_logic`

Values from outside the crate aren't flagged, since it doesn't choose their
text: URLs and HTTP headers, the environment (`std::env::var`, `vars`,
`args`), command output (`std::process::Output`'s `stdout` and `stderr`),
what a function of the crate returns when it reads either, and the fields
of a dependency's structs, such as a Docker client's models. Nor is test-support
code, which a `#[cfg]` compiles in only with `test` or a feature named for
tests (`fake`, `mock`, `test-support`; not `latest-api`).

Take the first that applies, at each place it flags:

1. **A type already exists** for the value, such as `http::Method`, a
   `mime` type, `url::Url`, a dependency's enum or `std::io::ErrorKind`:
   convert to it where the value enters and compare typed values.
2. **The domain has a closed set**, such as a webhook's events or git's
   object kinds: model all of it as an enum, parsed where the value enters
   in `FromStr`, `TryFrom<&str>`, serde or a function named `parse_*`, which
   the lint doesn't flag; the same `match` in an ordinary helper, such as a
   handler or a `classify_mode` function, is flagged again.
   A catch-all variant is only for values the outside world sends that the
   code doesn't know, and it holds the raw value if anything reads it.
3. **The text is free text**, not a domain value, such as a word in a log
   line or an argument passed through: the comparison is the honest code.
   Keep it, with an exception on the smallest item whose reason says why it
   is free text. It raises the crate's `[expect]` count in `budget.toml`,
   and the pull request needs the owner's `approved-exception` label, as
   every exception does:

   ```rust
   #[cfg_attr(dylint_lib = "standard_lints", expect(string_literal_logic, reason = "..."))]
   ```

An enum of one name and a catch-all (`Get | Other`) is not a fix: it moves
the comparison and adds code. The lint flags it in its `From<&str>`,
`FromStr` or other parsing code, which names one string.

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

`just lint` runs them with warnings denied, as `cargo dylint` only warns and
exits 0 otherwise; it needs `cargo install cargo-dylint dylint-link`:

```sh
DYLINT_RUSTFLAGS='-D warnings' cargo dylint --all -- --all-targets
```

An exception names the lint and says why it is wrong there (or, for
`string_literal_logic`, why the value is free text), and compiles without
Dylint too:

```rust
#[cfg_attr(dylint_lib = "standard_lints", expect(wildcard_enum_local, reason = "..."))]
```

A lint that is wrong more than once is changed here instead.

A lint that replaces Clippy's (`too_many_lines`, `map_err_ignore`) does so
because Clippy's can't be configured to spare what it spares, such as test
code or an error that carries nothing. The
workspace sets Clippy's to `allow` in `[workspace.lints.clippy]`, as the
crate's `workspace-lints` rule requires of a workspace with
`[workspace.metadata.dylint]`, and an exception names the Dylint lint:
`#[expect(clippy::too_many_lines)]` becomes the `cfg_attr` form above.
`map_err_ignore` now holds in every repository that loads the library,
where it was a Clippy restriction lint each repository could turn on.

`dylint.toml`, beside the workspace's `Cargo.toml`, configures the lints:

```toml
[error_logged_with_debug]
# The type that displays an error with its source chain, which the help names.
chain_helper = "ErrorChain"
```

## Developing

`lints/` is a crate of its own, on the nightly `rust-toolchain.toml` pins
with `rustc-dev`: Dylint, `clippy_utils` and that nightly move together.
Each lint is a module of `src/`, registered in `src/lib.rs`; `report`,
`error` and `code` hold what several lints share. A lint's doc says what it
flags and what to write instead, and `Report` adds how to challenge it.

`just lints`, from the repository's root, checks formatting, runs Clippy,
the UI tests and the audit, then runs the lints on this repository with
warnings denied. It runs in CI only, as it needs the pinned nightly and
`cargo-dylint` and `dylint-link` at the version `Cargo.toml` pins.

Each lint's UI cases are an example, `ui/<lint>.rs`, with flagged and
allowed cases, and `ui/<lint>.stderr` the diagnostics they produce with the
library's other lints allowed; `tests/ui.rs` runs one test per lint. A case
that needs other flags or a `dylint.toml` has its own example and test,
`ui/<lint>_<case>.rs`. When a test fails, compiletest saves the actual
output, and its path is in the failure.
