//! `too_many_lines`: function bodies too long to read at once.

use clippy_utils::get_async_fn_body;
use clippy_utils::source::SpanExt;
use rustc_hir::def_id::LocalDefId;
use rustc_hir::intravisit::FnKind;
use rustc_hir::{Block, Body, Expr, ExprKind, FnDecl, MatchSource, StmtKind};
use rustc_lint::{LateContext, LateLintPass};
use rustc_span::Span;

use crate::code::Code;
use crate::report::Report;

dylint_linting::declare_lint! {
    /// Flags a function whose body holds more than 100 lines of code, the
    /// lines between its braces that aren't blank or comments, as Clippy's
    /// `too_many_lines` counts them. Split it where it does more than one
    /// thing, each part named for what it does.
    ///
    /// Not flagged: test code, a body that is only a `match`, closures,
    /// which their function counts, and functions a macro expands to.
    pub TOO_MANY_LINES,
    Warn,
    "a function whose body holds more than 100 lines of code"
}

dylint_linting::declare_lint_pass!(TooManyLines => [TOO_MANY_LINES]);

/// The most lines of code a body may hold, Clippy's default.
const THRESHOLD: usize = 100;

impl<'tcx> LateLintPass<'tcx> for TooManyLines {
    fn check_fn(
        &mut self,
        cx: &LateContext<'tcx>,
        kind: FnKind<'tcx>,
        _: &'tcx FnDecl<'tcx>,
        body: &'tcx Body<'tcx>,
        span: Span,
        def_id: LocalDefId,
    ) {
        let hir_id = cx.tcx.local_def_id_to_hir_id(def_id);
        let written = get_async_fn_body(cx.tcx, body).unwrap_or(body.value);
        if matches!(kind, FnKind::Closure)
            || span.from_expansion()
            || cx.in_tests(hir_id)
            || Self::only_match(written)
        {
            return;
        }
        let Some(lines) = written.span.with_source_text(cx, Self::code_lines) else {
            return;
        };
        if lines > THRESHOLD {
            Report::new(
                TOO_MANY_LINES,
                format!("this function's body holds {lines} lines of code, over {THRESHOLD}"),
                "split it where it does more than one thing, each part a function named for what \
                 it does; a body that is only a `match` passes",
            )
            .emit(cx, hir_id, cx.tcx.def_span(def_id));
        }
    }
}

impl TooManyLines {
    /// Whether `body` is a block holding nothing but one `match`, as its
    /// value or as its one statement.
    fn only_match(body: &Expr<'_>) -> bool {
        let ExprKind::Block(block, _) = body.kind else {
            return false;
        };
        let only = match block {
            Block {
                stmts: [],
                expr: Some(expr),
                ..
            } => expr,
            Block {
                stmts: [statement],
                expr: None,
                ..
            } => match statement.kind {
                StmtKind::Expr(expr) | StmtKind::Semi(expr) => expr,
                _ => return false,
            },
            _ => return false,
        };
        matches!(only.kind, ExprKind::Match(_, _, MatchSource::Normal))
    }

    /// The lines of code of `source`, a block: those between its braces
    /// that aren't blank or a `//` comment.
    fn code_lines(source: &str) -> usize {
        let lines: Vec<&str> = source.lines().collect();
        lines
            .get(1..lines.len().saturating_sub(1))
            .unwrap_or_default()
            .iter()
            .map(|line| line.trim())
            .filter(|line| !line.is_empty() && !line.starts_with("//"))
            .count()
    }
}
