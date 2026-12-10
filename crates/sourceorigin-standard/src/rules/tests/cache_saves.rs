use super::{Fixture, INHERITS};
use crate::rules::Rule;

/// Steps saving caches from `main` only, and steps saving them anywhere.
const STEPS: &str = "\
jobs:
  rust:
    steps:
      - uses: Swatinem/rust-cache@6323deb102c322ba6fcbdcafc7e3dddab59af2b6 # v2
        with:
          save-if: ${{ github.ref == 'refs/heads/main' }}
      - uses: Swatinem/rust-cache@6323deb102c322ba6fcbdcafc7e3dddab59af2b6 # v2
      - uses: Swatinem/rust-cache@6323deb102c322ba6fcbdcafc7e3dddab59af2b6 # v2
        with:
          save-if: false
      - uses: Swatinem/rust-cache@6323deb102c322ba6fcbdcafc7e3dddab59af2b6 # v2
        with:
          save-if: ${{ github.ref != 'refs/heads/main' }}
      - uses: actions/cache/restore@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6.1.0
      - uses: actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6.1.0
";

/// The violation of the `actions/cache` step at `path:line`.
fn cache_saved(path: &str, line: usize) -> String {
    format!(
        "{path}:{line}: `actions/cache` saves on a miss, here off `main`: restore with \
         `actions/cache/restore`, and save with `actions/cache/save` from `main` only, or build \
         its key only from `hashFiles` of tracked files, `runner.os`, `runner.arch` and a step's \
         `echo \"<name>=$(rustc --version)\" >> \"$GITHUB_OUTPUT\"` (cache-saves)"
    )
}

#[test]
fn caches_are_saved_from_main_only() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write(
            ".github/workflows/ci.yml",
            &format!("on: [pull_request]\n{STEPS}"),
        )
        .write(
            ".github/workflows/main.yml",
            &format!("on:\n  push:\n{STEPS}"),
        );
    let rust_cache = |path: &str, line: usize| {
        format!(
            "{path}:{line}: the Rust cache is saved off `main`: set `save-if: ${{{{ github.ref \
             == 'refs/heads/main' }}}}` (cache-saves)"
        )
    };
    assert_eq!(
        fixture.violations(Rule::CacheSaves),
        [
            rust_cache(".github/workflows/ci.yml", 8),
            rust_cache(".github/workflows/ci.yml", 12),
            cache_saved(".github/workflows/ci.yml", 16),
            rust_cache(".github/workflows/main.yml", 9),
            rust_cache(".github/workflows/main.yml", 13),
        ]
    );
}

/// A composite action's `actions/cache` steps: a content-addressed key, then
/// keys a ref, a run or an untracked file changes.
const ACTION: &str = r#"runs:
  using: composite
  steps:
    - id: rust
      shell: bash
      run: echo "version=$(rustc --version | tr -c '[:alnum:].\n' -)" >> "$GITHUB_OUTPUT"
    - id: dated
      shell: bash
      run: echo "version=$(rustc --version)-$(date +%s)" >> "$GITHUB_OUTPUT"
    - uses: actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6.1.0
      with:
        key: tools-${{ runner.os }}-${{ steps.rust.outputs.version }}-${{ hashFiles('crates/core/**', '!crates/core/src/lib.rs', 'Cargo.toml') }}
    - uses: actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6.1.0
      with:
        key: tools-${{ hashFiles('target/**') }}
    - uses: actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6.1.0
      with:
        key: tools-${{ github.head_ref }}-${{ hashFiles('Cargo.toml') }}
    - uses: actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6.1.0
      with:
        key: tools-${{ steps.dated.outputs.version }}
    - uses: actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6.1.0
      with:
        key: tools-${{ steps.rust.outputs.other }}
"#;

#[test]
fn a_content_addressed_key_may_save_anywhere() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write(".github/actions/tools/action.yml", ACTION);
    assert_eq!(
        fixture.violations(Rule::CacheSaves),
        [13, 16, 19, 22].map(|line| cache_saved(".github/actions/tools/action.yml", line))
    );
}
