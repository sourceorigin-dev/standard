//! What the lints ask of the code they read: where it sits, and what its
//! definitions declare.

use clippy_utils::is_in_test;
use rustc_hir::HirId;
use rustc_hir::def_id::DefId;
use rustc_lint::{LateContext, LintContext};
use rustc_middle::query::IntoQueryKey;
use rustc_middle::ty::{FnSig, Ty};

/// What a lint asks of the code around a node, and of a definition.
pub(crate) trait Code<'tcx> {
    /// Whether `hir_id` is test code: inside a `#[test]` function or a
    /// `#[cfg(test)]` item, or in an integration test (a test crate whose root
    /// is `tests/<name>.rs` or `tests/<name>/main.rs`). A library's or
    /// binary's own test build is not, so its other code reads as in its
    /// normal build.
    fn in_tests(&self, hir_id: HirId) -> bool;

    /// The type of the item, field or impl `def_id`, over its own generic
    /// parameters.
    fn declared_type(&self, def_id: impl IntoQueryKey<DefId>) -> Ty<'tcx>;

    /// The signature of the function `def_id`, over its own generic
    /// parameters, with its outer binder stripped: its late-bound lifetimes
    /// are escaping bound variables, which the caller must handle.
    fn declared_sig(&self, def_id: impl IntoQueryKey<DefId>) -> FnSig<'tcx>;

    /// Whether `def_id` is defined in one of the crates named `crates`.
    fn defined_in(&self, def_id: DefId, crates: &[&str]) -> bool;
}

impl<'tcx> Code<'tcx> for LateContext<'tcx> {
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

    fn declared_type(&self, def_id: impl IntoQueryKey<DefId>) -> Ty<'tcx> {
        self.tcx
            .type_of(def_id)
            .instantiate_identity()
            .skip_norm_wip()
    }

    fn declared_sig(&self, def_id: impl IntoQueryKey<DefId>) -> FnSig<'tcx> {
        self.tcx
            .fn_sig(def_id)
            .instantiate_identity()
            .skip_norm_wip()
            .skip_binder()
    }

    fn defined_in(&self, def_id: DefId, crates: &[&str]) -> bool {
        crates.contains(&self.tcx.crate_name(def_id.krate).as_str())
    }
}
