//! GitHub Actions expressions, as `check-changed` reads an `if:` or a
//! `changes` output's definition: when each holds on a ready pull request.

use std::collections::BTreeSet;
use std::fmt;

use super::Names;
use super::filters::Filters;

/// When an `if:` or an output's definition holds on a ready pull request,
/// in terms of the names it reads: `changes` outputs for an `if:`, filters
/// for an output's definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Condition {
    /// On every change.
    Always,
    /// On no change, as for `github.event_name == 'push'`.
    Never,
    /// When any of these names, never none, holds.
    Any(BTreeSet<String>),
}

/// A GitHub Actions expression, such as
/// `needs.changes.outputs.rust == 'true'`, split into tokens.
pub(super) struct Expression<'a> {
    tokens: Vec<Token<'a>>,
    /// Whether each of its characters belongs to a token or a space: a
    /// character the expression syntax has but `check-changed` doesn't
    /// read, such as `[` or `<`, leaves it partial.
    whole: bool,
}

/// A token of an expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token<'a> {
    /// A context's property path, a function's name or a number, such as
    /// `needs.changes.outputs.rust`, `always` or `1`.
    Name(&'a str),
    /// A string literal's text, between its single quotes.
    Text(&'a str),
    /// An operator, a parenthesis or a comma.
    Symbol(&'static str),
}

/// A value an expression's part evaluates to.
enum Value<'a> {
    /// A truth value: `None` when `check-changed` can't tell when it holds.
    Truth(Option<Condition>),
    /// A string literal's text.
    Text(&'a str),
    /// A context's property path.
    Name(&'a str),
}

/// Reads an expression's tokens from `at` by GitHub's precedence, `!`
/// before `==` and `!=`, before `&&`, before `||`, reading as a filter or
/// output the names after `prefix` compared with `'true'`.
struct Parser<'e, 'a> {
    tokens: &'e [Token<'a>],
    at: usize,
    prefix: &'e str,
}

/// The symbols of an expression, longest first.
const SYMBOLS: [&str; 8] = ["==", "!=", "&&", "||", "!", "(", ")", ","];

impl Condition {
    /// Whether a change matching the names `matched` runs it.
    pub(super) fn holds(&self, matched: &BTreeSet<String>) -> bool {
        match self {
            Self::Always => true,
            Self::Never => false,
            Self::Any(names) => !names.is_disjoint(matched),
        }
    }

    /// Whether `path` alone would run it, its names being `filters`'.
    pub(super) fn covers(&self, filters: &Filters, path: &str) -> bool {
        match self {
            Self::Always => true,
            Self::Never => false,
            Self::Any(names) => names.iter().any(|name| filters.matches(name, path)),
        }
    }

    /// The names it reads, none when it always or never holds.
    pub(super) fn names(&self) -> impl Iterator<Item = &String> {
        match self {
            Self::Any(names) => Some(names),
            Self::Always | Self::Never => None,
        }
        .into_iter()
        .flatten()
    }

    /// Why a change doesn't run it, as a step's outcome says.
    pub(super) fn unmet(&self) -> String {
        match self {
            Self::Never => "CI skips it on a pull request".to_owned(),
            Self::Always | Self::Any(_) => format!("no change matches {self}"),
        }
    }

    /// Holds when it or `other` holds.
    pub(super) fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Always, _) | (_, Self::Always) => Self::Always,
            (Self::Never, other) | (other, Self::Never) => other,
            (Self::Any(mut names), Self::Any(others)) => {
                names.extend(others);
                Self::Any(names)
            }
        }
    }

    /// Holds when both it and `other` hold: `None` when both are sets of names and neither contains
    /// the other.
    pub(super) fn and(self, other: Self) -> Option<Self> {
        match (self, other) {
            (Self::Never, _) | (_, Self::Never) => Some(Self::Never),
            (Self::Always, other) | (other, Self::Always) => Some(other),
            (Self::Any(names), Self::Any(others)) if names.is_subset(&others) => {
                Some(Self::Any(names))
            }
            (Self::Any(names), Self::Any(others)) => {
                others.is_subset(&names).then_some(Self::Any(others))
            }
        }
    }

    /// [`Self::or`] of two truth values, either of which may be unknown: `Always` when one is
    /// `Always`, else unknown when one is.
    fn either(left: Option<Self>, right: Option<Self>) -> Option<Self> {
        match (left, right) {
            (Some(left), Some(right)) => Some(left.or(right)),
            (Some(Self::Always), None) | (None, Some(Self::Always)) => Some(Self::Always),
            _ => None,
        }
    }

    /// [`Self::and`] of two truth values, either of which may be unknown: `Never` when one is
    /// `Never`, else unknown when one is.
    fn both(left: Option<Self>, right: Option<Self>) -> Option<Self> {
        match (left, right) {
            (Some(left), Some(right)) => left.and(right),
            (Some(Self::Never), None) | (None, Some(Self::Never)) => Some(Self::Never),
            _ => None,
        }
    }

    /// The negation of a truth value: `None` unless it always or never
    /// holds.
    fn negate(truth: Option<Self>) -> Option<Self> {
        match truth? {
            Self::Always => Some(Self::Never),
            Self::Never => Some(Self::Always),
            Self::Any(_) => None,
        }
    }

    /// Holds when `holds`, on every change, or else on none.
    fn constant(holds: bool) -> Self {
        if holds { Self::Always } else { Self::Never }
    }
}

impl fmt::Display for Condition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Always => f.write_str("every change"),
            Self::Never => f.write_str("no change"),
            Self::Any(names) => Names(names).fmt(f),
        }
    }
}

impl<'a> Expression<'a> {
    /// Splits `text`, an expression without its `${{ }}`, into tokens,
    /// skipping the characters it can't read.
    pub(super) fn new(text: &'a str) -> Self {
        let mut tokens = Vec::new();
        let mut whole = true;
        let mut rest = text.trim_start();
        while let Some(c) = rest.chars().next() {
            let (token, length) = if c == '\'' {
                let mut end = 1;
                let closed = loop {
                    let Some(quote) = rest[end..].find('\'') else {
                        break false;
                    };
                    end += quote + 1;
                    if !rest[end..].starts_with('\'') {
                        break true;
                    }
                    end += 1;
                };
                if !closed {
                    whole = false;
                    break;
                }
                (Some(Token::Text(&rest[1..end - 1])), end)
            } else if c.is_ascii_alphanumeric() || c == '_' {
                let end = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
                    .unwrap_or(rest.len());
                (Some(Token::Name(&rest[..end])), end)
            } else if let Some(symbol) = SYMBOLS.into_iter().find(|symbol| rest.starts_with(symbol))
            {
                (Some(Token::Symbol(symbol)), symbol.len())
            } else {
                whole = false;
                (None, c.len_utf8())
            };
            tokens.extend(token);
            rest = rest[length..].trim_start();
        }
        Self { tokens, whole }
    }

    /// The names it reads after `prefix`, such as `rust` in
    /// `needs.changes.outputs.rust == 'true'`, but not in a string literal.
    pub(super) fn reads(&self, prefix: &str) -> BTreeSet<String> {
        self.tokens
            .iter()
            .filter_map(|token| match token {
                Token::Name(name) => name.strip_prefix(prefix)?.split('.').next(),
                Token::Text(_) | Token::Symbol(_) => None,
            })
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// When it holds on a ready pull request, reading `<prefix><name> ==
    /// 'true'` as `name` holding: `github.event_name` is `pull_request`,
    /// `github.event.pull_request.draft` is false, and strings compare
    /// ignoring case. `None` when it isn't whole or well formed, or its
    /// truth depends on anything else that no `&&` or `||` settles, such as
    /// a status function like `always()`, `runner.os`, or an output
    /// compared otherwise.
    pub(super) fn condition(&self, prefix: &str) -> Option<Condition> {
        if !self.whole {
            return None;
        }
        let mut parser = Parser {
            tokens: &self.tokens,
            at: 0,
            prefix,
        };
        let value = parser.or()?;
        if parser.at < self.tokens.len() {
            return None;
        }
        value.truth()
    }
}

impl Value<'_> {
    /// When it is truthy: a non-empty string always is, and `github.event.pull_request.draft`
    /// never. `None` for any other property path.
    fn truth(self) -> Option<Condition> {
        match self {
            Self::Truth(truth) => truth,
            Self::Text(text) => Some(Condition::constant(!text.is_empty())),
            Self::Name(name) => {
                (name == "github.event.pull_request.draft").then_some(Condition::Never)
            }
        }
    }
}

impl<'a> Parser<'_, 'a> {
    /// Moves past the next token when it is `symbol`, and returns whether it was.
    fn eat(&mut self, symbol: &'static str) -> bool {
        let found = self.tokens.get(self.at) == Some(&Token::Symbol(symbol));
        self.at += usize::from(found);
        found
    }

    /// `and ('||' and)*`; `None` when it is malformed.
    fn or(&mut self) -> Option<Value<'a>> {
        let mut left = self.and()?;
        while self.eat("||") {
            let right = self.and()?;
            left = Value::Truth(Condition::either(left.truth(), right.truth()));
        }
        Some(left)
    }

    /// `comparison ('&&' comparison)*`.
    fn and(&mut self) -> Option<Value<'a>> {
        let mut left = self.comparison()?;
        while self.eat("&&") {
            let right = self.comparison()?;
            left = Value::Truth(Condition::both(left.truth(), right.truth()));
        }
        Some(left)
    }

    /// `unary (('==' | '!=') unary)*`.
    fn comparison(&mut self) -> Option<Value<'a>> {
        let mut left = self.unary()?;
        loop {
            let negated = if self.eat("==") {
                false
            } else if self.eat("!=") {
                true
            } else {
                return Some(left);
            };
            let right = self.unary()?;
            let equal = self.equals(&left, &right);
            left = Value::Truth(if negated {
                Condition::negate(equal)
            } else {
                equal
            });
        }
    }

    /// `'!' unary | primary`.
    fn unary(&mut self) -> Option<Value<'a>> {
        if self.eat("!") {
            let operand = self.unary()?;
            return Some(Value::Truth(Condition::negate(operand.truth())));
        }
        self.primary()
    }

    /// `'(' or ')'`, a string literal, a property path, or a function call,
    /// whose value is unknown.
    fn primary(&mut self) -> Option<Value<'a>> {
        let token = *self.tokens.get(self.at)?;
        self.at += 1;
        match token {
            Token::Symbol("(") => {
                let inner = self.or()?;
                self.eat(")").then_some(inner)
            }
            Token::Text(text) => Some(Value::Text(text)),
            Token::Name(_) if self.eat("(") => {
                if !self.eat(")") {
                    loop {
                        self.or()?;
                        if self.eat(")") {
                            break;
                        }
                        if !self.eat(",") {
                            return None;
                        }
                    }
                }
                Some(Value::Truth(None))
            }
            Token::Name(name) => Some(Value::Name(name)),
            Token::Symbol(_) => None,
        }
    }

    /// When `left == right` holds, in either order: for `<prefix><name>` and `'true'`, when `name`
    /// does; for `github.event_name` and a string, whether it is `pull_request`; for two strings,
    /// whether they match ignoring case. `None` for anything else, such as `<prefix><name>` and
    /// another string.
    fn equals(&self, left: &Value<'a>, right: &Value<'a>) -> Option<Condition> {
        let (name, text) = match (left, right) {
            (Value::Name(name), Value::Text(text)) | (Value::Text(text), Value::Name(name)) => {
                (*name, *text)
            }
            (Value::Text(left), Value::Text(right)) => {
                return Some(Condition::constant(left.eq_ignore_ascii_case(right)));
            }
            _ => return None,
        };
        if let Some(read) = name
            .strip_prefix(self.prefix)
            .filter(|read| !read.is_empty() && !read.contains('.'))
        {
            return text
                .eq_ignore_ascii_case("true")
                .then(|| Condition::Any(BTreeSet::from([read.to_owned()])));
        }
        (name == "github.event_name")
            .then(|| Condition::constant(text.eq_ignore_ascii_case("pull_request")))
    }
}
