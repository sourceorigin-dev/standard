//! `error_logged_with_debug`: errors a `tracing` event logs through `Debug`,
//! or through a bare `Display` where the repository has a source-chain
//! helper.

use clippy_utils::fn_def_id;
use rustc_hir::def_id::DefId;
use rustc_hir::{Expr, ExprKind};
use rustc_lint::{LateContext, LateLintPass};
use rustc_span::hygiene::{ExpnKind, MacroKind};
use rustc_span::{Span, Symbol, sym};

use crate::error::ErrorTrait;
use crate::report::Report;

dylint_linting::declare_lint! {
    /// Flags an error (see `ErrorTrait::is_error`) a `tracing` event formats
    /// through `Debug`: a `?error` or `name = ?error` field, or a `{:?}` or
    /// `{error:?}` message argument (also an `Option` or `Result` of one).
    /// With `chain_helper` set in `dylint.toml`, it also flags one formatted
    /// through a bare `Display` (`%error`, `{error}`), which drops its source
    /// chain. Log it through `Display`, wrapped in that helper.
    ///
    /// Not flagged: `?` fields holding an `Option` of an error, formatting
    /// outside `tracing` macros, and an event an attribute macro writes, such
    /// as `#[instrument(err)]`'s, which no wrapping can change: log that
    /// error through the helper yourself, rather than with `err`.
    pub ERROR_LOGGED_WITH_DEBUG,
    Warn,
    "an error a `tracing` event logs through `Debug`, or a bare `Display` beside a chain helper"
}

/// The pass, with the repository's source-chain helper.
pub(crate) struct ErrorLoggedWithDebug {
    /// The helper the help names; with one, a bare `Display` is flagged too.
    chain_helper: Option<String>,
}

dylint_linting::impl_lint_pass!(ErrorLoggedWithDebug => [ERROR_LOGGED_WITH_DEBUG]);

/// The lint's table in the linted workspace's `dylint.toml`.
#[derive(Default, serde::Deserialize)]
struct Config {
    /// The type that displays an error with its source chain, such as
    /// sourceorigin's `ErrorChain`: the help names it, and with it set, an
    /// error logged through a bare `Display` is flagged too.
    chain_helper: Option<String>,
}

/// Where a `tracing` event writes a value.
#[derive(Clone, Copy)]
enum Place {
    /// A field: `?error`, `name = %error`.
    Field,
    /// A `format_args!` argument of the message: `{error:?}`, `{}`.
    Message,
}

/// The trait a `tracing` event formats a value through.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Debug,
    Display,
}

impl ErrorLoggedWithDebug {
    /// The pass, configured from `[error_logged_with_debug]` in
    /// `dylint.toml`.
    pub(crate) fn configured() -> Self {
        let config: Config = dylint_linting::config_or_default("error_logged_with_debug");
        Self {
            chain_helper: config.chain_helper,
        }
    }

    /// The help for an error written at `place`, in that place's syntax.
    fn help(&self, place: Place) -> String {
        match (&self.chain_helper, place) {
            (Some(helper), Place::Field) => {
                format!("log it through `Display` with `%{helper}(&error)`, which prints its source chain")
            }
            (Some(helper), Place::Message) => {
                format!("format it with `{{}}` as `{helper}(&error)`, which prints its source chain")
            }
            (None, _) => "log it through `Display` with `%`, wrapped in the repository's helper that \
                          prints its source chain (`chain_helper` under `[error_logged_with_debug]` in \
                          `dylint.toml` names it here)"
                .to_owned(),
        }
    }
}

impl<'tcx> LateLintPass<'tcx> for ErrorLoggedWithDebug {
    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        let ExprKind::Call(_, [value]) = expr.kind else {
            return;
        };
        let (Some(function), Some(error)) = (fn_def_id(cx, expr), ErrorTrait::of(cx)) else {
            return;
        };
        let Some((place, format)) = Self::formatting(cx, function, expr.span) else {
            return;
        };
        if Self::from_attribute(expr.span)
            || (format == Format::Display && self.chain_helper.is_none())
        {
            return;
        }
        let ty = cx.typeck_results().expr_ty(value).peel_refs();
        let (flagged, span, message) = match (place, format) {
            (Place::Field, Format::Debug) => (
                error.is_error(cx, ty),
                Self::written(value),
                "this error is logged through `Debug`",
            ),
            (Place::Message, Format::Debug) => (
                error.is_or_holds_error(cx, ty),
                expr.span.source_callsite(),
                "this error is formatted with `{:?}` in a `tracing` event",
            ),
            (Place::Field, Format::Display) => (
                error.is_error(cx, ty),
                Self::written(value),
                "this error is logged through a bare `Display`, which drops its source chain",
            ),
            (Place::Message, Format::Display) => (
                error.is_error(cx, ty),
                expr.span.source_callsite(),
                "this error is formatted with `{}` in a `tracing` event, which drops its source chain",
            ),
        };
        if flagged {
            Report::new(ERROR_LOGGED_WITH_DEBUG, message, self.help(place)).emit(
                cx,
                expr.hir_id,
                span,
            );
        }
    }
}

impl ErrorLoggedWithDebug {
    /// Where a `tracing` event at `span` writes the argument of a call to
    /// `function`, and through which trait: `tracing::field::debug` or
    /// `display`, which a `?` or `%` field calls, or
    /// `core::fmt::rt::Argument::new_debug` or `new_display`, which a
    /// `format_args!` argument calls. `None` for any other call.
    fn formatting(cx: &LateContext<'_>, function: DefId, span: Span) -> Option<(Place, Format)> {
        let (place, format) = match cx.tcx.item_name(function).as_str() {
            "debug" => (Place::Field, Format::Debug),
            "display" => (Place::Field, Format::Display),
            "new_debug" => (Place::Message, Format::Debug),
            "new_display" => (Place::Message, Format::Display),
            _ => return None,
        };
        let at = match place {
            Place::Field => {
                Self::is_tracing(cx, function)
                    && cx
                        .tcx
                        .opt_parent(function)
                        .is_some_and(|module| cx.tcx.item_name(module) == Symbol::intern("field"))
            }
            Place::Message => {
                cx.tcx.crate_name(function.krate) == sym::core && Self::in_tracing(cx, span)
            }
        };
        at.then_some((place, format))
    }

    /// Where the event writes `value`, which the macro borrows: a lint on a
    /// span the macro writes wouldn't show. A shorthand field (`?error`)
    /// has no span of its own, so the whole event stands for it.
    fn written(value: &Expr<'_>) -> Span {
        match value.kind {
            ExprKind::AddrOf(_, _, inner) if value.span.from_expansion() => Self::written(inner),
            _ if value.span.from_expansion() => value.span.source_callsite(),
            _ => value.span,
        }
    }

    /// Whether `span` comes from an attribute macro's expansion.
    fn from_attribute(span: Span) -> bool {
        span.macro_backtrace()
            .any(|expansion| matches!(expansion.kind, ExpnKind::Macro(MacroKind::Attr, _)))
    }

    /// Whether `span` comes from a `tracing` macro.
    fn in_tracing(cx: &LateContext<'_>, span: Span) -> bool {
        span.macro_backtrace().any(|expansion| {
            expansion
                .macro_def_id
                .is_some_and(|def_id| Self::is_tracing(cx, def_id))
        })
    }

    /// Whether `def_id` is `tracing`'s, or `tracing_core`'s, which it
    /// re-exports.
    fn is_tracing(cx: &LateContext<'_>, def_id: DefId) -> bool {
        matches!(
            cx.tcx.crate_name(def_id.krate).as_str(),
            "tracing" | "tracing_core"
        )
    }
}
