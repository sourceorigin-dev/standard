//! The squash commits release notes are drafted from.

/// The code block that Markdown, read line by line, is in: how many backticks
/// opened it, if any.
#[derive(Default)]
pub(super) struct Fence(Option<usize>);

impl Fence {
    /// Whether the next `line` is in a code block, its fences included.
    pub(super) fn holds(&mut self, line: &str) -> bool {
        let line = line.trim_start();
        let rest = line.trim_start_matches('`');
        let ticks = line.len() - rest.len();
        match self.0 {
            Some(open) if ticks >= open && rest.trim().is_empty() => self.0 = None,
            None if ticks >= 3 && !rest.contains('`') => self.0 = Some(ticks),
            Some(_) => {}
            None => return false,
        }
        true
    }

    /// The fence that closes the block it is in, if any.
    pub(super) fn closing(&self) -> Option<String> {
        self.0.map(|ticks| "`".repeat(ticks))
    }
}

/// A squash commit, whose body is its pull request's description.
pub(super) struct Commit<'a> {
    pub(super) subject: &'a str,
    /// Whether it declares a breaking change.
    pub(super) breaking: bool,
    /// The lines of its upgrade notices.
    upgrade: Vec<&'a str>,
    /// The lines that open its description.
    intro: Vec<&'a str>,
}

/// The kind of upgrade notice a line of a body is in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Notice {
    /// Under an upgrade heading of this level, until another as high.
    Section(usize),
    /// The paragraph or list item that holds a footer or a label, and the
    /// code block or steps it introduces.
    Paragraph {
        /// The indentation of that list item, if it is one.
        within: Option<usize>,
        /// Whether it introduced steps.
        steps: bool,
    },
}

impl<'a> Commit<'a> {
    /// The headings that hold upgrade notices, in lower case.
    const HEADINGS: [&'static str; 4] = [
        "breaking change",
        "breaking changes",
        "upgrade note",
        "upgrade notes",
    ];

    /// What starts a footer that holds an upgrade notice.
    const FOOTERS: [&'static str; 2] = ["BREAKING CHANGE:", "BREAKING-CHANGE:"];

    /// What starts an upgrade notice anywhere in a line, in lower case.
    const LABELS: [&'static str; 3] = ["**breaking", "**upgrade note:", "**upgrade impact:"];

    /// What starts a line that ends a description's opening and any upgrade
    /// notice.
    const ENDINGS: [&'static str; 6] = [
        "## Checklist",
        "## Testing",
        "## Verification",
        "<!--",
        "> [!NOTE]",
        "🤖 Generated with",
    ];

    /// The most characters of a description a request holds, for a breaking
    /// change and any other.
    const LIMITS: [usize; 2] = [4000, 500];

    /// The commits of a `log`, each its subject then its body, ending in NUL.
    pub(super) fn read_log(log: &'a str) -> Vec<Self> {
        log.split_terminator('\0').map(Self::read).collect()
    }

    /// The commit a record of the log holds.
    fn read(record: &'a str) -> Self {
        let (subject, body) = record.split_once('\n').unwrap_or((record, ""));
        let mut commit = Self {
            subject,
            breaking: subject
                .split_once(':')
                .is_some_and(|(kind, _)| kind.ends_with('!') && !kind.contains(' ')),
            upgrade: Vec::new(),
            intro: Vec::new(),
        };
        let mut notice = None;
        let mut opening = true;
        let mut fence = Fence::default();
        let mut block: Vec<&str> = Vec::new();
        for line in body.lines() {
            if !fence.holds(line) {
                if Self::ENDINGS.iter().any(|ending| line.starts_with(ending)) {
                    opening = false;
                    notice = None;
                }
                let heading = line.trim_start_matches('#');
                let level = line.len() - heading.len();
                let nested = matches!(notice, Some(Notice::Section(above)) if above < level);
                if level > 0 && heading.starts_with(' ') && !nested {
                    let heading = heading.trim().to_ascii_lowercase();
                    notice = Self::HEADINGS
                        .contains(&heading.as_str())
                        .then_some(Notice::Section(level));
                    commit.breaking |= notice.is_some();
                    block.clear();
                    continue;
                }
                let item = Self::item(line);
                if let Some(Notice::Paragraph { within, steps }) = &mut notice {
                    if commit.continues(line, *within, *steps) {
                        *steps |= item.is_some();
                    } else {
                        notice = None;
                    }
                }
                if item.is_some() || line.trim().is_empty() {
                    block.clear();
                }
                if line.starts_with(['!', '<']) || notice.is_none() && line.starts_with('|') {
                    continue;
                }
                if notice.is_none() && Self::announces_upgrade(line) {
                    notice = Some(Notice::Paragraph {
                        within: Self::item(block.first().unwrap_or(&line)),
                        steps: false,
                    });
                    commit.breaking = true;
                    if opening {
                        commit.intro.truncate(commit.intro.len() - block.len());
                    }
                    commit.upgrade.append(&mut block);
                }
            }
            if notice.is_some() {
                commit.upgrade.push(line);
            } else {
                block.push(line);
                if opening {
                    commit.intro.push(line);
                }
            }
        }
        commit
    }

    /// Whether `line`, outside a code block, goes on with the notice from a
    /// label in a list item indented `within`, if in one. A list item does
    /// when nested in that one, or, with none, as one of the notice's `steps`.
    /// Other text does in the notice's paragraph, or indented. Both do after
    /// a colon or a bold line.
    fn continues(&self, line: &str, within: Option<usize>, steps: bool) -> bool {
        let text = self.upgrade.iter().rfind(|line| !line.trim().is_empty());
        let introduced = text.is_some_and(|text| {
            let text = text.trim_end();
            text.ends_with(':') || text.ends_with("**")
        });
        match (Self::item(line), within) {
            (Some(item), Some(within)) => item > within,
            (Some(_), None) => steps || introduced,
            (None, _) => {
                introduced
                    || line.trim().is_empty()
                    || line.starts_with(' ')
                    || self
                        .upgrade
                        .last()
                        .is_some_and(|last| !last.trim().is_empty())
            }
        }
    }

    /// The indentation of the list item `line` starts, if it starts one.
    fn item(line: &str) -> Option<usize> {
        let text = line.trim_start();
        text.trim_start_matches(|c: char| c.is_ascii_digit())
            .strip_prefix(['-', '*', '+', '.', ')'])?
            .starts_with(' ')
            .then_some(line.len() - text.len())
    }

    /// Whether `line` starts with a footer or holds a label.
    fn announces_upgrade(line: &str) -> bool {
        let lower = line.to_ascii_lowercase();
        Self::FOOTERS.iter().any(|footer| line.starts_with(footer))
            || Self::LABELS.iter().any(|label| lower.contains(label))
    }

    /// Its upgrade notices, then the start of its description, on one line cut
    /// to its limit in [`Self::LIMITS`].
    pub(super) fn description(&self) -> String {
        let [breaking, other] = Self::LIMITS;
        self.upgrade
            .iter()
            .chain(&self.intro)
            .filter(|line| !line.trim().is_empty())
            .flat_map(|line| line.chars().chain([' ']))
            .take(if self.breaking { breaking } else { other })
            .collect()
    }

    /// Whether its type is `fix` or `perf`.
    pub(super) fn is_fix(&self) -> bool {
        matches!(
            self.subject.split(['(', ':', '!']).next(),
            Some("fix" | "perf")
        )
    }

    /// Its subject, naming its pull request when it ends with one, and the
    /// lines of its upgrade notices.
    pub(super) fn upgrade_note(&self) -> (String, &[&'a str]) {
        let title = self
            .subject
            .strip_suffix(')')
            .and_then(|subject| subject.rsplit_once(" (#"))
            .filter(|(_, number)| number.parse::<u64>().is_ok())
            .map_or_else(
                || self.subject.to_owned(),
                |(title, number)| format!("{title} — see #{number} for upgrade details."),
            );
        (title, &self.upgrade)
    }
}
