//! Shell scripts, as the rules and `check-changed` read them: their
//! commands, and each command's words.

/// Where a script's line is read: from which byte, and whether the next line
/// continues its command, as in a folded YAML block.
#[derive(Clone, Copy)]
pub(crate) struct Scan {
    /// The byte of the line it is read from.
    pub(crate) from: usize,
    /// Whether the next line continues its command.
    pub(crate) folds: bool,
}

impl Scan {
    /// A whole line, ending its command unless it ends in `\`.
    pub(crate) const LINE: Self = Self {
        from: 0,
        folds: false,
    };
}

/// A word of a shell command.
#[derive(Clone, Copy)]
pub(crate) struct Word<'a> {
    /// Its text, as written.
    pub(crate) text: &'a str,
    /// The line it is on, from 1.
    pub(crate) line: usize,
    /// The byte of that line it ends at.
    pub(crate) end: usize,
    /// Whether quotes cover it whole, so it names no command, option or
    /// recipe.
    pub(crate) quoted: bool,
}

/// A shell command's words, from the start of a line or the `;`, `|` or
/// `&` (not a redirect's `&`) before it, to the next, or to the end of a
/// line that doesn't continue it. A `$(…)`, backticks or a subshell's
/// `( … )` holds commands of its own, and the command around it goes on
/// after it.
pub(crate) struct Command<'a>(Vec<Word<'a>>);

/// A line of a script, as the reader reads it.
struct Line<'a> {
    /// Its number, from 1.
    number: usize,
    /// The byte of the script's line that `text` starts at.
    from: usize,
    /// The part of the line it reads.
    text: &'a str,
    /// Whether it starts a command, rather than continuing one.
    starts: bool,
}

/// A command being read: its words so far, the byte of the line its
/// current word starts at, and the character that closes it, `None` for a
/// command of the script itself.
struct Open<'a> {
    /// Its words so far.
    words: Vec<Word<'a>>,
    /// The byte of the line its current word starts at, while it reads one.
    start: Option<usize>,
    /// The character that closes it, `None` for a command of the script itself.
    closer: Option<char>,
}

/// A script's commands as its lines are read: the script's own, those
/// nested in it, the innermost last, and those done.
struct Reader<'a> {
    /// The script's own command being read.
    script: Open<'a>,
    /// The nested commands being read, the innermost last.
    nested: Vec<Open<'a>>,
    /// The commands read whole.
    done: Vec<Command<'a>>,
}

/// A line's code: its text before any comment, the byte of each `<<` in it
/// outside quotes, counting the inside of a `$(…)` in double quotes, and
/// whether it ends in a `\` that escapes the line's end, which continues
/// its command.
struct Code<'a> {
    /// Its text before any comment.
    text: &'a str,
    /// The byte of each `<<` outside quotes.
    shifts: Vec<usize>,
    /// Whether it ends in a `\` that continues its command.
    continues: bool,
}

impl<'a> Command<'a> {
    /// The commands of `script`, each line read whole.
    pub(crate) fn script(script: &'a str) -> Vec<Self> {
        Self::read(script, |_| Some(Scan::LINE))
    }

    /// The commands of the lines of `script` that `scanned` takes, given
    /// each line's number from 1; a line it skips ends the command before
    /// it. A command continues on the next line after one that ends in `\`
    /// or folds. From a `#` that starts a word, the line is a comment, and a
    /// heredoc's body, up to the line of its delimiter alone, is text.
    pub(crate) fn read(script: &'a str, scanned: impl Fn(usize) -> Option<Scan>) -> Vec<Self> {
        let mut reader = Reader::new();
        let mut heredoc: Option<&str> = None;
        let mut continued = false;
        for (index, text) in script.lines().enumerate() {
            let number = index + 1;
            let scan = scanned(number);
            let read = scan.and_then(|scan| text.get(scan.from..));
            if let Some(delimiter) = heredoc {
                if read.is_some_and(|read| read.trim() == delimiter) {
                    heredoc = None;
                }
                continue;
            }
            let (Some(scan), Some(read)) = (scan, read) else {
                reader.close_all();
                continued = false;
                continue;
            };
            let code = reader.line(&Line {
                number,
                from: scan.from,
                text: read,
                starts: !continued,
            });
            heredoc = code.heredoc();
            let commented = code.text.len() < read.len();
            continued = heredoc.is_none() && !commented && (scan.folds || code.continues);
            if !continued {
                reader.end_command();
            }
        }
        reader.close_all();
        let mut commands = reader.done;
        commands.sort_by_key(|command| command.0.first().map(|word| (word.line, word.start())));
        commands
    }

    /// Its words, in order.
    pub(crate) fn words(&self) -> &[Word<'a>] {
        &self.0
    }

    /// Its words from the command word on, if the command word is `program`
    /// or a path ending in `/program`, as [`Self::invocation`] finds it.
    pub(crate) fn runs(&self, program: &str) -> Option<&[Word<'a>]> {
        self.invocation().filter(|words| {
            words[0]
                .text
                .strip_suffix(program)
                .is_some_and(|path| path.is_empty() || path.ends_with('/'))
        })
    }

    /// Its words from the command word on, none when the command word is
    /// quoted or missing. The command word is the word after any
    /// `NAME=value` assignments, the keywords `if`, `then`, `elif`, `else`,
    /// `do`, `while`, `until`, `!` and `{`, `nix develop` or `nix shell` up
    /// to its `--command` or `-c`, and the commands, by name or path, that
    /// run the command after them, with their options up to a `--` and the
    /// values those take: `env` and `sudo` with any `NAME=value` after them,
    /// even quoted, `exec`, `time`, `nice`, and `timeout` with its duration.
    pub(crate) fn invocation(&self) -> Option<&[Word<'a>]> {
        let word = |at: usize| {
            self.0
                .get(at)
                .filter(|word| !word.quoted)
                .map(|word| word.text)
        };
        let mut at = 0;
        while let Some(current) = word(at) {
            let name = current.rsplit('/').next().unwrap_or(current);
            let wrapper: Option<(&[&str], usize)> = match name {
                _ if self.0[at].assigns() => None,
                "if" | "then" | "elif" | "else" | "do" | "while" | "until" | "!" | "{" => None,
                "nix" if matches!(word(at + 1), Some("develop" | "shell")) => {
                    at += self.0[at..]
                        .iter()
                        .position(|word| word.is("--command") || word.is("-c"))?;
                    None
                }
                "env" => Some((
                    &[
                        "-u",
                        "--unset",
                        "-C",
                        "--chdir",
                        "-S",
                        "--split-string",
                        "-a",
                        "--argv0",
                    ],
                    0,
                )),
                "exec" => Some((&["-a"], 0)),
                "time" => Some((&["-f", "--format", "-o", "--output"], 0)),
                "nice" => Some((&["-n", "--adjustment"], 0)),
                "sudo" => Some((
                    &[
                        "-u",
                        "--user",
                        "-g",
                        "--group",
                        "-h",
                        "--host",
                        "-p",
                        "--prompt",
                        "-C",
                        "--close-from",
                        "-D",
                        "--chdir",
                        "-r",
                        "--role",
                        "-t",
                        "--type",
                        "-U",
                        "--other-user",
                        "-R",
                        "--chroot",
                        "-T",
                        "--command-timeout",
                    ],
                    0,
                )),
                "timeout" => Some((&["-s", "--signal", "-k", "--kill-after"], 1)),
                _ => break,
            };
            at += 1;
            let Some((valued, positional)) = wrapper else {
                continue;
            };
            while let Some(option) = word(at).filter(|word| word.starts_with('-')) {
                at += 1;
                if option == "--" {
                    break;
                }
                let takes = if option.starts_with("--") {
                    valued.contains(&option)
                } else {
                    option
                        .char_indices()
                        .skip(1)
                        .find(|&(_, letter)| {
                            valued
                                .iter()
                                .any(|flag| flag.len() == 2 && flag.ends_with(letter))
                        })
                        .is_some_and(|(byte, letter)| byte + letter.len_utf8() == option.len())
                };
                at += usize::from(takes);
            }
            at += positional;
            if matches!(name, "env" | "sudo") {
                at += self
                    .0
                    .iter()
                    .skip(at)
                    .take_while(|word| word.assigns())
                    .count();
            }
        }
        word(at)?;
        Some(&self.0[at..])
    }

    /// Whether it changes the shell's directory: `cd` or `pushd`, alone or
    /// after `builtin` or `command`.
    pub(crate) fn moves(&self) -> bool {
        let invocation = self.invocation().unwrap_or_default();
        let wrapped = usize::from(
            invocation
                .first()
                .is_some_and(|word| word.is("builtin") || word.is("command")),
        );
        invocation
            .get(wrapped)
            .is_some_and(|word| word.is("cd") || word.is("pushd"))
    }

    /// Whether a wrapper runs its command in another directory, as
    /// `env -C dir` or `sudo -D dir` do: any `--chdir` or short option
    /// holding `C` or `D` before the command word, which errs toward `true`.
    pub(crate) fn relocates(&self) -> bool {
        let command = self.invocation().map_or(0, <[Word<'_>]>::len);
        self.0[..self.0.len() - command].iter().any(|word| {
            word.text.starts_with("--chdir")
                || (word.text.starts_with('-')
                    && !word.text.starts_with("--")
                    && word.text.contains(['C', 'D']))
        })
    }

    /// Its words from Cargo's subcommand on, past any `+toolchain`, if it
    /// [`runs`](Self::runs) `cargo`.
    pub(crate) fn cargo(&self) -> Option<&[Word<'a>]> {
        let rest = &self.runs("cargo")?[1..];
        let toolchains = rest
            .iter()
            .take_while(|word| word.text.starts_with('+'))
            .count();
        Some(&rest[toolchains..])
    }
}

impl Word<'_> {
    /// Whether it is `text`, unquoted.
    pub(crate) fn is(&self, text: &str) -> bool {
        !self.quoted && self.text == text
    }

    /// Whether it is a `NAME=value` assignment once its outer quotes are
    /// stripped.
    fn assigns(&self) -> bool {
        self.text
            .trim_start_matches(['"', '\''])
            .split_once('=')
            .is_some_and(|(name, _)| {
                name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                    && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            })
    }

    /// The byte of its line it starts at.
    fn start(&self) -> usize {
        self.end - self.text.len()
    }
}

impl<'a> Line<'a> {
    /// The word of bytes `start..end` of its text: `None` for one that
    /// holds nothing but `\`. It loses a trailing `,`, and when it is the
    /// line's first and the line starts a command, just's `@` or `-`.
    fn word(&self, start: usize, end: usize) -> Option<Word<'a>> {
        let word = &self.text[start..end];
        let first = self.starts && self.text[..start].trim().is_empty();
        let (start, word) = match word.strip_prefix(['@', '-']) {
            Some(rest) if first && !rest.starts_with('-') => (start + 1, rest),
            _ => (start, word),
        };
        let trimmed = word.trim_end_matches(',');
        (!trimmed.is_empty() && trimmed != "\\").then_some(Word {
            text: trimmed,
            line: self.number,
            end: self.from + start + trimmed.len(),
            quoted: trimmed.starts_with(['"', '\'']) && trimmed.ends_with(['"', '\'']),
        })
    }
}

impl<'a> Open<'a> {
    /// A command closed by `closer`, with no words yet.
    fn new(closer: Option<char>) -> Self {
        Self {
            words: Vec::new(),
            start: None,
            closer,
        }
    }

    /// Ends its current word at byte `end` of `line`.
    fn end_word(&mut self, line: &Line<'a>, end: usize) {
        if let Some(start) = self.start.take() {
            self.words.extend(line.word(start, end));
        }
    }
}

impl<'a> Reader<'a> {
    /// A reader at the start of a script.
    fn new() -> Self {
        Self {
            script: Open::new(None),
            nested: Vec::new(),
            done: Vec::new(),
        }
    }

    /// The command being read.
    fn innermost(&mut self) -> &mut Open<'a> {
        self.nested.last_mut().unwrap_or(&mut self.script)
    }

    /// Reads `line`: each `;`, `|` or `&` outside quotes ends a command,
    /// but not the `&` of a redirect such as `2>&1` or `&>`. A `$(`, a
    /// backtick or a `(` that starts a word opens a nested one, and the `)`
    /// or backtick that matches it closes it. Any other `)` ends a command
    /// too. Outside single quotes, a `\` escapes the character after it. A
    /// `$(…)` in double quotes is text, whose own quotes and parentheses
    /// nest, so its `)` goes back to the double quote around it. Every word
    /// ends with the line.
    fn line(&mut self, line: &Line<'a>) -> Code<'a> {
        let mut code = line.text;
        let mut shifts = Vec::new();
        let mut quote: Option<char> = None;
        let mut substitutions: Vec<Option<char>> = Vec::new();
        let mut escaping = false;
        let mut previous = None;
        for (at, c) in line.text.char_indices() {
            if std::mem::take(&mut escaping) {
                continue;
            }
            let open = self.innermost();
            let rest = &line.text[at + c.len_utf8()..];
            let redirect = matches!(previous, Some('>' | '<')) || rest.starts_with('>');
            if c == '<' && rest.starts_with('<') && quote.is_none() {
                shifts.push(at);
            }
            if quote.is_some() || !substitutions.is_empty() {
                match (quote, c) {
                    (Some(closing), _) if c == closing => quote = None,
                    (None | Some('"'), '(') if quote.is_none() || previous == Some('$') => {
                        substitutions.push(quote.take());
                    }
                    (None, ')') => quote = substitutions.pop().flatten(),
                    (None, '"' | '\'') => quote = Some(c),
                    _ => {}
                }
            } else if c == '#' && open.start.is_none() {
                code = &line.text[..at];
                break;
            } else if matches!(c, ';' | '|')
                || c == '&' && !redirect
                || c == ')' && open.closer != Some(')')
            {
                open.end_word(line, at);
                self.end_command();
            } else if Some(c) == open.closer {
                open.end_word(line, at);
                self.close();
            } else if c == '`' || c == '(' && (open.start.is_none() || previous == Some('$')) {
                if c == '`' {
                    open.start.get_or_insert(at);
                }
                self.nested
                    .push(Open::new(Some(if c == '(' { ')' } else { '`' })));
            } else if c.is_whitespace() {
                open.end_word(line, at);
            } else {
                open.start.get_or_insert(at);
                if matches!(c, '"' | '\'') {
                    quote = Some(c);
                }
            }
            escaping = c == '\\' && quote != Some('\'');
            previous = Some(c);
        }
        let end = code.len();
        for open in self.nested.iter_mut().chain([&mut self.script]) {
            open.end_word(line, end);
        }
        Code {
            text: code,
            shifts,
            continues: escaping,
        }
    }

    /// Ends the command being read, which a later word starts again.
    fn end_command(&mut self) {
        let words = std::mem::take(&mut self.innermost().words);
        if !words.is_empty() {
            self.done.push(Command(words));
        }
    }

    /// Ends the innermost nested command, and goes back to the one around
    /// it.
    fn close(&mut self) {
        self.end_command();
        self.nested.pop();
    }

    /// Ends every command being read.
    fn close_all(&mut self) {
        while !self.nested.is_empty() {
            self.close();
        }
        self.end_command();
    }
}

impl<'a> Code<'a> {
    /// The delimiter of the heredoc the code opens, such as `EOF` for
    /// `cat <<'EOF'`, whose body is text up to a line of it alone. It
    /// starts with a letter, `_` or a quote, and its `<<` sits outside
    /// quotes, counting a `$(…)` in double quotes, and outside an open `$((`,
    /// unlike the shifts in `$((1 << 2))` and `$((1 << n))` and the text of
    /// `echo "a <<EOF"`.
    fn heredoc(&self) -> Option<&'a str> {
        let line = self.text;
        let at = self.shifts.iter().copied().find(|&at| {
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
