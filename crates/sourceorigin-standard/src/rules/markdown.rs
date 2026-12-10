//! The repository's Markdown files as the docs rules read them: their lines
//! outside fenced code, and which bytes of each line are prose.

use std::path::Path;

use super::Repository;
use super::skills::MARKER;
use super::text_file::TextFile;

/// A line of a Markdown file outside fenced code.
pub(super) struct MarkdownLine<'a> {
    /// From 1.
    pub(super) number: usize,
    pub(super) text: &'a str,
}

impl TextFile {
    /// Its lines outside fenced code blocks.
    pub(super) fn markdown_lines(&self) -> impl Iterator<Item = MarkdownLine<'_>> {
        MarkdownLine::all(&self.text)
    }
}

impl<'a> MarkdownLine<'a> {
    /// The lines of the Markdown `text` outside fenced code blocks.
    pub(super) fn all(text: &'a str) -> impl Iterator<Item = Self> {
        let mut fenced = false;
        text.lines().enumerate().filter_map(move |(index, text)| {
            let trimmed = text.trim_start();
            let fence = trimmed.starts_with("```") || trimmed.starts_with("~~~");
            if fence {
                fenced = !fenced;
            }
            (!fence && !fenced).then_some(Self {
                number: index + 1,
                text,
            })
        })
    }

    /// The text of the line as an ATX heading, `#` to `######` then a
    /// space, as `# Safety` is: `Some("Safety")`. `#Safety` is no heading.
    pub(super) fn heading(&self) -> Option<&'a str> {
        let line = self.text.trim();
        let text = line.trim_start_matches('#');
        let level = line.len() - text.len();
        ((1..=6).contains(&level) && text.starts_with(' ')).then(|| text.trim())
    }

    /// Which of its bytes are inline code, backticks included.
    fn code(&self) -> Vec<bool> {
        let mut code = vec![false; self.text.len()];
        let mut open = None;
        for (at, _) in self.text.match_indices('`') {
            match open.take() {
                Some(start) => code[start..=at].fill(true),
                None => open = Some(at),
            }
        }
        code
    }

    /// The line without its inline code.
    pub(super) fn outside_code(&self) -> String {
        let code = self.code();
        self.text
            .char_indices()
            .filter(|&(at, _)| !code[at])
            .map(|(_, c)| c)
            .collect()
    }

    /// Which of its bytes are prose: not inline code, a link's destination
    /// `(…)` after `]`, an HTML tag `<a …>` or autolink `<…://…>`, or a URL,
    /// from its scheme to the next space.
    pub(super) fn prose(&self) -> Vec<bool> {
        let text = self.text;
        let mut prose: Vec<bool> = self.code().into_iter().map(|code| !code).collect();
        for (at, _) in text.match_indices("](") {
            let end = text[at..]
                .find(')')
                .map_or(text.len(), |close| at + close + 1);
            prose[at + 1..end].fill(false);
        }
        for (at, _) in text.match_indices('<') {
            let tag = text[at + 1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/');
            if let Some(close) = text[at..].find('>')
                && (tag || text[at..at + close].contains("://"))
            {
                prose[at..=at + close].fill(false);
            }
        }
        for (at, _) in text.match_indices("://") {
            let scheme = text[..at]
                .rfind(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '+' | '-' | '.'))
                .map_or(0, |before| before + 1);
            let end = text[at..]
                .find(char::is_whitespace)
                .map_or(text.len(), |space| at + space);
            prose[scheme..end].fill(false);
        }
        prose
    }
}

impl Repository {
    /// The Markdown files the docs rules read: all but a synced skill's,
    /// whose `SKILL.md` carries [`MARKER`]: the crate owns its files.
    pub(super) fn docs(&self) -> impl Iterator<Item = &TextFile> {
        let synced: Vec<&Path> = self
            .markdown
            .iter()
            .filter(|file| file.path.ends_with("SKILL.md") && file.text.contains(MARKER))
            .filter_map(|file| file.path.parent())
            .collect();
        self.markdown
            .iter()
            .filter(move |file| !synced.iter().any(|dir| file.path.starts_with(dir)))
    }
}
