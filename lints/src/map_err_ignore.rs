//! `map_err_ignore`: `map_err` closures that drop an error carrying
//! something.

use rustc_hir::{Closure, Expr, ExprKind, PatKind};
use rustc_lint::{LateContext, LateLintPass};
use rustc_middle::ty::layout::LayoutOf;
use rustc_middle::ty::{self, Ty};
use rustc_span::{Symbol, sym};

use crate::code::Code;
use crate::report::Report;

dylint_linting::declare_lint! {
    /// Flags `.map_err(|_| …)` on a `Result` whose error carries something,
    /// as Clippy's `map_err_ignore` does: the closure drops what went wrong.
    /// Keep the error as the new one's source, `|error| …`.
    ///
    /// Not flagged: an error that carries nothing, whose type is zero-sized,
    /// such as tokio's `Elapsed`, `()` or a unit struct, and test code.
    pub MAP_ERR_IGNORE,
    Warn,
    "a `map_err(|_| …)` that drops an error carrying something"
}

dylint_linting::declare_lint_pass!(MapErrIgnore => [MAP_ERR_IGNORE]);

impl<'tcx> LateLintPass<'tcx> for MapErrIgnore {
    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        if let ExprKind::MethodCall(method, receiver, [closure], _) = expr.kind
            && method.ident.name == Symbol::intern("map_err")
            && cx
                .typeck_results()
                .type_dependent_def_id(expr.hir_id)
                .is_some_and(|method| cx.tcx.inherent_impl_of_assoc(method).is_some())
            && let ExprKind::Closure(&Closure {
                body, fn_decl_span, ..
            }) = closure.kind
            && let [parameter] = cx.tcx.hir_body(body).params
            && matches!(parameter.pat.kind, PatKind::Wild)
            && !expr.span.from_expansion()
            && let Some(error) = Self::error(cx, cx.typeck_results().expr_ty(receiver).peel_refs())
            && !Self::carries_nothing(cx, error.peel_refs())
            && !cx.in_tests(expr.hir_id)
        {
            Report::new(
                MAP_ERR_IGNORE,
                format!(
                    "this closure drops the `{error}` it is given, and with it what went wrong"
                ),
                "keep it as the new error's source, `|error| …`; an error that carries nothing, \
                 whose type is zero-sized, passes",
            )
            .emit(cx, expr.hir_id, fn_decl_span);
        }
    }
}

impl MapErrIgnore {
    /// The error type of `result`, when it is a `Result`.
    fn error<'tcx>(cx: &LateContext<'tcx>, result: Ty<'tcx>) -> Option<Ty<'tcx>> {
        match result.kind() {
            ty::Adt(adt, args) if cx.tcx.is_diagnostic_item(sym::Result, adt.did()) => {
                Some(args.type_at(1))
            }
            _ => None,
        }
    }

    /// Whether every value of `error` is alike, so dropping it loses
    /// nothing: its layout is zero-sized. A generic error's isn't known,
    /// so it carries something.
    fn carries_nothing<'tcx>(cx: &LateContext<'tcx>, error: Ty<'tcx>) -> bool {
        cx.layout_of(error).is_ok_and(|layout| layout.is_zst())
    }
}
