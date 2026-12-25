//! What the model answers, and the Markdown made of it.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::commit::Fence;
use super::gaps::Gaps;

/// One release note and the commits it covers.
#[derive(Deserialize, Serialize)]
pub(super) struct Item {
    /// One line of Markdown.
    text: String,
    /// The commits' IDs.
    commits: Vec<usize>,
}

impl Item {
    /// The items of the array `field` that have one line of text and cite at
    /// least one commit, all in `ids`, adding any other to `gaps`. An absent
    /// array has none.
    pub(super) fn list(field: Option<&Value>, ids: &BTreeSet<usize>, gaps: &mut Gaps) -> Vec<Self> {
        if field.is_some_and(|field| !field.is_array()) {
            gaps.add("skipped a malformed list of release notes", None);
        }
        field
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|value| match Self::deserialize(value) {
                Ok(item) if item.is_valid(ids) => Some(item),
                Ok(_) => {
                    gaps.add("skipped a release note with invalid text or commits", None);
                    None
                }
                Err(error) => {
                    gaps.add("skipped a malformed release note", Some(&error));
                    None
                }
            })
            .collect()
    }

    fn is_valid(&self, ids: &BTreeSet<usize>) -> bool {
        !self.text.trim().is_empty()
            && !self.text.contains(['\n', '\r'])
            && !self.commits.is_empty()
            && self.commits.iter().all(|id| ids.contains(id))
    }

    /// The IDs of the commits `items` cover.
    pub(super) fn commits(items: &[Self]) -> impl Iterator<Item = usize> {
        items.iter().flat_map(|item| &item.commits).copied()
    }
}

/// The notes the model wrote.
#[derive(Default)]
pub(super) struct Summary {
    /// The most important changes.
    pub(super) highlights: Vec<Item>,
    /// Breaking changes and how to upgrade.
    pub(super) upgrades: Vec<Item>,
    /// Features and notable fixes, by area.
    pub(super) sections: BTreeMap<String, Vec<Item>>,
}

impl Summary {
    /// The usable notes of `answer`, whose items cite `ids`, adding the others
    /// to `gaps`.
    pub(super) fn read(answer: &Value, ids: &BTreeSet<usize>, gaps: &mut Gaps) -> Self {
        let sections = answer.get("sections");
        if sections.is_some_and(|sections| !sections.is_object()) {
            gaps.add("skipped malformed sections of release notes", None);
        }
        Self {
            highlights: Item::list(answer.get("highlights"), ids, gaps),
            upgrades: Item::list(answer.get("upgrades"), ids, gaps),
            sections: sections
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(|(heading, items)| {
                    if heading.trim().is_empty() || heading.contains(['\n', '\r']) {
                        gaps.add("skipped a section with an invalid heading", None);
                        return None;
                    }
                    Some((heading.clone(), Item::list(Some(items), ids, gaps)))
                })
                .filter(|(_, items)| !items.is_empty())
                .collect(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.highlights.is_empty() && self.upgrades.is_empty() && self.sections.is_empty()
    }

    /// The IDs of the commits it covers.
    pub(super) fn commits(&self) -> BTreeSet<usize> {
        Item::commits(&self.highlights)
            .chain(Item::commits(&self.upgrades))
            .chain(
                self.sections
                    .values()
                    .flat_map(|items| Item::commits(items)),
            )
            .collect()
    }

    /// It as Markdown, adding to its upgrades each of `omitted`, a title and
    /// the lines of its instructions, and ending with the number of other
    /// `fixes`.
    pub(super) fn markdown(self, omitted: &[(String, &[&str])], fixes: usize) -> String {
        let bullets = |items: &[Item]| -> Vec<String> {
            items
                .iter()
                .map(|item| format!("- {}\n", Self::escape(&item.text)))
                .collect()
        };
        let mut upgrades = bullets(&self.upgrades);
        upgrades.extend(omitted.iter().map(|(title, instructions)| {
            let instructions = Self::instructions(instructions);
            format!("- {}\n{instructions}", Self::escape(title))
        }));
        let areas = self
            .sections
            .iter()
            .map(|(area, items)| (Self::escape(area), bullets(items)));
        let mut blocks: Vec<String> = [
            ("Highlights".to_owned(), bullets(&self.highlights)),
            ("Breaking changes and upgrading".to_owned(), upgrades),
        ]
        .into_iter()
        .chain(areas)
        .filter(|(_, bullets)| !bullets.is_empty())
        .map(|(heading, bullets)| format!("## {heading}\n\n{}\n", bullets.concat()))
        .collect();
        if fixes > 0 {
            blocks.push(format!(
                "**Other fixes and performance improvements** · {fixes}\n"
            ));
        }
        blocks.concat()
    }

    /// `lines` as paragraphs of the bullet above them, escaped except in
    /// code blocks.
    fn instructions(lines: &[&str]) -> String {
        let mut fence = Fence::default();
        let mut text = String::new();
        let mut paragraph = String::new();
        for line in lines {
            if fence.holds(line) || line.trim().is_empty() {
                text += &Self::escape(&std::mem::take(&mut paragraph));
                text.extend(["\n", line]);
            } else {
                paragraph.extend(["\n", line]);
            }
        }
        text += &Self::escape(&paragraph);
        text.extend(fence.closing().map(|fence| format!("\n{fence}")));
        let text: Vec<_> = text
            .lines()
            .map(|line| format!("  {line}").trim_end().to_owned())
            .collect();
        let text = text.join("\n");
        let text = text.trim_matches('\n');
        if text.is_empty() {
            String::new()
        } else {
            format!("\n{text}\n")
        }
    }

    /// `text` with HTML, backslashes, mentions, links and URLs escaped outside
    /// its code spans.
    pub(super) fn escape(text: &str) -> String {
        let escape = |part: &str| {
            part.replace('&', "&amp;")
                .replace('\\', "&#92;")
                .replace('<', "&lt;")
                .replace('@', "&#64;")
                .replace('[', "&#91;")
                .replace("://", "&#58;//")
        };
        let mut output = String::new();
        let mut rest = text;
        while let Some((before, after)) = rest.split_once('`')
            && let Some((code, tail)) = after.split_once('`')
        {
            output.extend([&escape(before), "`", code, "`"]);
            rest = tail;
        }
        output + &escape(rest)
    }
}
