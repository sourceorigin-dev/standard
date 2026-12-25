//! What a draft of release notes leaves for a person to check.

use std::error::Error;

use super::Notes;
use super::summary::Summary;

/// The ways a draft falls short of what the model should have written.
#[derive(Default)]
pub(in crate::release) struct Gaps(Vec<String>);

impl Gaps {
    /// What only the warning of notes with gaps has.
    pub(in crate::release) const MARKER: &'static str = "<!-- unfinished -->";

    /// Adds `gap`, and prints it as a warning with `error` and its sources.
    pub(super) fn add(&mut self, gap: &str, error: Option<&(dyn Error + 'static)>) {
        Notes::warn(gap, error);
        self.0.push(gap.to_owned());
    }

    /// `notes`, under an alert that lists the gaps when there are any.
    pub(super) fn mark(&self, notes: &str) -> String {
        if self.0.is_empty() {
            return notes.to_owned();
        }
        let gaps: Vec<_> = self.0.iter().map(|gap| Summary::escape(gap)).collect();
        format!(
            "> [!WARNING]\n> Fix these by hand, then delete this warning, or delete this draft release and run the release again. {} The log of the run that drafted them has the details.\n>\n> - {}\n\n{notes}",
            Self::MARKER,
            gaps.join("\n> - ")
        )
    }
}
