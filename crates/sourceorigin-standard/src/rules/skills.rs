//! `skills-synced`: the agent skills the crate ships, and a repository's
//! copies of them in `.agents/skills`, which `.gitattributes` marks
//! generated.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::fix::{Checked, Fix};
use super::{Error, Finding, Repository};
use crate::vcs::{Files, Generated, Tracked};
use crate::{File, ReadError};

/// Where a repository's skills live, from its root.
pub(super) const DIR: &str = ".agents/skills";

/// The file that marks the copies `linguist-generated`, from the root.
const ATTRIBUTES: &str = ".gitattributes";

/// The line a synced `SKILL.md` carries after its frontmatter.
pub(super) const MARKER: &str = "<!-- Synced from the sourceorigin-standard crate by \
                                 `cargo xtask standard skills`: change it there, not here. -->";

/// A skill the crate ships, from its `skills/<name>` directory.
pub(super) struct Skill {
    pub(super) name: &'static str,
    /// Each file, by its path in the skill's directory, with its text.
    pub(super) files: &'static [(&'static str, &'static str)],
}

/// Declares [`SKILLS`], embedding each listed file of `skills/`.
macro_rules! skills {
    ($($name:literal => [$($file:literal),+ $(,)?],)*) => {
        /// Every skill the crate ships.
        pub(super) const SKILLS: &[Skill] = &[$(Skill {
            name: $name,
            files: &[$(($file, include_str!(concat!("../../skills/", $name, "/", $file)))),+],
        }),*];
    };
}

skills! {
    "standard" => ["SKILL.md"],
    "cleanup" => [
        "SKILL.md",
        "references/agent-brief.md",
        "references/checks.md",
        "references/review-brief.md",
        "scripts/stats.py",
    ],
    "docs" => ["SKILL.md", "references/doc-comment-review.md"],
    "review-pass" => ["SKILL.md", "references/reviewer.md"],
}

impl Skill {
    /// Whether the crate ships a skill named `name`.
    pub(super) fn ships(name: &str) -> bool {
        SKILLS.iter().any(|skill| skill.name == name)
    }

    /// The copy of its file `path`, whose text is `text`, that a repository
    /// holds: a `SKILL.md` carries [`MARKER`] after its frontmatter.
    fn copy(path: &str, text: &str) -> String {
        if path != "SKILL.md" {
            return text.to_owned();
        }
        match text
            .strip_prefix("---\n")
            .and_then(|rest| rest.split_once("\n---\n"))
        {
            Some((frontmatter, body)) => format!("---\n{frontmatter}\n---\n\n{MARKER}\n{body}"),
            None => format!("{MARKER}\n\n{text}"),
        }
    }

    /// Where its file at `path` is copied, from the repository's root.
    fn copy_path(&self, path: &str) -> PathBuf {
        Path::new(DIR).join(self.name).join(path)
    }

    /// Each of its files' copy, by its path from the repository's root.
    fn copies(&self) -> impl Iterator<Item = (PathBuf, String)> {
        self.files
            .iter()
            .map(|(path, text)| (self.copy_path(path), Self::copy(path, text)))
    }

    /// Returns the first path that blocks copying this skill in Origin, or
    /// `None` if none does. Metadata errors other than a missing path propagate.
    fn blocked(&self, files: &Files<'_>) -> Result<Option<PathBuf>, ReadError> {
        for (file, _) in self.files {
            let path = self.copy_path(file);
            let mut prefix = PathBuf::new();
            for component in &path {
                prefix.push(component);
                let Some(kind) = File(&files.root.join(&prefix)).kind()? else {
                    break;
                };
                if prefix == path {
                    if !kind.is_file() || !files.paths.contains(path.to_string_lossy().as_ref()) {
                        return Ok(Some(path));
                    }
                } else if !kind.is_dir() {
                    return Ok(Some(prefix));
                }
            }
        }
        Ok(None)
    }

    /// The `.gitattributes` line that marks its copies `linguist-generated`.
    fn attribute(&self) -> String {
        format!("{DIR}/{}/** linguist-generated", self.name)
    }
}

/// The skills a repository holds under `.agents/skills`, and the crate's
/// skills `.gitattributes` doesn't mark generated.
#[derive(Debug, Default)]
pub(super) struct Synced {
    /// Each directory holding a listed file, by name.
    dirs: BTreeMap<String, SkillDir>,
    tracked: Tracked,
    /// The path preventing each skill from being synced.
    blocked: BTreeMap<&'static str, PathBuf>,
    attributes_blocked: bool,
    /// The names of the crate's skills with a copy `.gitattributes` doesn't
    /// mark `linguist-generated`, and none unsets it on.
    unmarked: BTreeSet<&'static str>,
    /// The names of the crate's skills with a copy a `.gitattributes`
    /// unsets `linguist-generated` on.
    unset: BTreeSet<&'static str>,
}

/// A directory of `.agents/skills`.
#[derive(Debug, Default)]
struct SkillDir {
    /// Whether its `SKILL.md` carries [`MARKER`]: only then does it come
    /// from the crate, for the rule to check and `--fix` to change.
    marked: bool,
    /// Each listed file's contents, by path from the repository root.
    files: BTreeMap<PathBuf, Vec<u8>>,
}

impl Synced {
    /// Loads the listed skills under `.agents/skills` and checks which
    /// copies `.gitattributes` marks `linguist-generated`.
    pub(super) fn load(files: &Files<'_>) -> Result<Self, Error> {
        let mut synced = Self {
            tracked: files.tracked(DIR)?,
            ..Self::default()
        };
        let root = files.root;
        if matches!(synced.tracked, Tracked::Unknown) {
            synced.attributes_blocked = File(&root.join(ATTRIBUTES))
                .kind()?
                .is_some_and(|kind| !kind.is_file());
            for skill in SKILLS {
                if let Some(path) = skill.blocked(files)? {
                    synced.blocked.insert(skill.name, path);
                }
            }
        }
        for listed in &files.paths {
            let path = Path::new(listed);
            let Some(name) = path
                .strip_prefix(DIR)
                .ok()
                .filter(|inside| inside.components().count() > 1)
                .and_then(|inside| inside.iter().next())
            else {
                continue;
            };
            let name = name.to_string_lossy().into_owned();
            if synced.blocked.contains_key(name.as_str()) {
                continue;
            }
            let Some(contents) = File(&root.join(path)).bytes()? else {
                continue;
            };
            let dir = synced.dirs.entry(name).or_default();
            dir.files.insert(path.to_owned(), contents);
        }
        for (name, dir) in &mut synced.dirs {
            dir.marked = dir
                .files
                .get(&Path::new(DIR).join(name).join("SKILL.md"))
                .is_some_and(|text| String::from_utf8_lossy(text).contains(MARKER));
        }
        let copies: BTreeSet<String> = SKILLS
            .iter()
            .filter(|skill| !synced.blocked.contains_key(skill.name))
            .flat_map(|skill| skill.files.iter().map(|(path, _)| skill.copy_path(path)))
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        let states = files.linguist_generated(&copies)?;
        for skill in SKILLS {
            let has = |wanted: Generated| {
                skill.files.iter().any(|(path, _)| {
                    states.get(&*skill.copy_path(path).to_string_lossy()) == Some(&wanted)
                })
            };
            if has(Generated::Unset) {
                synced.unset.insert(skill.name);
            } else if has(Generated::Unspecified) {
                synced.unmarked.insert(skill.name);
            }
        }
        Ok(synced)
    }

    /// The line, from 1, where `found` first differs from `copy`.
    fn first_difference(found: &[u8], copy: &str) -> usize {
        let found = String::from_utf8_lossy(found);
        let (mut found, mut copy) = (found.lines(), copy.lines());
        let mut line = 1;
        loop {
            match (found.next(), copy.next()) {
                (None, None) => return line,
                (found, copied) if found != copied => return line,
                _ => line += 1,
            }
        }
    }

    /// Each copy that is missing or differs from the crate's, and each file
    /// of a marked directory the crate doesn't ship, with the fix that
    /// writes or deletes it. Untracked extra files are reported without a
    /// fix. Each skill `.gitattributes`
    /// doesn't mark generated, with the fix that appends its line, or none
    /// when a `.gitattributes` unsets it. A
    /// directory of the repository's own that shares a skill's name is
    /// reported, and left alone.
    pub(super) fn checked(&self) -> Checked {
        let sync = "run `cargo xtask standard skills`, and change the skill in \
                    sourceorigin-standard instead";
        let mut checked = Checked::default();
        let mut copies = BTreeSet::new();
        let mut attributes = Vec::new();
        for skill in SKILLS {
            if let Some(path) = self.blocked.get(skill.name) {
                checked.findings.push(Finding {
                    path: path.clone(),
                    line: 1,
                    message: format!(
                        "sync leaves the `{}` skill alone: check for an ignored file, a symlink or a file in place of a directory",
                        skill.name
                    ),
                });
                continue;
            }
            let dir = self.dirs.get(skill.name);
            if dir.is_some_and(|dir| !dir.marked) {
                checked.findings.push(Finding {
                    path: Path::new(DIR).join(skill.name).join("SKILL.md"),
                    line: 1,
                    message: format!(
                        "`{DIR}/{0}` is this repository's own skill, as its `SKILL.md` doesn't \
                         say it is synced, but sourceorigin-standard ships a `{0}` skill: rename \
                         the directory, or delete it for `cargo xtask standard skills` to write \
                         the crate's",
                        skill.name
                    ),
                });
                continue;
            }
            if self.unset.contains(skill.name) {
                let advice = match self.tracked {
                    Tracked::Unknown => format!(
                        ", checking `{ATTRIBUTES}` in `{DIR}/{}` and its parent directories",
                        skill.name
                    ),
                    Tracked::Index(_) => format!(
                        ", which `git check-attr -a {DIR}/{}/SKILL.md` helps find",
                        skill.name
                    ),
                };
                checked.findings.push(Finding {
                    path: PathBuf::from(ATTRIBUTES),
                    line: 1,
                    message: format!(
                        "a `{ATTRIBUTES}` unsets `linguist-generated` on the `{}` skill's copy, \
                         so GitHub shows it in diffs: remove the line that does{advice}",
                        skill.name
                    ),
                });
            }
            if self.unmarked.contains(skill.name) && !self.attributes_blocked {
                checked.findings.push(Finding {
                    path: PathBuf::from(ATTRIBUTES),
                    line: 1,
                    message: format!(
                        "`{ATTRIBUTES}` doesn't mark the `{}` skill's copy `linguist-generated`, \
                         so GitHub shows it in diffs: add `{}`, as `cargo xtask standard skills` \
                         does",
                        skill.name,
                        skill.attribute()
                    ),
                });
                attributes.push(skill.attribute());
            }
            for (path, copy) in skill.copies() {
                let found = dir.and_then(|dir| dir.files.get(&path));
                let (line, state) = match found {
                    Some(found) if *found == copy.as_bytes() => {
                        copies.insert(path);
                        continue;
                    }
                    Some(found) => (
                        Self::first_difference(found, &copy),
                        "differs from sourceorigin-standard's copy",
                    ),
                    None => (1, "is missing"),
                };
                checked.findings.push(Finding {
                    path: path.clone(),
                    line,
                    message: format!("the `{}` skill's file {state}: {sync}", skill.name),
                });
                checked.fixes.push(Fix::write(
                    path.clone(),
                    format!("write the `{}` skill's file", skill.name),
                    copy,
                ));
                copies.insert(path);
            }
        }
        if self.attributes_blocked && !self.unmarked.is_empty() {
            checked.findings.push(Finding {
                path: PathBuf::from(ATTRIBUTES),
                line: 1,
                message: format!(
                    "sync needs a regular `{ATTRIBUTES}` file to mark the skills generated"
                ),
            });
        }
        if !attributes.is_empty() {
            checked.fixes.push(Fix::append(
                ATTRIBUTES,
                "mark the synced skills `linguist-generated`".to_owned(),
                attributes.join("\n"),
            ));
        }
        for (name, dir) in self.dirs.iter().filter(|(_, dir)| dir.marked) {
            let what = if Skill::ships(name) {
                format!("the `{name}` skill doesn't ship this file")
            } else {
                format!("sourceorigin-standard no longer ships the `{name}` skill")
            };
            for path in dir.files.keys().filter(|path| !copies.contains(*path)) {
                if let Some(why) = self.tracked.protected(path) {
                    checked.findings.push(Finding {
                        path: path.clone(),
                        line: 1,
                        message: format!(
                            "{what}, and {why}, so `--fix` leaves it: move it out \
                             of the synced skill, or delete it"
                        ),
                    });
                    continue;
                }
                checked.findings.push(Finding {
                    path: path.clone(),
                    line: 1,
                    message: format!("{what}: {sync}"),
                });
                checked
                    .fixes
                    .push(Fix::delete(path.clone(), format!("delete it: {what}")));
            }
        }
        checked
    }
}

impl Repository {
    /// Each synced skill's file that differs from the crate's copy, is
    /// missing, or isn't the crate's, with its fix, each skill
    /// `.gitattributes` doesn't mark `linguist-generated`, with the line
    /// that marks it, and each directory of the repository's own named for
    /// a skill the crate ships. A file that
    /// isn't UTF-8 text is `config-syntax`'s to report; its fix stays.
    pub(super) fn skills_synced(&self) -> Checked {
        let mut checked = self.synced.checked();
        checked
            .findings
            .retain(|finding| !self.unreadable.contains(&finding.path));
        checked
    }
}
