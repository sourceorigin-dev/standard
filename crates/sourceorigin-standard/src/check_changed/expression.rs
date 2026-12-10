//! GitHub Actions expressions, as `check-changed` reads an `if:` or a
//! `changes` output's definition: when each holds on a ready pull request.

use std::collections::BTreeSet;
use std::fmt;

use super::Names;
use super::filters::Filters;

/// When an `if:` or an output's definition holds on a ready pull request,
/// in terms of the names it reads, in lower case: `changes` outputs for an
/// `if:`, filters for an output's definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Condition {
    /// On every change.
    Always,
    /// On no change, as for `github.event_name == 'push'`.
    Never,
    /// When any of these names, never none, holds.
    Any(BTreeSet<String>),
}

/// An `if:` or an output's definition as written: an expression bare, a
/// whole `${{ … }}`, or text with `${{ … }}`s in it, each tokenized once.
pub(super) struct Source<'a> {
    /// Its expressions: the bare or whole one, or each `${{ … }}`.
    expressions: Vec<Expression<'a>>,
    /// Whether it is text around `${{ … }}`s, which GitHub reads as a
    /// string.
    text: bool,
}

/// A GitHub Actions expression, such as
/// `needs.changes.outputs.rust == 'true'`, split into tokens.
struct Expression<'a> {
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

/// The value of a part of an expression.
enum Value<'a> {
    /// A boolean, as a comparison, `!`, or `&&` or `||` of two booleans
    /// gives.
    Bool(Truth),
    /// A context's property path.
    Path(&'a str),
    /// A string literal's text.
    Text(&'a str),
    /// Anything else, as `&&` or `||` give when an operand isn't a
    /// boolean.
    Other,
}

/// Reads an expression's tokens from `at`, by GitHub's precedence:
/// `!`, then `==` and `!=`, then `&&`, then `||`. With a `prefix`,
/// `<prefix><name> == 'true'` holds when `name` does.
struct Parser<'e, 'a> {
    tokens: &'e [Token<'a>],
    at: usize,
    prefix: Option<&'e str>,
}

/// The symbols of an expression, longest first.
const SYMBOLS: [&str; 7] = ["==", "!=", "&&", "||", "!", "(", ")"];

impl Condition {
    /// Whether a change matching the names `matched`, in lower case, runs
    /// it.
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

    /// Holds on `name`, ignoring its case as GitHub does.
    fn on(name: &str) -> Self {
        Self::Any(BTreeSet::from([name.to_ascii_lowercase()]))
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

    /// The truthiness of `value`: a non-empty string always holds, and
    /// `github.event.pull_request.draft` never.
    fn of(value: Value<'_>) -> Self {
        match value {
            Value::Bool(truth) => truth,
            Value::Text(text) => Self::Known(Condition::constant(!text.is_empty())),
            Value::Path(path) if path.eq_ignore_ascii_case("github.event.pull_request.draft") => {
                Self::Known(Condition::Never)
            }
            Value::Path(_) | Value::Other => Self::Opaque,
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

impl<'a> Source<'a> {
    /// Reads `text`, splitting out each `${{ … }}`.
    pub(super) fn new(text: &'a str) -> Self {
        if !text.contains("${{") {
            return Self {
                expressions: vec![Expression::new(text)],
                text: false,
            };
        }
        let whole = text
            .strip_prefix("${{")
            .and_then(|inner| inner.strip_suffix("}}"))
            .filter(|inner| !inner.contains("}}"));
        if let Some(inner) = whole {
            return Self {
                expressions: vec![Expression::new(inner)],
                text: false,
            };
        }
        let mut expressions = Vec::new();
        let mut rest = text;
        while let Some(start) = rest.find("${{") {
            let inner = &rest[start + 3..];
            let Some(end) = inner.find("}}") else {
                expressions.push(Expression {
                    tokens: Vec::new(),
                    whole: false,
                });
                break;
            };
            expressions.push(Expression::new(&inner[..end]));
            rest = &inner[end + 2..];
        }
        Self {
            expressions,
            text: true,
        }
    }

    /// The names its expressions read after `prefix`, ignoring its case,
    /// such as `rust` in `needs.changes.outputs.rust == 'true'`, as written
    /// and not in a string literal.
    pub(super) fn reads(&self, prefix: &str) -> BTreeSet<String> {
        self.expressions
            .iter()
            .flat_map(|expression| &expression.tokens)
            .filter_map(|token| match token {
                Token::Name(name) => Parser::after(name, prefix)?.split('.').next(),
                Token::Text(_) | Token::Symbol(_) => None,
            })
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// When it holds as an `if:` on a ready pull request: `github.event_name`
    /// is `pull_request`, `github.event.pull_request.draft` is false, and
    /// an ASCII string compares ignoring case. With a `prefix`,
    /// `<prefix><name> == 'true'` holds when `name` does. `None` unless it is
    /// one expression, with no function call, whose value is a boolean it
    /// knows: a comparison such as `runner.os == 'Linux'` is unknown, and
    /// drops out only when an operand before it decides the result.
    pub(super) fn condition(&self, prefix: Option<&str>) -> Option<Condition> {
        match self.value(prefix)? {
            Value::Bool(Truth::Known(condition)) => Some(condition),
            _ => None,
        }
    }

    /// When an output it defines is `'true'`, with `prefix` the
    /// paths-filter step's outputs: as [`Self::condition`] reads a whole
    /// `${{ … }}`, or the filter a whole `${{ <prefix><filter> }}` forwards,
    /// which paths-filter sets to `true` or `false`. `None` for anything
    /// that may export another string.
    pub(super) fn output(&self, prefix: &str) -> Option<Condition> {
        if self.text {
            return None;
        }
        match self.value(Some(prefix))? {
            Value::Bool(Truth::Known(condition)) => Some(condition),
            Value::Path(path) => Parser::after(path, prefix)
                .filter(|filter| !filter.is_empty() && !filter.contains('.'))
                .map(Condition::on),
            _ => None,
        }
    }

    /// Whether GitHub evaluates each of its expressions without an error:
    /// each reads as [`Self::condition`] does, whatever its value.
    pub(super) fn safe(&self) -> bool {
        self.expressions
            .iter()
            .all(|expression| expression.parse(None).is_some())
    }

    /// Its one expression's value with `prefix`, as [`Expression::parse`]
    /// gives it: `None` for text around `${{ … }}`s.
    fn value(&self, prefix: Option<&str>) -> Option<Value<'a>> {
        match &self.expressions[..] {
            [expression] if !self.text => expression.parse(prefix),
            _ => None,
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

    /// Its value with `prefix`, when it reads whole, with no function
    /// call.
    fn parse(&self, prefix: Option<&str>) -> Option<Value<'a>> {
        if !self.whole {
            return None;
        }
        let mut parser = Parser {
            tokens: &self.tokens,
            at: 0,
            prefix,
        };
        let value = parser.or()?;
        (parser.at == self.tokens.len()).then_some(value)
    }
}

impl<'a> Parser<'_, 'a> {
    /// The rest of `path` after `prefix`, ignoring case as GitHub does for
    /// its identifiers.
    fn after<'p>(path: &'p str, prefix: &str) -> Option<&'p str> {
        path.get(..prefix.len())
            .filter(|head| head.eq_ignore_ascii_case(prefix))
            .map(|_| &path[prefix.len()..])
    }

    /// Moves past the next token when it is `symbol`, and returns whether it
    /// was.
    fn eat(&mut self, symbol: &'static str) -> bool {
        let found = self.tokens.get(self.at) == Some(&Token::Symbol(symbol));
        self.at += usize::from(found);
        found
    }

    /// `and ('||' and)*`; `None` when it is malformed or calls a function.
    fn or(&mut self) -> Option<Value<'a>> {
        let mut value = self.and()?;
        while self.eat("||") {
            value = Self::join(value, self.and()?, Truth::or);
        }
        Some(value)
    }

    /// `comparison ('&&' comparison)*`.
    fn and(&mut self) -> Option<Value<'a>> {
        let mut value = self.comparison()?;
        while self.eat("&&") {
            value = Self::join(value, self.comparison()?, Truth::and);
        }
        Some(value)
    }

    /// `left` and `right` joined by `&&` or `||`, as `truth` joins two
    /// booleans: [`Value::Other`] when either isn't one, as its value may
    /// be either operand's.
    fn join(left: Value<'a>, right: Value<'a>, truth: fn(Truth, Truth) -> Truth) -> Value<'a> {
        match (left, right) {
            (Value::Bool(left), Value::Bool(right)) => Value::Bool(truth(left, right)),
            _ => Value::Other,
        }
    }

    /// `unary (('==' | '!=') unary)?`.
    fn comparison(&mut self) -> Option<Value<'a>> {
        let left = self.unary()?;
        let negated = if self.eat("==") {
            false
        } else if self.eat("!=") {
            true
        } else {
            return Some(left);
        };
        let right = self.unary()?;
        let equal = self.equals(&left, &right);
        Some(Value::Bool(if negated { equal.not() } else { equal }))
    }

    /// `'!' unary | '(' or ')' | property | string`.
    fn unary(&mut self) -> Option<Value<'a>> {
        if self.eat("!") {
            return Some(Value::Bool(Truth::of(self.unary()?).not()));
        }
        if self.eat("(") {
            let inner = self.or()?;
            return self.eat(")").then_some(inner);
        }
        let value = match *self.tokens.get(self.at)? {
            Token::Name(path) => Value::Path(path),
            Token::Text(text) => Value::Text(text),
            Token::Symbol(_) => return None,
        };
        self.at += 1;
        (!self.eat("(")).then_some(value)
    }

    /// When `left == right` holds, in either order: for `<prefix><name>` and
    /// `'true'`, when `name` does; for `github.event_name` and a string,
    /// whether it is `pull_request`; for two strings, whether they match.
    /// `Opaque` for anything else, or a string that isn't ASCII, which
    /// GitHub compares ignoring a case `check-changed` doesn't fold.
    fn equals(&self, left: &Value<'a>, right: &Value<'a>) -> Truth {
        let (path, text) = match (left, right) {
            (Value::Path(path), Value::Text(text)) | (Value::Text(text), Value::Path(path)) => {
                (*path, *text)
            }
            (Value::Text(left), Value::Text(right)) if left.is_ascii() && right.is_ascii() => {
                return Truth::Known(Condition::constant(left.eq_ignore_ascii_case(right)));
            }
            _ => return Truth::Opaque,
        };
        if !text.is_ascii() {
            return Truth::Opaque;
        }
        let read = self
            .prefix
            .and_then(|prefix| Self::after(path, prefix))
            .filter(|read| !read.is_empty() && !read.contains('.'));
        match read {
            Some(read) if text.eq_ignore_ascii_case("true") => Truth::Known(Condition::on(read)),
            None if path.eq_ignore_ascii_case("github.event_name") => Truth::Known(
                Condition::constant(text.eq_ignore_ascii_case("pull_request")),
            ),
            _ => Truth::Opaque,
        }
    }
}
