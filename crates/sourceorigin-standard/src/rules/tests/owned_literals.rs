use super::{Fixture, INHERITS};
use crate::rules::Rule;

/// Three enums: one serde names, one a macro declares, one with no value
/// holding a `_`, and an `as_str` that spells values in their module.
const CODES: &str = r#"#[derive(Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum ErrorCode {
    /// Sent as `"not_found"`.
    NotFound,
    #[serde(rename = "TOO_MANY")]
    TooMany { limit: u32 },
    Gone,
}

string_enum! {
    pub enum EventKind {
        /// Sent as "event_started".
        Started => "event_started",
        Log => "log",
    }
}

pub enum Plain {
    One,
}

impl ErrorCode {
    fn as_str(&self) -> &str {
        match self {
            Self::NotFound => "not_found",
            _ => "TOO_MANY",
        }
    }
}
"#;

/// Literals on lines 2 to 5 spell values; the rest don't, or are
/// attributes, doc comments, tests or an enum a macro declares.
const USES: &str = r#"fn uses() {
    let _ = "not_found";
    let _ = format!("{}", "TOO_MANY");
    let _ = query("SELECT 1 FROM events WHERE kind = 'event_started'");
    let _ = json!({ "code": "not_found" });
    let _ = "log";
    let _ = "gone";
}
/// Returns "not_found".
#[expect(dead_code, reason = "not_found")]
fn documented() {}
#[cfg(test)]
mod tests {
    const C: &str = "not_found";
}
other_enum! {
    enum Copy {
        Started => "event_started",
    }
}
fn known(code: &str) -> bool {
    match code {
        #[cfg(test)]
        "not_found" => true,
        _ => false,
    }
}
#[cfg(test)]
lazy_static! { static ref X: &str = "not_found"; }
fn logged() {
    #[cfg(test)]
    tracing::info!(code = "not_found"; "seen");
}
"#;

#[test]
fn code_outside_tests_names_the_listed_enums_variants() {
    let fixture = Fixture::new();
    fixture
        .add_crate("api", INHERITS)
        .write("crates/api/src/lib.rs", "pub mod codes;\nmod uses;\n")
        .write("crates/api/src/codes.rs", CODES)
        .write("crates/api/src/uses.rs", USES)
        .write(
            "standard.toml",
            "owned-literals = [\n    \"api::codes::ErrorCode\",\n    \"api::codes::EventKind\",\n    \
             \"api::uses::Missing\",\n    \"api::Gone\",\n    \"api::codes::Plain\",\n]\n",
        );
    assert_eq!(
        fixture.violations(Rule::OwnedLiterals),
        [
            "crates/api/src/uses.rs:2: \"not_found\" is the value of `ErrorCode::NotFound`, \
             which `owned-literals` in standard.toml lists: name the variant instead, and bind \
             it as a parameter in SQL (owned-literals)",
            "crates/api/src/uses.rs:3: \"TOO_MANY\" is the value of `ErrorCode::TooMany`, \
             which `owned-literals` in standard.toml lists: name the variant instead, and bind \
             it as a parameter in SQL (owned-literals)",
            "crates/api/src/uses.rs:4: \"event_started\" is the value of \
             `EventKind::Started`, which `owned-literals` in standard.toml lists: name the \
             variant instead, and bind it as a parameter in SQL (owned-literals)",
            "crates/api/src/uses.rs:5: \"not_found\" is the value of `ErrorCode::NotFound`, \
             which `owned-literals` in standard.toml lists: name the variant instead, and bind \
             it as a parameter in SQL (owned-literals)",
            "standard.toml:4: `api::uses::Missing` is in `owned-literals`, but module \
             `api::uses` declares no enum `Missing`: name the enum by the module that declares \
             it (owned-literals)",
            "standard.toml:5: `api::Gone` is in `owned-literals`, but module `api` declares no \
             enum `Gone`: name the enum by the module that declares it (owned-literals)",
            "standard.toml:6: `api::codes::Plain` is in `owned-literals`, but none of its \
             values holds a `_`, which the rule reads: remove it (owned-literals)",
        ]
    );
}
