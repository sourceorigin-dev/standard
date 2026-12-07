//! Where code sits, as the lints that exempt some code read it.

use std::path::Path;

use clippy_utils::is_in_test;
use rustc_hir::attrs::CfgEntry;
use rustc_hir::def_id::DefId;
use rustc_hir::{HirId, find_attr};
use rustc_lint::{LateContext, LintContext};
use rustc_span::FileName;

/// The words a feature's name has when only tests and their fakes use it,
/// as in `test-support`, `testing` and `fake`.
const TEST_FEATURES: [&str; 3] = ["test", "fake", "mock"];

/// What a lint asks of the code around a node.
pub(crate) trait Code {
    /// Whether `hir_id` is test code: inside a `#[test]` function or a
    /// `#[cfg(test)]` item, or in an integration test (a test crate whose root
    /// is `tests/<name>.rs` or `tests/<name>/main.rs`). A library's or
    /// binary's own test build is not, so its other code reads as in its
    /// normal build.
    fn in_tests(&self, hir_id: HirId) -> bool;

    /// Whether `hir_id` is test support: inside an item whose `#[cfg]`
    /// names `test` (`any(test, feature = "testing")`) or a feature whose
    /// name has one of `TEST_FEATURES` (`feature = "fake"`).
    fn in_test_support(&self, hir_id: HirId) -> bool;

    /// Whether `def_id` is defined in the crate being linted or in another
    /// crate of its workspace or path dependency, which Cargo compiles from
    /// relative paths, unlike registry, git and vendored dependencies and
    /// `std`.
    fn in_workspace(&self, def_id: DefId) -> bool;
}

impl Code for LateContext<'_> {
    fn in_tests(&self, hir_id: HirId) -> bool {
        let integration = self.sess().is_test_crate()
            && self
                .sess()
                .local_crate_source_file()
                .and_then(rustc_span::RealFileName::into_local_path)
                .is_some_and(|root| {
                    root.ancestors()
                        .skip(1)
                        .take(2)
                        .any(|directory| directory.file_name().is_some_and(|name| name == "tests"))
                });
        integration || is_in_test(self.tcx, hir_id)
    }

    fn in_test_support(&self, hir_id: HirId) -> bool {
        std::iter::once(hir_id)
            .chain(self.tcx.hir_parent_id_iter(hir_id))
            .filter_map(|id| find_attr!(self.tcx, id, CfgTrace(cfgs) => cfgs))
            .flatten()
            .any(|(cfg, _)| names_tests(cfg))
    }

    fn in_workspace(&self, def_id: DefId) -> bool {
        def_id.is_local()
            || match self
                .sess()
                .source_map()
                .span_to_filename(self.tcx.def_span(def_id))
            {
                FileName::Real(file) => file.local_path().is_some_and(Path::is_relative),
                _ => false,
            }
    }
}

/// Whether `cfg` names `test` or a test feature (see `TEST_FEATURES`),
/// outside a `not(…)`.
fn names_tests(cfg: &CfgEntry) -> bool {
    match cfg {
        CfgEntry::All(cfgs, _) | CfgEntry::Any(cfgs, _) => cfgs.iter().any(names_tests),
        CfgEntry::NameValue { name, value, .. } => match (name.as_str(), value) {
            ("test", None) => true,
            ("feature", Some(feature)) => TEST_FEATURES
                .iter()
                .any(|word| feature.as_str().contains(word)),
            _ => false,
        },
        _ => false,
    }
}
