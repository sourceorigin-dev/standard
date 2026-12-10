//! How `just check-changed` runs the recipes of .github/workflows/ci.yml:
//! each here on the whole workspace, but `lints`, which needs its own
//! toolchain. The `ci_matches_the_workflow` test fails while `check-changed`
//! can't follow ci.yml.

use sourceorigin_standard::check_changed::{Ci, Recipe, Run};

/// The recipes that don't run here on the whole workspace.
pub const CI: Ci = Ci {
    recipes: &[Recipe {
        command: &["just", "lints"],
        run: Run::InCi("needs the pinned nightly, cargo-dylint and dylint-link"),
    }],
};

#[cfg(test)]
mod tests {
    #[test]
    fn ci_matches_the_workflow() {
        super::CI
            .check_workflow(sourceorigin_standard::workspace!().root())
            .expect("check-changed follows ci.yml and filters.yml");
    }
}
