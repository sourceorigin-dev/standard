use super::{Fixture, INHERITS};
use crate::rules::Rule;

#[test]
fn a_foo_rs_with_children_outside_tests_is_foo_mod_rs() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write(
            "crates/core/src/lib.rs",
            "mod deep;\nmod dir;\nmod helped;\nmod parent;\nmod stray;\nmod tested;\n",
        )
        .write("crates/core/src/parent.rs", "mod child;\n")
        .write("crates/core/src/parent/child.rs", "")
        .write("crates/core/src/tested.rs", "#[cfg(test)]\nmod tests;\n")
        .write("crates/core/src/tested/tests.rs", "")
        .write(
            "crates/core/src/helped.rs",
            "#[cfg(any(test, feature = \"test-util\"))]\nmod support;\n",
        )
        .write("crates/core/src/helped/support.rs", "")
        .write("crates/core/src/deep.rs", "#[cfg(test)]\nmod tests;\n")
        .write("crates/core/src/deep/tests.rs", "mod helpers;\n")
        .write("crates/core/src/deep/tests/helpers.rs", "")
        .write("crates/core/src/stray.rs", "")
        .write("crates/core/src/stray/orphan.rs", "")
        .write("crates/core/src/dir/mod.rs", "#[cfg(test)]\nmod tests;\n")
        .write("crates/core/src/dir/tests.rs", "")
        .write("crates/core/tests/it.rs", "mod common;\n")
        .write("crates/core/tests/it/common.rs", "");
    assert_eq!(
        fixture.violations(Rule::ParentModRs),
        [
            "crates/core/src/parent.rs:1: `crates/core/src/parent.rs` has a child module outside \
             test code, `crates/core/src/parent/child.rs`: move it to \
             `crates/core/src/parent/mod.rs` (parent-mod-rs)"
        ]
    );
}
