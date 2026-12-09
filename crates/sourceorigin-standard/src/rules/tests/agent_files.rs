use super::{Fixture, INHERITS};
use crate::rules::Rule;
use crate::rules::skills::MARKER;

/// A skill's file, its frontmatter naming it `name`.
fn skill(name: &str) -> String {
    format!("---\nname: {name}\ndescription: Does a thing.\n---\n\n# Steps\n")
}

#[test]
fn agents_read_agents_md_and_skills_under_agents() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write("crates/core/CLAUDE.md", "@AGENTS.md\n")
        .write(".agents/skills/review/SKILL.md", &skill("review"))
        .write(".agents/skills/deploy/SKILL.md", &skill("ship"))
        .write(".claude/skills/debug/SKILL.md", &skill("debug"));
    assert_eq!(
        fixture.violations(Rule::AgentFiles),
        [
            ".agents/skills/deploy/SKILL.md:1: the skill's frontmatter names it `ship`: start \
             the file with `---`, `name: deploy`, `---` (agent-files)",
            ".claude/skills:1: .claude/skills isn't a symlink to `../.agents/skills`: make it \
             one, with `ln -s ../.agents/skills .claude/skills` (agent-files)",
            ".claude/skills/debug/SKILL.md:1: a skill under .claude/skills: move it to \
             .agents/skills (agent-files)",
            "AGENTS.md:1: no AGENTS.md: write the agents' instructions there (agent-files)",
            "crates/core/CLAUDE.md:1: a CLAUDE.md: move what it says to AGENTS.md, which Claude \
             Code reads too, and delete it (agent-files)",
        ]
    );
}

#[cfg(unix)]
#[test]
fn claude_code_reads_the_skills_through_a_symlink() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write("AGENTS.md", "# Repository\n")
        .write(".agents/skills/review/SKILL.md", &skill("review"));
    let claude = fixture.0.root().join(".claude");
    std::fs::create_dir(&claude).expect("the directory is created");
    std::os::unix::fs::symlink("../.agents/skills", claude.join("skills"))
        .expect("the symlink is created");
    assert_eq!(fixture.violations(Rule::AgentFiles), Vec::<String>::new());
}

#[test]
fn fix_moves_skills_into_agents_and_deletes_a_bare_import() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write("AGENTS.md", "# Repository\n")
        .write("CLAUDE.md", "@AGENTS.md\n")
        .write("crates/core/CLAUDE.md", "Use the core types.\n")
        .write(".claude/skills/debug/SKILL.md", &skill("debug"))
        .fix_rule(Rule::AgentFiles);
    let root = fixture.0.root();
    assert!(!root.join("CLAUDE.md").exists());
    assert!(root.join("crates/core/CLAUDE.md").exists());
    assert!(root.join(".agents/skills/debug/SKILL.md").exists());
    assert!(!root.join(".claude").exists());
}

#[test]
fn a_synced_claude_skill_that_isnt_utf8_is_reported_rather_than_taken_for_the_repositorys_own() {
    let fixture = Fixture::new();
    let skill = ".claude/skills/standard";
    let path = format!("{skill}/SKILL.md");
    fixture
        .add_crate("core", INHERITS)
        .write(&path, "")
        .write(&format!("{skill}/references/rules.md"), "# Rules\n");
    let synced = format!("---\nname: standard\n---\n\n{MARKER}\n");
    std::fs::write(
        fixture.0.root().join(&path),
        [synced.as_bytes(), b"caf\xe9\n"].concat(),
    )
    .expect("the file is written");
    let of = |rule| -> Vec<String> {
        fixture
            .violations(rule)
            .into_iter()
            .filter(|violation| violation.starts_with(skill))
            .collect()
    };
    assert_eq!(
        of(Rule::ConfigSyntax),
        [format!(
            "{path}:6: it isn't UTF-8 text: fix it so the rules can read it (config-syntax)"
        )]
    );
    assert_eq!(of(Rule::AgentFiles), Vec::<String>::new());
}

#[cfg(unix)]
#[test]
fn a_tracked_skill_deleted_from_disk_is_not_reported() {
    let fixture = Fixture::new();
    let deleted = ".claude/skills/debug/SKILL.md";
    fixture
        .add_crate("core", INHERITS)
        .write("AGENTS.md", "# Repository\n")
        .write(deleted, &skill("debug"));
    fixture.0.git(&["add", deleted]);
    let skills = fixture.0.root().join(".claude/skills");
    std::fs::remove_dir_all(&skills).expect("the skill is deleted");
    std::os::unix::fs::symlink("../.agents/skills", skills).expect("the symlink is created");
    assert_eq!(fixture.violations(Rule::AgentFiles), Vec::<String>::new());
}
