//! Shell scripts, as the rules read them: their commands, and each
//! command's words.

/// Where a script's line is read: from which byte, and whether the next line
/// continues its command, as in a folded YAML block.
#[derive(Clone, Copy)]
pub(super) struct Scan {
    pub(super) from: usize,
    pub(super) folds: bool,
}

impl Scan {
    /// A whole line, ending its command unless it ends in `\`.
    pub(super) const LINE: Self = Self {
        from: 0,
        folds: false,
    };
}

/// A word of a shell command.
#[derive(Clone, Copy)]
pub(super) struct Word<'a> {
    pub(super) text: &'a str,
    /// The line it is on, from 1.
    pub(super) line: usize,
    /// The byte of that line it ends at.
    pub(super) end: usize,
}

/// A shell command's words, from the start of a line or the `;`, `|`, `&`,
/// `(`, `)` or `` ` `` before it, to the next, or to the end of a line that
/// doesn't continue it.
pub(super) struct Command<'a>(Vec<Word<'a>>);

/// A line's code: its words, each with the byte it starts at, `None` for
/// each separator between them, and its text before any comment.
struct Code<'a> {
    words: Vec<Option<(usize, &'a str)>>,
    text: &'a str,
}

impl<'a> Command<'a> {
    /// The commands of `script`, each line read whole.
    pub(super) fn script(script: &'a str) -> Vec<Self> {
        Self::read(script, |_| Some(Scan::LINE))
    }

    /// The commands of the lines of `script` that `scanned` takes, given
    /// each line's number from 1; a line it skips ends the command before
    /// it. A command continues on the next line after one that ends in `\`
    /// or folds. From a `#` that starts a word, the line is a comment, and a
    /// heredoc's body, up to the line of its delimiter alone, is text.
    pub(super) fn read(script: &'a str, scanned: impl Fn(usize) -> Option<Scan>) -> Vec<Self> {
        let mut words = Vec::new();
        let mut heredoc: Option<&str> = None;
        let mut continued = false;
        for (index, text) in script.lines().enumerate() {
            let line = index + 1;
            let scan = scanned(line);
            let read = scan.and_then(|scan| text.get(scan.from..));
            if let Some(delimiter) = heredoc {
                if read.is_some_and(|read| read.trim() == delimiter) {
                    heredoc = None;
                }
                continue;
            }
            let (Some(scan), Some(read)) = (scan, read) else {
                words.push(None);
                continued = false;
                continue;
            };
            let code = Code::read(read, !continued);
            words.extend(code.words.iter().map(|word| {
                word.map(|(start, text)| Word {
                    text,
                    line,
                    end: scan.from + start + text.len(),
                })
            }));
            heredoc = code.heredoc();
            let commented = code.text.len() < read.len();
            continued = heredoc.is_none()
                && (scan.folds && !commented || code.text.trim_end().ends_with('\\'));
            if !continued {
                words.push(None);
            }
        }
        words
            .split(Option::is_none)
            .filter(|command| !command.is_empty())
            .map(|command| Self(command.iter().flatten().copied().collect()))
            .collect()
    }

    /// Its words, in order.
    pub(super) fn words(&self) -> &[Word<'a>] {
        &self.0
    }

    /// The words after the command word, if it is `program` or a path
    /// ending in `/program`. The command word is the word after any
    /// `NAME=value` assignments, the keywords `if`, `then`, `elif`, `else`,
    /// `do`, `while`, `until`, `!` and `{`, and the commands that run the
    /// command after them, with their options: `env`, `exec`, `time`,
    /// `nice`, `sudo`, and `timeout` with its duration.
    pub(super) fn runs(&self, program: &str) -> Option<&[Word<'a>]> {
        let word = |at: usize| self.0.get(at).map(|word| word.text);
        let mut at = 0;
        while let Some(current) = word(at) {
            let assignment = current.split_once('=').is_some_and(|(name, _)| {
                name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                    && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            });
            let (valued, positional): (&[&str], usize) = match current {
                _ if assignment => (&[], 0),
                "if" | "then" | "elif" | "else" | "do" | "while" | "until" | "!" | "{" | "time" => {
                    (&[], 0)
                }
                "env" => (&["-u", "-C", "-S"], 0),
                "exec" => (&["-a"], 0),
                "nice" => (&["-n"], 0),
                "sudo" => (&["-u", "-g", "-h", "-p", "-C", "-D", "-r", "-t", "-U"], 0),
                "timeout" => (&["-s", "-k"], 1),
                _ => break,
            };
            at += 1;
            while let Some(option) = word(at).filter(|word| word.starts_with('-')) {
                at += if valued.contains(&option) { 2 } else { 1 };
            }
            at += positional;
        }
        word(at)?
            .strip_suffix(program)
            .is_some_and(|path| path.is_empty() || path.ends_with('/'))
            .then(|| &self.0[at + 1..])
    }
}

impl<'a> Code<'a> {
    /// The code of `line`, which starts a command when `starts`. Each `;`,
    /// `|`, `&`, `(`, `)` or `` ` `` outside quotes ends a word and is a
    /// separator; a word that starts with a quote is left out, and each
    /// word loses a trailing `,` or `$`, the `$` of `$(`. When it starts a
    /// command, its first word loses just's `@` or `-`.
    fn read(line: &'a str, starts: bool) -> Self {
        let mut words = Vec::new();
        let mut start = None;
        let mut quote: Option<char> = None;
        let mut text = line;
        for (at, c) in line.char_indices().chain([(line.len(), ' ')]) {
            if quote.is_none() && start.is_none() && c == '#' {
                text = &line[..at];
                break;
            }
            let separator = quote.is_none() && matches!(c, ';' | '|' | '&' | '(' | ')' | '`');
            if quote.is_none() && (c.is_whitespace() || separator) {
                if let Some(from) = start.take() {
                    words.push(Some((from, &line[from..at])));
                }
                if separator {
                    words.push(None);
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
        let words = words
            .into_iter()
            .enumerate()
            .filter(|(_, word)| word.is_none_or(|(_, word)| !word.starts_with(['"', '\''])))
            .map(|(index, word)| {
                word.map(|(at, word)| {
                    let trimmed = word
                        .strip_prefix(['@', '-'])
                        .filter(|rest| starts && index == 0 && !rest.starts_with('-'))
                        .unwrap_or(word);
                    let at = at + word.len() - trimmed.len();
                    (at, trimmed.trim_end_matches([',', '$']))
                })
            })
            .filter(|word| word.is_none_or(|(_, word)| !word.is_empty() && word != "\\"))
            .collect();
        Self { words, text }
    }

    /// The delimiter of the heredoc the code opens, such as `EOF` for
    /// `cat <<'EOF'`, whose body is text up to a line of it alone. It
    /// starts with a letter, `_` or a quote, and sits outside an open
    /// `$((`, unlike the shifts in `$((1 << 2))` and `$((1 << n))`.
    fn heredoc(&self) -> Option<&'a str> {
        let line = self.text;
        let at = line.match_indices("<<").map(|(at, _)| at).find(|&at| {
            let before = &line[..at];
            !line[at + 2..].starts_with('<')
                && !before.ends_with('<')
                && before.matches("((").count() <= before.matches("))").count()
        })?;
        let rest = line[at + 2..].trim_start_matches('-').trim_start();
        if !rest.starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '_' | '\'' | '"')) {
            return None;
        }
        let rest = rest.trim_start_matches(['\'', '"']);
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        Some(&rest[..end]).filter(|delimiter| !delimiter.is_empty())
    }
}
