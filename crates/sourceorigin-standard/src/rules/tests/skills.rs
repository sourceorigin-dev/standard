use std::collections::BTreeSet;
use std::path::Path;

use super::{Fixture, INHERITS};
use crate::rules::skills::{DIR, MARKER, SKILLS};
use crate::rules::{Rule, sync_skills};
use crate::workspace::Workspace;

impl Fixture {
    /// Removes the skills [`Fixture::new`] synced.
    fn without_skills(&self) -> &Self {
        std::fs::remove_dir_all(self.0.root().join(DIR)).expect("the skills are removed");
        self
    }

    /// Makes every fix, and returns those under `.claude/skills`.
    fn claude_skills_fixes(&self) -> Vec<String> {
        self.fix()
            .into_iter()
            .filter(|fix| fix.contains(".claude/skills"))
            .collect()
    }
}

#[test]
fn every_file_of_the_skills_directory_is_embedded_and_named_for_its_skill() {
    let dir = "crates/sourceorigin-standard/skills";
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let on_disk: BTreeSet<_> = Workspace::new(root)
        .inventory(&format!("{dir}/**"))
        .expect("the workspace lists the skills")
        .paths
        .into_iter()
        .map(|path| {
            Path::new(&path)
                .strip_prefix(dir)
                .expect("under skills/")
                .to_owned()
        })
        .collect();
    let embedded: BTreeSet<_> = SKILLS
        .iter()
        .flat_map(|skill| {
            skill
                .files
                .iter()
                .map(|(path, _)| Path::new(skill.name).join(path))
        })
        .collect();
    assert_eq!(embedded, on_disk, "list each file of skills/ in `skills!`");
    for skill in SKILLS {
        let (_, text) = skill
            .files
            .iter()
            .find(|(path, _)| *path == "SKILL.md")
            .expect("a SKILL.md");
        assert!(
            text.starts_with(&format!("---\nname: {}\n", skill.name)),
            "{}'s frontmatter names it",
            skill.name
        );
    }
}

#[test]
fn sync_writes_every_skill_with_its_marker_after_the_frontmatter() {
    let fixture = Fixture::new();
    fixture.add_crate("core", INHERITS).without_skills();
    let files: usize = SKILLS.iter().map(|skill| skill.files.len()).sum();
    let missing = fixture.violations(Rule::SkillsSynced);
    assert_eq!(missing.len(), files, "{missing:#?}");
    assert_eq!(
        missing[0],
        ".agents/skills/cleanup/SKILL.md:1: the `cleanup` skill's file is missing: run `cargo \
         xtask standard skills`, and change the skill in sourceorigin-standard instead \
         (skills-synced)"
    );

    let written = sync_skills(fixture.0.root()).expect("the skills are synced");
    assert_eq!(written.len(), files);
    let standard = fixture.read(".agents/skills/standard/SKILL.md");
    let (frontmatter, body) = standard
        .split_once(&format!("\n\n{MARKER}\n\n"))
        .expect("a marker");
    assert!(frontmatter.starts_with("---\nname: standard\n") && frontmatter.ends_with("\n---"));
    assert!(body.starts_with("# Work with the standard\n"));
    assert_eq!(fixture.violations(Rule::SkillsSynced), Vec::<String>::new());
}

#[test]
fn a_skill_gitattributes_doesnt_mark_generated_fails_naming_its_line_and_sync_appends_it() {
    let fixture = Fixture::new();
    fixture.add_crate("core", INHERITS);
    let attributes = fixture
        .read(".gitattributes")
        .replace(".agents/skills/docs/** linguist-generated\n", "");
    let ours = format!("*.snap linguist-generated\n{attributes}");
    fixture.write(".gitattributes", &ours);
    assert_eq!(
        fixture.violations(Rule::SkillsSynced),
        [
            ".gitattributes:1: `.gitattributes` doesn't mark the `docs` skill's copy \
             `linguist-generated`, so GitHub shows it in diffs: add \
             `.agents/skills/docs/** linguist-generated`, as `cargo xtask standard skills` does \
             (skills-synced)"
        ]
    );

    let marked = format!("{ours}.agents/skills/docs/** linguist-generated\n");
    for _ in 0..2 {
        sync_skills(fixture.0.root()).expect("the skills are synced");
        assert_eq!(fixture.read(".gitattributes"), marked);
    }
    assert_eq!(fixture.violations(Rule::SkillsSynced), Vec::<String>::new());
}

#[test]
fn a_skill_copy_given_a_linguist_generated_value_but_false_is_marked() {
    let fixture = Fixture::new();
    fixture.add_crate("core", INHERITS);
    let attributes = fixture.read(".gitattributes").replace(
        ".agents/skills/docs/** linguist-generated\n",
        ".agents/skills/docs/** linguist-generated=yes\n",
    );
    fixture.write(".gitattributes", &attributes);
    assert_eq!(fixture.violations(Rule::SkillsSynced), Vec::<String>::new());
}

#[test]
fn a_skill_copy_another_gitattributes_unsets_fails_asking_to_remove_it_and_sync_appends_nothing() {
    let fixture = Fixture::new();
    fixture.add_crate("core", INHERITS);
    let attributes = fixture.read(".gitattributes");
    fixture.write(
        ".agents/skills/.gitattributes",
        "docs/** -linguist-generated\n",
    );
    let unset = "a `.gitattributes` unsets `linguist-generated` on the `docs` skill's copy, so \
                 GitHub shows it in diffs: remove the line that does, which \
                 `git check-attr -a .agents/skills/docs/SKILL.md` helps find (skills-synced)";
    assert_eq!(
        fixture.violations(Rule::SkillsSynced),
        [format!(".gitattributes:1: {unset}")]
    );
    sync_skills(fixture.0.root()).expect("the skills are synced");
    assert_eq!(fixture.read(".gitattributes"), attributes);
}

#[test]
fn an_edited_copy_fails_at_its_first_changed_line_and_fix_restores_it_keeping_untracked_files() {
    let fixture = Fixture::new();
    fixture.add_crate("core", INHERITS);
    let edited = fixture.read(".agents/skills/docs/SKILL.md").replacen(
        "# Write the documentation",
        "# Write docs",
        1,
    );
    fixture
        .write(".agents/skills/docs/SKILL.md", &edited)
        .write(".agents/skills/docs/notes.md", "mine\n")
        .write(".gitignore", "*.swp\n")
        .write(".agents/skills/docs/.SKILL.md.swp", "swap\n")
        .write(
            ".agents/skills/old/SKILL.md",
            &format!("---\nname: old\n---\n\n{MARKER}\n"),
        )
        .write(".agents/skills/old/scripts/run.py", "print()\n")
        .write(
            ".agents/skills/repo-dev/SKILL.md",
            "---\nname: repo-dev\n---\n",
        );
    fixture.0.git(&["add", ".agents/skills/old"]);
    let sync = "run `cargo xtask standard skills`, and change the skill in \
                sourceorigin-standard instead (skills-synced)";
    assert_eq!(
        fixture.violations(Rule::SkillsSynced),
        [
            format!(
                ".agents/skills/docs/SKILL.md:12: the `docs` skill's file differs from sourceorigin-standard's copy: {sync}"
            ),
            ".agents/skills/docs/notes.md:1: the `docs` skill doesn't ship this file, and git \
             doesn't track it, so `--fix` leaves it: move it out of the synced skill, or delete \
             it (skills-synced)"
                .to_owned(),
            format!(
                ".agents/skills/old/SKILL.md:1: sourceorigin-standard no longer ships the `old` skill: {sync}"
            ),
            format!(
                ".agents/skills/old/scripts/run.py:1: sourceorigin-standard no longer ships the `old` skill: {sync}"
            ),
        ]
    );

    fixture.fix();
    assert_eq!(fixture.violations(Rule::SkillsSynced).len(), 1);
    let skills = fixture.0.root().join(DIR);
    assert!(!skills.join("old").exists());
    assert!(skills.join("docs/notes.md").exists());
    assert!(skills.join("repo-dev/SKILL.md").exists());
    assert!(skills.join("docs/.SKILL.md.swp").exists());
}

#[test]
fn a_directory_of_the_repositorys_own_named_for_a_skill_is_reported_and_left_alone() {
    let fixture = Fixture::new();
    fixture.add_crate("core", INHERITS);
    std::fs::remove_dir_all(fixture.0.root().join(DIR).join("docs")).expect("the skill is removed");
    fixture
        .write(
            ".agents/skills/docs/SKILL.md",
            "---\nname: docs\n---\n\nOurs.\n",
        )
        .write(".agents/skills/docs/book.md", "ours\n");
    assert_eq!(
        fixture.violations(Rule::SkillsSynced),
        [
            ".agents/skills/docs/SKILL.md:1: `.agents/skills/docs` is this repository's own \
             skill, as its `SKILL.md` doesn't say it is synced, but sourceorigin-standard ships \
             a `docs` skill: rename the directory, or delete it for `cargo xtask standard \
             skills` to write the crate's (skills-synced)"
        ]
    );

    fixture.fix();
    assert_eq!(
        fixture.read(".agents/skills/docs/SKILL.md"),
        "---\nname: docs\n---\n\nOurs.\n"
    );
    assert_eq!(fixture.read(".agents/skills/docs/book.md"), "ours\n");
}

#[test]
fn an_old_synced_copy_under_claude_skills_is_deleted_rather_than_moved_but_untracked_files_stay() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .without_skills()
        .write(
            ".claude/skills/standard/SKILL.md",
            &format!("---\nname: standard\n---\n\n{MARKER}\nOld.\n"),
        )
        .write(
            ".claude/skills/mine/SKILL.md",
            "---\nname: mine\n---\nMine.\n",
        );
    fixture.0.git(&["add", ".claude/skills/standard/SKILL.md"]);
    fixture.write(".claude/skills/standard/my-notes.md", "Mine.\n");
    assert_eq!(
        fixture.claude_skills_fixes(),
        [
            ".claude/skills/mine/SKILL.md: move it to .agents/skills/mine/SKILL.md",
            ".claude/skills/standard/SKILL.md: delete the old copy of the `standard` skill",
        ]
    );
    let skills = fixture.0.root().join(DIR);
    assert!(skills.join("standard/SKILL.md").exists() && skills.join("mine/SKILL.md").exists());
    assert!(
        fixture
            .0
            .root()
            .join(".claude/skills/standard/my-notes.md")
            .exists(),
        "an untracked file is left"
    );
}

#[test]
fn an_old_synced_copy_with_uncommitted_changes_is_reported_and_kept() {
    let fixture = Fixture::new();
    let old = ".claude/skills/standard/SKILL.md";
    fixture.add_crate("core", INHERITS).without_skills().write(
        old,
        &format!("---\nname: standard\n---\n\n{MARKER}\nOld.\n"),
    );
    fixture.0.git(&["add", old]);
    fixture.write(
        old,
        &format!("---\nname: standard\n---\n\n{MARKER}\nEdited.\n"),
    );
    assert_eq!(fixture.claude_skills_fixes(), Vec::<String>::new());
    assert!(
        fixture.0.root().join(old).exists(),
        "the edited copy is kept"
    );
    assert!(
        fixture
            .violations(Rule::AgentFiles)
            .iter()
            .any(|violation| violation.contains("changes git hasn't committed")),
        "it is reported"
    );
}

#[test]
fn origin_honours_nested_attributes_and_ignores_but_keeps_skills_without_a_known_backup() {
    let root = tempfile::tempdir().expect("a scratch workspace");
    let root = root.path();
    std::fs::create_dir(root.join(".origin")).expect("an Origin workspace");
    let local = root.join(DIR).join("cleanup/SKILL.md");
    std::fs::create_dir_all(root.join(DIR).join("cleanup")).expect("a local skill");
    std::fs::write(&local, "my draft").expect("an unsynced draft");
    std::fs::write(
        root.join(".originignore"),
        "notes.md\n/.agents/skills/cleanup/\n/.agents/skills/review-pass/references/\n",
    )
    .expect("a root ignore rule");
    sync_skills(root).expect("sync without git");
    assert_eq!(
        crate::File(&local).required_text().expect("the draft"),
        "my draft"
    );
    let dir = root.join(DIR).join("docs");
    std::fs::write(dir.join(".gitignore"), "!*.md\n*.swp\n").expect("a nested rule");
    std::fs::write(dir.join(".originignore"), "!keep.swp\n").expect("a local override");
    std::fs::write(dir.join("keep.swp"), "mine").expect("a visible file");
    std::fs::write(dir.join(".gitattributes"), "SKILL.md -linguist-generated\n")
        .expect("an override");
    std::fs::write(dir.join("notes.md"), "mine").expect("an extra file");
    std::fs::write(dir.join("notes.swp"), "swap").expect("an ignored file");
    std::fs::write(root.join(".origin/private.rs"), "metadata").expect("metadata");
    let files = Workspace::new(root)
        .inventory("**")
        .expect("the workspace is listed");
    assert!(!files.paths.contains(".origin/private.rs"));
    assert!(!files.paths.contains(".agents/skills/docs/notes.swp"));
    assert!(files.paths.contains(".agents/skills/docs/keep.swp"));
    let checked = crate::rules::skills::Synced::load(&files)
        .expect("read the skills")
        .checked();
    assert!(
        checked
            .findings
            .iter()
            .any(|finding| finding.message.contains("unsets `linguist-generated`"))
    );
    assert!(
        checked
            .findings
            .iter()
            .any(|finding| finding.path.ends_with("notes.md"))
    );
    assert_eq!(
        checked
            .findings
            .iter()
            .filter(|finding| finding.path.starts_with(".agents/skills/review-pass"))
            .map(|finding| finding.path.as_path())
            .collect::<Vec<_>>(),
        [Path::new(
            ".agents/skills/review-pass/references/reviewer.md"
        )]
    );
    assert!(checked.fixes.is_empty());
}
