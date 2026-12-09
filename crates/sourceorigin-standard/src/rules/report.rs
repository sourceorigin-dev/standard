//! `report`: what the monthly cleanup pass reads of a repository, as JSON.

use std::collections::BTreeMap;

use serde::Serialize;

use super::comments::{EXTERNAL, INVARIANT, WALL_CLOCK};
use super::level::Level;
use super::workspace_lints::LintLevel;
use super::{Repository, Rule, Violation};

/// What `cargo xtask standard report` prints: each rule's violations and
/// deviation, the `#[expect]`s and marked comments the `budget` rule counts,
/// and the lints `[workspace.lints]` allows.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct Report {
    /// Each rule, by name.
    pub rules: BTreeMap<&'static str, RuleReport>,
    /// Each lint an `#[expect]` names in the files the `budget` rule counts,
    /// with each reason they give and how many give it: the empty string for
    /// none.
    pub expects: BTreeMap<String, BTreeMap<String, usize>>,
    /// How many `// INVARIANT:` lines the files the `budget` rule counts hold.
    pub invariants: usize,
    /// How many `// wall-clock:` lines the files the `budget` rule counts hold.
    pub wall_clocks: usize,
    /// How many `// EXTERNAL:` lines the files the `budget` rule counts hold.
    pub externals: usize,
    /// The lints `[workspace.lints]` allows, such as
    /// `clippy::module_name_repetitions`, but those the standard turns off.
    pub workspace_allows: Vec<String>,
}

/// One rule in a [`Report`].
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct RuleReport {
    /// Where the repository breaks it, deviation or not.
    pub violations: Vec<Violation>,
    /// The reason `standard.toml` gives for departing from it, if it does.
    pub deviation: Option<String>,
}

impl Report {
    /// The report as pretty-printed JSON.
    ///
    /// # Errors
    ///
    /// When `serde_json` fails, which a report's maps of strings and
    /// numbers don't make it do.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

impl Report {
    /// The report of a repository whose workspace `cargo metadata` can't
    /// read: no rule but `config-syntax` ran, and it found `violation`.
    pub(super) fn unreadable(violation: Violation) -> Self {
        let mut rules: BTreeMap<&'static str, RuleReport> = Rule::ALL
            .iter()
            .map(|rule| {
                (
                    rule.name(),
                    RuleReport {
                        violations: Vec::new(),
                        deviation: None,
                    },
                )
            })
            .collect();
        if let Some(report) = rules.get_mut(violation.rule.name()) {
            report.violations.push(violation);
        }
        Self {
            rules,
            expects: BTreeMap::new(),
            invariants: 0,
            wall_clocks: 0,
            externals: 0,
            workspace_allows: Vec::new(),
        }
    }
}

impl Repository {
    /// The report of every rule and exception.
    pub(super) fn report(&self) -> Report {
        let rules = Rule::ALL
            .iter()
            .map(|&rule| {
                let violations = rule
                    .check(self)
                    .findings
                    .into_iter()
                    .map(|finding| finding.of(rule))
                    .collect();
                let deviation = self
                    .config
                    .deviation(rule)
                    .map(|deviation| deviation.reason.clone());
                (
                    rule.name(),
                    RuleReport {
                        violations,
                        deviation,
                    },
                )
            })
            .collect();
        let sources = || self.budgeted_sources().map(|(_, source)| source);
        let mut expects: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
        for lint in sources().flat_map(|source| &source.lints) {
            if lint.level == Level::Expect {
                let reason = lint.reason.clone().unwrap_or_default();
                for name in &lint.lints {
                    *expects
                        .entry(name.clone())
                        .or_default()
                        .entry(reason.clone())
                        .or_default() += 1;
                }
            }
        }
        let marked = |marker| {
            sources()
                .flat_map(|source| &source.comments)
                .map(|comment| comment.lines_marked(marker))
                .sum()
        };
        let workspace_allows = self
            .workspace
            .lint_levels
            .iter()
            .filter(|lint| lint.allowed())
            .map(LintLevel::lint)
            .collect();
        Report {
            rules,
            expects,
            invariants: marked(INVARIANT),
            wall_clocks: marked(WALL_CLOCK),
            externals: marked(EXTERNAL),
            workspace_allows,
        }
    }
}
