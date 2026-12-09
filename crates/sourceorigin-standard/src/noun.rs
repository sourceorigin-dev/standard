//! A noun a message counts, such as "1 lint" or "2 lints".

/// A noun in the singular and the plural.
pub(crate) struct Noun {
    /// Its singular, such as "lint set to `allow`".
    pub(crate) one: &'static str,
    /// Its plural, such as "lints set to `allow`".
    pub(crate) many: &'static str,
}

impl Noun {
    /// `count` of it, such as "1 lint" or "2 lints".
    pub(crate) fn count(&self, count: usize) -> String {
        let noun = if count == 1 { self.one } else { self.many };
        format!("{count} {noun}")
    }
}
