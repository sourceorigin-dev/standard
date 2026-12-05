//! Shell lines, as the rules read them: their words, and the commands they
//! run.

/// A shell command's words, from the start of a line or the `;`, `|` or `&`
/// before it, to the next.
pub(super) struct Command<'a>(Vec<&'a str>);

impl<'a> Command<'a> {
    /// The commands of `line`, as [`Command::words`] reads it: none when it
    /// is a comment, starting with `#`.
    pub(super) fn split(line: &'a str) -> Vec<Self> {
        if line.trim_start().starts_with('#') {
            return Vec::new();
        }
        Self::words(line)
            .split(|&(_, word)| word == ";")
            .map(|command| command.iter().map(|&(_, word)| word).collect())
            .collect()
    }

    /// The words of `line`, each with the byte it starts at. Each `;`, `|`
    /// or `&` outside quotes ends a word and is a `;` word of its own. A
    /// word that starts with a quote is left out. Each word loses a leading
    /// `(` and a trailing `)` or `,`, and the line's first word just's `@`
    /// or `-`.
    pub(super) fn words(line: &str) -> Vec<(usize, &str)> {
        let mut words = Vec::new();
        let mut start = None;
        let mut quote: Option<char> = None;
        for (at, c) in line.char_indices().chain([(line.len(), ' ')]) {
            let separator = quote.is_none() && matches!(c, ';' | '|' | '&');
            if quote.is_none() && (c.is_whitespace() || separator) {
                if let Some(from) = start.take() {
                    words.push((from, &line[from..at]));
                }
                if separator {
                    words.push((at, ";"));
                }
                continue;
            }
            if start.is_none() {
                start = Some(at);
            }
            match quote {
                Some(open) if c == open => quote = None,
                None if matches!(c, '"' | '\'') => quote = Some(c),
                _ => {}
            }
        }
        words
            .into_iter()
            .enumerate()
            .filter(|(_, (_, word))| !word.starts_with(['"', '\'']))
            .map(|(index, (at, word))| {
                let opened = word.trim_start_matches('(');
                let trimmed = opened
                    .strip_prefix(['@', '-'])
                    .filter(|rest| index == 0 && !rest.starts_with('-'))
                    .unwrap_or(opened);
                let at = at + word.len() - trimmed.len();
                (at, trimmed.trim_end_matches([')', ',']))
            })
            .filter(|(_, word)| !word.is_empty())
            .collect()
    }

    /// The index of the command word, if it is `program` or a path ending in
    /// `/program`: the word after any `NAME=value` assignments, the keywords
    /// `if`, `then`, `elif`, `else`, `do`, `while`, `until`, `!` and `{`,
    /// and `env`, `exec`, `time` or `nice` with their options.
    pub(super) fn runs(&self, program: &str) -> Option<usize> {
        let word = |at: usize| self.0.get(at).copied();
        let mut at = 0;
        while let Some(current) = word(at) {
            let assignment = current.split_once('=').is_some_and(|(name, _)| {
                name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                    && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            });
            match current {
                _ if assignment => at += 1,
                "if" | "then" | "elif" | "else" | "do" | "while" | "until" | "!" | "{" => at += 1,
                "env" | "exec" | "time" => {
                    at += 1;
                    while word(at).is_some_and(|word| word.starts_with('-')) {
                        at += 1;
                    }
                }
                "nice" => {
                    at += 1;
                    match word(at) {
                        Some("-n") => at += 2,
                        Some(option) if option.starts_with('-') => at += 1,
                        _ => {}
                    }
                }
                _ => break,
            }
        }
        word(at)
            .is_some_and(|word| {
                word.strip_suffix(program)
                    .is_some_and(|path| path.is_empty() || path.ends_with('/'))
            })
            .then_some(at)
    }
}

impl<'a> FromIterator<&'a str> for Command<'a> {
    fn from_iter<I: IntoIterator<Item = &'a str>>(words: I) -> Self {
        Self(words.into_iter().collect())
    }
}
