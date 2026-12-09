use super::{Fixture, INHERITS};
use crate::rules::Rule;

/// A justfile with locked, unlocked and other Cargo commands, and Cargo
/// commands that are text.
const JUSTFILE: &str = "\
build:
    @cargo build --workspace && cargo test
# cargo test in a comment
test *ARGS:
    cargo nextest run --locked \"$@\"
    cargo fmt --all && cargo +nightly doc --no-deps
lint:
    cargo clippy \\
        --locked -- -D warnings
    cargo xtask standard; cargo nextest run --workspace
    echo \"cargo build failed\"
";

/// A workflow whose step and job names say `cargo test`.
const WORKFLOW: &str = "\
jobs:
  rust:
    name: cargo test
    steps:
      - name: cargo build
        run: |
          cargo test --frozen
          cargo run --package tool
          echo 'cargo build done'
";

/// A `t3.json` with one unlocked command.
const T3: &str = "{\n  \"scripts\": [\n    { \"name\": \"cargo check\", \"command\": \"cargo check \
                  --workspace\" }\n  ]\n}\n";

/// The CI workflow, from the fixture's root.
const CI: &str = ".github/workflows/ci.yml";

/// A fixture holding [`JUSTFILE`], [`WORKFLOW`] as CI and [`T3`].
fn commands() -> Fixture {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write("justfile", JUSTFILE)
        .write(CI, WORKFLOW)
        .write("t3.json", T3);
    fixture
}

/// A fixture whose CI workflow is `workflow`.
fn ci(workflow: &str) -> Fixture {
    let fixture = Fixture::new();
    fixture.add_crate("core", INHERITS).write(CI, workflow);
    fixture
}

/// The violation of `cargo {subcommand}` at `line` of `path`.
fn unlocked(path: &str, line: usize, subcommand: &str) -> String {
    format!(
        "{path}:{line}: `cargo {subcommand}` without `--locked`: add it, so the command never \
         updates Cargo.lock (cargo-locked)"
    )
}

#[test]
fn cargo_commands_that_resolve_dependencies_pass_locked() {
    let fixture = commands();
    fixture.write("scripts/build.sh", "cargo build\n");
    assert_eq!(
        fixture.violations(Rule::CargoLocked),
        [
            unlocked(CI, 8, "run"),
            unlocked("justfile", 2, "build"),
            unlocked("justfile", 2, "test"),
            unlocked("justfile", 6, "doc"),
            unlocked("justfile", 10, "nextest"),
            unlocked("t3.json", 3, "check"),
        ]
    );
}

#[test]
fn fix_adds_locked_after_the_subcommand_and_nowhere_else() {
    let fixture = commands();
    fixture.fix_rule(Rule::CargoLocked);
    assert_eq!(
        fixture.read("justfile").lines().collect::<Vec<_>>(),
        [
            "build:",
            "    @cargo build --locked --workspace && cargo test --locked",
            "# cargo test in a comment",
            "test *ARGS:",
            "    cargo nextest run --locked \"$@\"",
            "    cargo fmt --all && cargo +nightly doc --locked --no-deps",
            "lint:",
            "    cargo clippy \\",
            "        --locked -- -D warnings",
            "    cargo xtask standard; cargo nextest run --locked --workspace",
            "    echo \"cargo build failed\"",
        ]
    );
    assert_eq!(
        fixture.read(CI),
        WORKFLOW.replace("cargo run --package", "cargo run --locked --package")
    );
    assert_eq!(
        fixture.read("t3.json"),
        T3.replace("check --workspace", "check --locked --workspace")
    );
    assert_eq!(fixture.violations(Rule::CargoLocked), Vec::<String>::new());
}

/// A workflow whose Cargo commands sit behind prefixes, in a folded block,
/// in a heredoc, in a quoted scalar, or only as text.
const SHAPES: &str = "\
jobs:
  rust:
    steps:
      - run: echo building with cargo build
      - run: >
          cargo build
          --locked
      - run: |
          cat <<'EOF'
          cargo test
          EOF
          cargo doc
      - run: \"cargo clippy --workspace\"
      - run: FOO=1 nice -n 10 cargo check
";

#[test]
fn only_a_command_word_is_cargo_and_folded_blocks_are_one_command() {
    let fixture = ci(SHAPES);
    assert_eq!(
        fixture.violations(Rule::CargoLocked),
        [
            unlocked(CI, 12, "doc"),
            unlocked(CI, 13, "clippy"),
            unlocked(CI, 14, "check")
        ]
    );
    fixture.fix_rule(Rule::CargoLocked);
    assert_eq!(
        fixture.read(CI),
        SHAPES
            .replace("cargo doc", "cargo doc --locked")
            .replace("clippy --workspace", "clippy --locked --workspace")
            .replace("cargo check", "cargo check --locked")
    );
}

#[test]
fn a_command_after_a_shell_keyword_or_a_wrapper_is_one() {
    let fixture = ci(
        "jobs:\n  rust:\n    steps:\n      - run: |\n          if cargo build; then\n            \
         echo built\n          fi\n          for x in 1; do cargo test; done\n          ! cargo check\n          \
         env -C \"$DIR\" timeout --signal KILL 10m cargo doc\n          cargo clippy \\  # note\n          \
         --locked\n          sudo -Eu ci \"RUSTFLAGS=-D warnings\" cargo test\n          \
         /usr/bin/time -o log cargo build\n          env -iC \"$DIR\" -- \"A=1\" cargo check\n          \
         \"$CARGO_HOME\"/bin/cargo doc\n          sudo -T 10 cargo run\n          echo \\\\\n          \
         cargo check\n",
    );
    assert_eq!(
        fixture.violations(Rule::CargoLocked),
        [
            unlocked(CI, 5, "build"),
            unlocked(CI, 8, "test"),
            unlocked(CI, 9, "check"),
            unlocked(CI, 10, "doc"),
            unlocked(CI, 11, "clippy"),
            unlocked(CI, 13, "test"),
            unlocked(CI, 14, "build"),
            unlocked(CI, 15, "check"),
            unlocked(CI, 16, "doc"),
            unlocked(CI, 17, "run"),
            unlocked(CI, 19, "check")
        ]
    );
}

#[test]
fn a_substitution_holds_commands_of_its_own() {
    let fixture = ci(
        "jobs:\n  rust:\n    steps:\n      - run: |\n          cargo build --jobs $(nproc) \
         --locked\n          cargo test --target `rustc -vV` --locked\n          \
         echo $(cargo doc) `cargo check` --locked\n          (cd x && cargo run) --locked\n",
    );
    assert_eq!(
        fixture.violations(Rule::CargoLocked),
        [
            unlocked(CI, 7, "doc"),
            unlocked(CI, 7, "check"),
            unlocked(CI, 8, "run")
        ]
    );
}

#[test]
fn a_redirect_ends_no_command_and_a_quoted_heredoc_opens_none() {
    let fixture = ci(
        "jobs:\n  rust:\n    steps:\n      - run: |\n          cargo build 2>&1 --locked\n          \
         cargo test &>/dev/null --locked\n          echo \"a <<EOF\"\n          cargo check\n          \
         echo \"$(date) <<EOF\"\n          cargo check\n          x=\"$(echo \"a <<EOF\")\"\n          \
         cargo check\n          x=\"$(echo 'a <<EOF')\"\n          cargo check\n",
    );
    assert_eq!(
        fixture.violations(Rule::CargoLocked),
        [
            unlocked(CI, 8, "check"),
            unlocked(CI, 10, "check"),
            unlocked(CI, 12, "check"),
            unlocked(CI, 14, "check")
        ]
    );
}

#[test]
fn a_heredoc_in_a_quoted_substitution_opens() {
    let fixture = ci(
        "jobs:\n  rust:\n    steps:\n      - run: |\n          x=\"$(cat <<EOF\n          cargo build\n          \
         EOF\n          )\"\n          x=\"$(jq -r \".foo\" <<EOF\n          cargo build\n          EOF\n          \
         )\"\n",
    );
    assert_eq!(fixture.violations(Rule::CargoLocked), Vec::<String>::new());
}

#[test]
fn a_shift_opens_no_heredoc() {
    let fixture = ci(
        "jobs:\n  rust:\n    steps:\n      - run: |\n          echo $((1 << 2))\n          cargo run\n          \
         x=$((1 << n))\n          cargo test\n",
    );
    assert_eq!(
        fixture.violations(Rule::CargoLocked),
        [unlocked(CI, 6, "run"), unlocked(CI, 8, "test")]
    );
}

#[test]
fn a_folded_block_ends_its_command_at_its_last_line() {
    let fixture = ci(
        "jobs:\n  rust:\n    steps:\n      - run: >\n          cargo build\n          --locked\n      \
         - run: cargo check\n",
    );
    assert_eq!(
        fixture.violations(Rule::CargoLocked),
        [unlocked(CI, 7, "check")]
    );
}

#[test]
fn a_blank_line_ends_a_folded_blocks_command() {
    let fixture = ci(
        "jobs:\n  rust:\n    steps:\n      - run: >\n          cargo test\n\n          \
         cargo doc --locked\n",
    );
    assert_eq!(
        fixture.violations(Rule::CargoLocked),
        [unlocked(CI, 5, "test")]
    );
}
