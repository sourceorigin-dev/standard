//! `safety-section`: every `unsafe fn` says in its docs what a caller must
//! uphold.

use syn::{Attribute, Expr, ExprLit, Lit, Meta, Safety};

use super::markdown::MarkdownLine;
use super::walk::{Found, Function, Inspect, Scope};
use super::{Finding, Repository};

/// An [`Inspect`] that finds each `unsafe fn` whose docs have no `# Safety`
/// heading, but a trait impl's methods, whose docs are their trait's.
struct SafetySections;

impl Inspect for SafetySections {
    fn function(&mut self, function: Function<'_>, scope: Scope, found: &mut Found<'_>) {
        let signature = function.signature;
        let unsafe_fn = matches!(signature.safety, Safety::Unsafe(_));
        if !unsafe_fn || scope.trait_impl || Self::documented(function.attributes) {
            return;
        }
        found.push(
            signature.ident.span().start().line,
            format!(
                "`{}` is an `unsafe fn` without a `# Safety` section: say in its docs what a \
                 caller must uphold",
                signature.ident
            ),
        );
    }
}

impl SafetySections {
    /// Whether the docs in `attributes` have a `Safety` heading, at any
    /// level, outside code blocks.
    fn documented(attributes: &[Attribute]) -> bool {
        let docs: Vec<String> = attributes
            .iter()
            .filter_map(|attribute| match &attribute.meta {
                Meta::NameValue(doc) if doc.path.is_ident("doc") => match &doc.value {
                    Expr::Lit(ExprLit {
                        lit: Lit::Str(text),
                        ..
                    }) => Some(text.value()),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        MarkdownLine::all(&docs.join("\n")).any(|line| line.heading() == Some("Safety"))
    }
}

impl Repository {
    /// Each `unsafe fn`, in a file that isn't generated, whose docs have no
    /// `# Safety` heading, private, nested and `extern` ones included, but a
    /// trait impl's methods.
    pub(super) fn safety_section(&self) -> Vec<Finding> {
        self.sources
            .iter()
            .filter(|source| !source.generated)
            .flat_map(|source| self.walk(source, &mut SafetySections))
            .collect()
    }
}
