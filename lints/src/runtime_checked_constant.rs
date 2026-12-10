//! `runtime_checked_constant`: a value built from constants, which a
//! fallible constructor checks at runtime and an `expect` or `unwrap`
//! asserts.

use clippy_utils::consts::ConstEvalCtxt;
use clippy_utils::is_inside_always_const_context;
use rustc_hir::def::{DefKind, Res};
use rustc_hir::{Expr, ExprKind};
use rustc_lint::{LateContext, LateLintPass};
use rustc_middle::ty::{self, Instance};
use rustc_span::{Ident, Symbol, sym};

use crate::code::Code;
use crate::report::Report;

dylint_linting::declare_lint! {
    /// Flags `.expect()` or `.unwrap()` on what a constructor (`new`,
    /// `try_new`, `try_from`, `from_str`, `parse…`), `.parse()` or
    /// `.try_into()` of constants (literals, `const`s, `env!`, `concat!`)
    /// returns, when it is a stable `const fn` or code inside the workspace's
    /// root, a path dependency's included. Such a value should fail the build.
    ///
    /// Not flagged: other constructors, such as `Regex::new`; a call with no
    /// arguments, `const` contexts, tests and benchmarks. Its limit: one of
    /// the workspace's that does I/O, such as a `new` that opens a file, is
    /// flagged by its name, with a help that doesn't fit.
    pub RUNTIME_CHECKED_CONSTANT,
    Allow,
    "a value built from constants, checked at runtime and unwrapped"
}

dylint_linting::declare_lint_pass!(RuntimeCheckedConstant => [RUNTIME_CHECKED_CONSTANT]);

/// A constructor whose receiver and arguments are all constants.
struct Constructor {
    /// What the code calls it: `new`, `parse`.
    name: Symbol,
    /// Whether it is a stable `const fn`, which a `const` item can call.
    is_const: bool,
}

impl<'tcx> LateLintPass<'tcx> for RuntimeCheckedConstant {
    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        if let ExprKind::MethodCall(method, built, _, _) = expr.kind
            && matches!(method.ident.name.as_str(), "expect" | "unwrap")
            && !expr.span.from_expansion()
            && let Some((fallible, built_type)) = Fallible::of(cx, built)
            && let Some(Constructor { name, is_const }) = Self::constructor(cx, built, built_type)
            && !is_inside_always_const_context(cx.tcx, expr.hir_id)
            && !cx.in_tests(expr.hir_id)
            && !cx.in_benches()
        {
            let checked = fallible.checked_in_const(method.ident);
            let help = if is_const {
                format!("check it at compile time: build it in a `const` item or block, {checked}")
            } else {
                format!(
                    "check it at compile time: give `{built_type}` a `const fn` constructor and \
                     build it in a `const` item or block, {checked}; if it can't have one, as a \
                     `String`-backed type can't, build the constant in a `#[test]`, which fails \
                     on a bad one before a release, and add an exception"
                )
            };
            Report::new(
                RUNTIME_CHECKED_CONSTANT,
                format!(
                    "this `{name}` of constants is checked at runtime, and `{}` panics if it fails",
                    method.ident
                ),
                help,
            )
            .emit(cx, expr.hir_id, expr.span);
        }
    }
}

/// What a fallible constructor returns, whose `expect` and `unwrap` panic.
#[derive(Clone, Copy)]
enum Fallible {
    Option,
    Result,
}

impl Fallible {
    /// Which `expr` is, and what it holds: the `Some` or `Ok` type.
    fn of<'tcx>(cx: &LateContext<'tcx>, expr: &Expr<'_>) -> Option<(Self, ty::Ty<'tcx>)> {
        let ty::Adt(adt, args) = cx.typeck_results().expr_ty(expr).kind() else {
            return None;
        };
        let fallible = if cx.tcx.is_diagnostic_item(sym::Option, adt.did()) {
            Self::Option
        } else if cx.tcx.is_diagnostic_item(sym::Result, adt.did()) {
            Self::Result
        } else {
            return None;
        };
        Some((fallible, args.type_at(0)))
    }

    /// How a `const` that builds one fails the build on a bad value, where
    /// the code calls `method` on it.
    fn checked_in_const(self, method: Ident) -> String {
        match self {
            Self::Option => format!("where `{method}` fails the build"),
            Self::Result => format!(
                "with a `match` that `panic!`s on `Err`, which fails the build, as `Result`'s \
                 `{method}` isn't `const`"
            ),
        }
    }
}

impl RuntimeCheckedConstant {
    /// The constructor `built` calls, when its receiver and arguments are all
    /// constants and it is a stable `const fn` or the workspace's: a function or
    /// associated function named `new`, `try_new`, `try_from`, `from_str` or
    /// `parse…`, with at least one argument, or a `.parse()` or
    /// `.try_into()`, which runs the `FromStr` or `TryFrom` of `built_type`,
    /// the workspace's when it defines that type.
    fn constructor(
        cx: &LateContext<'_>,
        built: &Expr<'_>,
        built_type: ty::Ty<'_>,
    ) -> Option<Constructor> {
        let (constructor, inputs) = match built.kind {
            ExprKind::Call(callee, arguments @ [_, ..]) => {
                let ExprKind::Path(qpath) = callee.kind else {
                    return None;
                };
                let Res::Def(DefKind::Fn | DefKind::AssocFn, function) =
                    cx.qpath_res(&qpath, callee.hir_id)
                else {
                    return None;
                };
                let name = cx.tcx.item_name(function);
                let constructs =
                    matches!(name.as_str(), "new" | "try_new" | "try_from" | "from_str")
                        || name.as_str().starts_with("parse");
                if !constructs {
                    return None;
                }
                let args = cx.typeck_results().node_args(callee.hir_id);
                let function = Instance::try_resolve(cx.tcx, cx.typing_env(), function, args)
                    .ok()
                    .flatten()
                    .map_or(function, |instance| instance.def_id());
                let is_const = cx.tcx.is_stable_const_fn(function);
                (is_const || cx.in_workspace(function)).then_some(())?;
                (
                    Constructor { name, is_const },
                    arguments.iter().collect::<Vec<_>>(),
                )
            }
            ExprKind::MethodCall(method, receiver, arguments, _)
                if matches!(method.ident.name.as_str(), "parse" | "try_into") =>
            {
                let ty::Adt(adt, _) = built_type.kind() else {
                    return None;
                };
                cx.in_workspace(adt.did()).then_some(())?;
                (
                    Constructor {
                        name: method.ident.name,
                        is_const: false,
                    },
                    std::iter::once(receiver).chain(arguments).collect(),
                )
            }
            _ => return None,
        };
        let constants = ConstEvalCtxt::new(cx);
        inputs
            .into_iter()
            .all(|input| constants.eval(input).is_some())
            .then_some(constructor)
    }
}
