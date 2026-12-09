//! Fixtures shared by the tests of each flow: a repository's filters, its
//! CI table, and the sets and scopes the tests compare.

mod changed_paths;
mod filters;
mod plan;
mod scope;
mod workflow;

use std::collections::BTreeSet;

use super::change::{Crate, Scope};
use super::{Ci, Recipe, Run};

/// Filters with `rust` reaching `workspace` through an alias of an alias.
const FILTERS: &str = "
workspace: &workspace
  - Cargo.lock
crates: &crates
  - *workspace
  - crates/core/**
rust:
  - *crates
  - apps/**
deny: ['**/Cargo.toml']
ui: [apps/ui/**]
docs: [docs/**]
";

const LINT: Recipe = Recipe {
    command: &["just", "lint"],
    run: Run::Crates {
        libraries_only: false,
    },
};
const OPENAPI_CHECK: Recipe = Recipe {
    command: &["just", "openapi-check"],
    run: Run::Only(&["daemon", "cli"]),
};
const DOC_TEST: Recipe = Recipe {
    command: &["just", "doc-test"],
    run: Run::Crates {
        libraries_only: true,
    },
};
const PLAYWRIGHT: Recipe = Recipe {
    command: &["just", "test-playwright"],
    run: Run::InCi("slow, so drafts skip it too"),
};

/// A repository's CI table: the recipes its `ci.yml` runs that don't run
/// on the whole workspace.
const CI: Ci = Ci {
    recipes: &[LINT, OPENAPI_CHECK, DOC_TEST, PLAYWRIGHT],
};

/// `strings`, such as paths or names, as a set.
fn set(strings: &[&str]) -> BTreeSet<String> {
    strings.iter().map(ToString::to_string).collect()
}

/// A change reaching the crates `names`, each with whether it has a library.
fn crates(names: &[(&str, bool)]) -> Scope {
    Scope::Crates(
        names
            .iter()
            .map(|&(name, library)| Crate {
                name: name.to_owned(),
                library,
            })
            .collect(),
    )
}
