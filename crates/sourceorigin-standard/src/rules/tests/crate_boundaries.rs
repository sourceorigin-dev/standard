use super::Fixture;
use crate::rules::Rule;

#[test]
fn a_bounded_crate_reaches_no_forbidden_crate_but_through_its_tests() {
    let fixture = Fixture::new();
    fixture
        .add_crate(
            "core",
            "\n[dependencies]\nstore = { path = \"../store\" }\n\n[dev-dependencies]\nhttp = \"1\"\n",
        )
        .add_crate(
            "store",
            "\n[dependencies]\nsql = { package = \"sqlx\", version = \"0.8\" }\n\n[build-dependencies]\nhttp = \"1\"\n",
        )
        .add_crate("client", "\n[dependencies]\nhttp = \"1\"\n")
        .write(
            "standard.toml",
            "[[crate-boundaries]]\ncrate = \"core\"\nforbidden = [\"http\", \"sqlx\"]\n\
             reason = \"holds the shared contracts\"\n\n\
             [[crate-boundaries]]\ncrate = \"client\"\nforbidden = [\"http\"]\nreason = \"is the client\"\n\n\
             [[crate-boundaries]]\ncrate = \"gone\"\nforbidden = []\nreason = \"was\"\n",
        );
    assert_eq!(
        fixture.violations(Rule::CrateBoundaries),
        [
            "crates/client/Cargo.toml:6: `client` depends on `http`, but it is the client: \
             remove the dependency, or move the code that needs it to a crate its boundary \
             allows (crate-boundaries)",
            "crates/core/Cargo.toml:6: `core` depends on `sqlx` through `store`, but it holds \
             the shared contracts: remove the dependency, or move the code that needs it to a \
             crate its boundary allows (crate-boundaries)",
            "crates/core/Cargo.toml:6: `core` depends on `http` through `store`, but it holds \
             the shared contracts: remove the dependency, or move the code that needs it to a \
             crate its boundary allows (crate-boundaries)",
            "standard.toml:12: `crate-boundaries` bounds `gone`, no workspace crate: remove its \
             entry (crate-boundaries)",
        ]
    );
}

#[test]
fn dev_dependencies_count_only_the_bounded_crates_own() {
    let fixture = Fixture::new();
    fixture
        .add_crate(
            "client",
            "\n[dependencies]\nstore = { path = \"../store\" }\n\n[dev-dependencies]\nhttp = \"1\"\n",
        )
        .add_crate(
            "store",
            "\n[dependencies]\n\n[dev-dependencies]\nsqlx = \"0.8\"\n",
        )
        .write(
            "standard.toml",
            "[[crate-boundaries]]\ncrate = \"client\"\nforbidden = [\"http\", \"sqlx\"]\n\
             dev-dependencies = true\nreason = \"is the client\"\n",
        );
    assert_eq!(
        fixture.violations(Rule::CrateBoundaries),
        [
            "crates/client/Cargo.toml:9: `client` depends on `http`, but it is the client: \
             remove the dependency, or move the code that needs it to a crate its boundary \
             allows (crate-boundaries)",
        ]
    );
}
