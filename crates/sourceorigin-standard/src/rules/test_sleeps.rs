//! `test-sleeps`: tests wait on events, and say why when they wait on the
//! clock.

use std::ops::RangeInclusive;

use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Expr, ExprCall, Lit, Meta, Token};

use super::comments::WALL_CLOCK;
use super::source::Source;
use super::walk::{Function, Inspect, Scope, Walk};
use super::{Finding, Repository};

/// The functions that wait on the clock, by the last segment of their path.
const SLEEPS: [&str; 2] = ["sleep", "sleep_until"];

/// The sleeps of one file's test code.
struct Sleeps<'a> {
    source: &'a Source,
    /// The lines of each test function's body whose clock tokio pauses.
    paused: Vec<RangeInclusive<usize>>,
    findings: Vec<Finding>,
}

impl Inspect for Sleeps<'_> {
    fn function(&mut self, function: Function<'_>, _scope: Scope) {
        if function.attributes.iter().any(Self::pauses) {
            let span = function.body.span();
            self.paused.push(span.start().line..=span.end().line);
        }
    }

    fn call(&mut self, call: &ExprCall, scope: Scope) {
        let Expr::Path(function) = &*call.func else {
            return;
        };
        let Some(name) = function.path.segments.last().map(|last| &last.ident) else {
            return;
        };
        let line = name.span().start().line;
        if !scope.test
            || !SLEEPS.iter().any(|sleep| name == sleep)
            || self.paused.iter().any(|paused| paused.contains(&line))
            || self.source.comments.iter().any(|comment| {
                comment.ends_above(scope.statement) && comment.lines_marked(WALL_CLOCK) > 0
            })
        {
            return;
        }
        self.findings.push(Finding {
            path: self.source.path.clone(),
            line,
            message: format!(
                "the test waits on the clock with `{name}`: await the channel, notification or \
                 state change that shows what it waits for, or, when nothing signals it, say \
                 why in a `// {WALL_CLOCK} <why>` comment above the statement"
            ),
        });
    }
}

impl Sleeps<'_> {
    /// Whether `attribute` is a test attribute setting `start_paused = true`,
    /// as `#[tokio::test(start_paused = true)]` does.
    fn pauses(attribute: &syn::Attribute) -> bool {
        let is_test = attribute
            .path()
            .segments
            .last()
            .is_some_and(|last| last.ident == "test");
        is_test
            && attribute
                .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                .is_ok_and(|arguments| {
                    arguments.iter().any(|argument| {
                        matches!(
                            argument,
                            Meta::NameValue(setting)
                                if setting.path.is_ident("start_paused")
                                    && matches!(
                                        &setting.value,
                                        Expr::Lit(syn::ExprLit { lit: Lit::Bool(on), .. })
                                            if on.value
                                    )
                        )
                    })
                })
    }
}

impl Repository {
    /// Each `sleep` or `sleep_until` call in test code, outside a function
    /// whose test attribute sets `start_paused = true`, without a
    /// `// wall-clock:` comment directly above its statement.
    pub(super) fn test_sleeps(&self) -> Vec<Finding> {
        let mut findings = Vec::new();
        for source in self.sources.iter().filter(|source| !source.generated) {
            let mut sleeps = Sleeps {
                source,
                paused: Vec::new(),
                findings: Vec::new(),
            };
            Walk::file(
                source,
                self.workspace.modules.is_test(&source.path),
                &mut sleeps,
            );
            findings.extend(sleeps.findings);
        }
        findings
    }
}
