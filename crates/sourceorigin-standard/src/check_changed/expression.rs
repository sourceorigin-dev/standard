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
    /// character `check-changed` doesn't read, such as `,`, `[` or `<`,
    /// leaves it partial.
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
    /// An operator or a parenthesis.
    Symbol(&'static str),
}

/// The value of a boolean part of an expression on a ready pull request.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Truth {
    /// One `check-changed` knows.
    Known(Condition),
    /// One that depends on what it doesn't read, such as `runner.os`, and
    /// that can't fail: a comparison or a property's truthiness.
    Opaque,
}

/// An operand of `==` or `!=`.
#[derive(Clone, Copy)]
enum Operand<'a> {
    /// A context's property path.
    Path(&'a str),
    /// A string literal's text.
    Text(&'a str),
}

/// Reads an expression's tokens from `at` as a boolean, by GitHub's
/// precedence, reading `<prefix><name> == 'true'` as `name` holding when
/// `prefix` is given.
struct Parser<'e, 'a> {
    tokens: &'e [Token<'a>],
    at: usize,
    prefix: Option<&'e str>,
}

/// The symbols of an expression, longest first.
const SYMBOLS: [&str; 7] = ["==", "!=", "&&", "||", "!", "(", ")"];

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

    /// Holds when both it and `other` hold: `None` when both are sets of
    /// names and neither contains the other.
    fn and(self, other: Self) -> Option<Self> {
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

impl Truth {
    /// `self || right`, read left to right as GitHub does: `right` only
    /// counts when `self` doesn't decide, and `Opaque` decides nothing.
    fn or(self, right: Self) -> Self {
        match (self, right) {
            (Self::Known(Condition::Always), _) => Self::Known(Condition::Always),
            (Self::Known(left), Self::Known(right)) => Self::Known(left.or(right)),
            (Self::Known(Condition::Never), right) => right,
            _ => Self::Opaque,
        }
    }

    /// `self && right`, read left to right as [`Self::or`] is: `Opaque`
    /// when the two sets of names can't be joined.
    fn and(self, right: Self) -> Self {
        match (self, right) {
            (Self::Known(Condition::Never), _) => Self::Known(Condition::Never),
            (Self::Known(left), Self::Known(right)) => {
                left.and(right).map_or(Self::Opaque, Self::Known)
            }
            (Self::Known(Condition::Always), right) => right,
            _ => Self::Opaque,
        }
    }

    /// `!self`: `Opaque` unless it always or never holds.
    fn not(self) -> Self {
        match self {
            Self::Known(Condition::Always) => Self::Known(Condition::Never),
            Self::Known(Condition::Never) => Self::Known(Condition::Always),
            Self::Known(Condition::Any(_)) | Self::Opaque => Self::Opaque,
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

    /// When it holds on a ready pull request: `github.event_name` is
    /// `pull_request`, `github.event.pull_request.draft` is false, and an
    /// ASCII string compares ignoring case. With a `prefix`,
    /// `<prefix><name> == 'true'` holds when `name` does. It reads only `||`,
    /// `&&` and parentheses joining comparisons of a property and a string
    /// with `==` or `!=`, and `!` before one of those or a property, so its
    /// value is a boolean. `None` when it reads anything else, such as a
    /// function call like `always()` or a bare string, or its truth depends on
    /// a comparison it doesn't know, such as `runner.os == 'Linux'`, that no
    /// operand before it decides.
    pub(super) fn condition(&self, prefix: Option<&str>) -> Option<Condition> {
        if !self.whole {
            return None;
        }
        let mut parser = Parser {
            tokens: &self.tokens,
            at: 0,
            prefix,
        };
        let truth = parser.or()?;
        if parser.at < self.tokens.len() {
            return None;
        }
        match truth {
            Truth::Known(condition) => Some(condition),
            Truth::Opaque => None,
        }
    }
}

impl<'a> Parser<'_, 'a> {
    /// Moves past the next token when it is `symbol`, and returns whether it
    /// was.
    fn eat(&mut self, symbol: &'static str) -> bool {
        let found = self.tokens.get(self.at) == Some(&Token::Symbol(symbol));
        self.at += usize::from(found);
        found
    }

    /// `and ('||' and)*`; `None` when it is malformed or reads what
    /// [`Expression::condition`] doesn't.
    fn or(&mut self) -> Option<Truth> {
        let mut truth = self.and()?;
        while self.eat("||") {
            truth = truth.or(self.and()?);
        }
        Some(truth)
    }

    /// `term ('&&' term)*`.
    fn and(&mut self) -> Option<Truth> {
        let mut truth = self.term()?;
        while self.eat("&&") {
            truth = truth.and(self.term()?);
        }
        Some(truth)
    }

    /// `unary | operand ('==' | '!=') operand`.
    fn term(&mut self) -> Option<Truth> {
        if let Token::Symbol("!" | "(") = self.tokens.get(self.at)? {
            return self.unary();
        }
        let left = self.operand()?;
        let negated = if self.eat("==") {
            false
        } else if self.eat("!=") {
            true
        } else {
            return None;
        };
        let right = self.operand()?;
        let equal = self.equals(left, right)?;
        Some(if negated { equal.not() } else { equal })
    }

    /// `'(' or ')' | '!' (unary | property)`: a property is truthy never
    /// when it is `github.event.pull_request.draft`, else `Opaque`.
    fn unary(&mut self) -> Option<Truth> {
        if self.eat("(") {
            let inner = self.or()?;
            return self.eat(")").then_some(inner);
        }
        if !self.eat("!") {
            return None;
        }
        let Some(Token::Name(path)) = self.tokens.get(self.at) else {
            return Some(self.unary()?.not());
        };
        self.at += 1;
        let truthy = if *path == "github.event.pull_request.draft" {
            Truth::Known(Condition::Never)
        } else {
            Truth::Opaque
        };
        Some(truthy.not())
    }

    /// A property path or a string literal.
    fn operand(&mut self) -> Option<Operand<'a>> {
        let operand = match *self.tokens.get(self.at)? {
            Token::Name(path) => Operand::Path(path),
            Token::Text(text) => Operand::Text(text),
            Token::Symbol(_) => return None,
        };
        self.at += 1;
        Some(operand)
    }

    /// When `left == right` holds, in either order: for `<prefix><name>` and
    /// `'true'`, when `name` does; for `github.event_name` and a string,
    /// whether it is `pull_request`; for two strings, whether they match.
    /// `Opaque` for any other property. `None` when a string isn't ASCII,
    /// which GitHub compares ignoring a case `check-changed` doesn't fold.
    fn equals(&self, left: Operand<'a>, right: Operand<'a>) -> Option<Truth> {
        let (path, text) = match (left, right) {
            (Operand::Path(path), Operand::Text(text))
            | (Operand::Text(text), Operand::Path(path)) => (path, text),
            (Operand::Text(left), Operand::Text(right)) => {
                return (left.is_ascii() && right.is_ascii())
                    .then(|| Truth::Known(Condition::constant(left.eq_ignore_ascii_case(right))));
            }
            (Operand::Path(_), Operand::Path(_)) => return Some(Truth::Opaque),
        };
        if !text.is_ascii() {
            return None;
        }
        let read = self
            .prefix
            .and_then(|prefix| path.strip_prefix(prefix))
            .filter(|read| !read.is_empty() && !read.contains('.'));
        Some(match read {
            Some(read) if text.eq_ignore_ascii_case("true") => {
                Truth::Known(Condition::Any(BTreeSet::from([read.to_owned()])))
            }
            None if path == "github.event_name" => Truth::Known(Condition::constant(
                text.eq_ignore_ascii_case("pull_request"),
            )),
            _ => Truth::Opaque,
        })
    }
}
