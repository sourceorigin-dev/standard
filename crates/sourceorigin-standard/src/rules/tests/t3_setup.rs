use super::{Fixture, INHERITS};
use crate::rules::Rule;

/// A `t3.json` running `command` when a worktree is created.
fn t3(command: &str) -> String {
    format!(
        "{{\n  \"scripts\": [\n    {{\n      \"name\": \"Setup\",\n      \"command\": \
         \"{command}\",\n      \"runOnWorktreeCreate\": true\n    }}\n  ]\n}}\n"
    )
}

/// A justfile whose `setup` builds through `nix develop --command just build`, `limited` and
/// `configured` at low priority on half the cores, the latter unless Cargo's
/// `build.jobs` is set, `unhalved` on every core unless it is set, `unniced`
/// at full priority, and `install`, `commented` and `echoed` don't build.
const JUSTFILE: &str = "\
setup:
    nix develop --command just build

limited:
    #!/usr/bin/env bash
    export CARGO_BUILD_JOBS=\"${CARGO_BUILD_JOBS:-$(( ($(nproc) + 1) / 2 ))}\"
    exec nice -n 10 just build

configured:
    #!/usr/bin/env bash
    if ! RUSTC_BOOTSTRAP=1 cargo -Zunstable-options config get build.jobs >/dev/null 2>&1; then
        export CARGO_BUILD_JOBS=\"$(( ($(nproc 2>/dev/null || echo 1) + 1) / 2 ))\"
    fi
    nice -n 10 just build

unhalved:
    #!/usr/bin/env bash
    if ! RUSTC_BOOTSTRAP=1 cargo -Zunstable-options config get build.jobs >/dev/null 2>&1; then
        export CARGO_BUILD_JOBS=\"$(nproc)\"
    fi
    nice -n 10 just build

unniced:
    CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-$(nproc)} cargo build --locked

install:
    pnpm install

commented:
    # cargo build --locked

echoed:
    echo Run just build

build: generate
    cargo build --locked

generate:
";

#[test]
fn a_worktree_build_runs_at_low_priority_on_half_the_cores() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write("justfile", JUSTFILE);
    let unlimited = |recipe: &str| {
        vec![format!(
            "t3.json:5: `just {recipe}` builds on every core at full priority when a worktree is \
             created: in its body, `export CARGO_BUILD_JOBS=\"${{CARGO_BUILD_JOBS:-$(( ($(nproc) \
             + 1) / 2 ))}}\"`, or export it only when `cargo config get build.jobs` finds \
             nothing, and run the build with `nice -n 10` (t3-setup)"
        )]
    };
    for (command, violations) in [
        ("just setup", unlimited("setup")),
        ("FOO=1 just setup", unlimited("setup")),
        ("nice -n 10 just setup", unlimited("setup")),
        ("just unhalved", unlimited("unhalved")),
        ("just unniced", unlimited("unniced")),
        ("just limited", vec![]),
        ("just configured", vec![]),
        ("just install", vec![]),
        ("just commented", vec![]),
        ("just echoed", vec![]),
    ] {
        fixture.write("t3.json", &t3(command));
        assert_eq!(fixture.violations(Rule::T3Setup), violations, "{command}");
    }
}
