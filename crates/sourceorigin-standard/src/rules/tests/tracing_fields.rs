use super::{Fixture, INHERITS};
use crate::rules::Rule;

/// The violation of an `#[instrument]` at `line` of `crates/core/src/lib.rs`
/// without `skip_all`.
fn records_arguments(line: usize) -> String {
    format!(
        "crates/core/src/lib.rs:{line}: `#[instrument]` records each argument it doesn't skip, \
         which can hold a secret its name doesn't show: use `skip_all` (in place of any \
         `skip(…)`), and record what the span needs in `fields(…)` (tracing-fields)"
    )
}

/// Events, spans and `#[instrument]` functions, recording denied fields on
/// lines 2, 3, 6 to 10, 14 and 22 (through a `use tracing as trace;` alias),
/// and arguments on lines 12 and 14.
const LIB: &str = r#"fn serve(token: &str, request: &Request) {
    tracing::info!(token = %token, "signed in");
    info!(?request.path, "request");
    tracing::debug!("token {}", token);
    let _span = info_span!("handle", user = %request.user);
    warn!(target: "audit", %token);
    let _span = info_span!("handle", token = %token);
    let _span = span!(Level::INFO, "handle", token = 1);
    info!("user_agent" = %agent, token = 1);
    let _span = info_span!("db", db.query.text = sql, url.query = query);
}
#[instrument]
fn sign_in(token: &str, user: &str) {}
#[instrument(skip(token), fields(path = %request.path))]
fn sign_out(token: &str, request: &Request) {}
#[instrument(skip_all)]
fn quiet(token: &str) {}
#[test]
fn logs() {
    info!(token = 1);
}
#[trace::instrument(skip_all, fields(token = %token))]
fn aliased(token: &str) {}
"#;

#[test]
fn events_spans_and_instrumented_functions_record_no_denied_field() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write("crates/core/src/lib.rs", LIB)
        .write(
            "standard.toml",
            "denied-fields = [\"token\", \"path\", \"user_agent\", \"url.query\"]\n",
        );
    let message = |line: usize, what: &str, field: &str, denied: &str| {
        format!(
            "crates/core/src/lib.rs:{line}: {what} `{field}`, and telemetry never holds a \
             `{denied}` (`denied-fields` in standard.toml): leave it out \
             (tracing-fields)"
        )
    };
    assert_eq!(
        fixture.violations(Rule::TracingFields),
        [
            message(2, "`info!` records the field", "token", "token"),
            message(3, "`info!` records the field", "request.path", "path"),
            message(6, "`warn!` records the field", "token", "token"),
            message(7, "`info_span!` records the field", "token", "token"),
            message(8, "`span!` records the field", "token", "token"),
            message(9, "`info!` records the field", "user_agent", "user_agent"),
            message(9, "`info!` records the field", "token", "token"),
            message(
                10,
                "`info_span!` records the field",
                "url.query",
                "url.query"
            ),
            records_arguments(12),
            message(14, "`#[instrument]` records the field", "path", "path"),
            records_arguments(14),
            message(22, "`#[instrument]` records the field", "token", "token"),
        ]
    );

    fixture.write("standard.toml", "");
    assert_eq!(
        fixture.violations(Rule::TracingFields),
        [records_arguments(12), records_arguments(14)]
    );
}

#[test]
fn each_instrument_outside_tests_needs_skip_all_whatever_its_path() {
    let fixture = Fixture::new();
    fixture.add_crate("core", INHERITS).write(
        "crates/core/src/lib.rs",
        "#[instrument]\nfn pair((token, id): (&str, u8)) {}\n\
         #[tracing::instrument(skip_all, fields(id))]\nfn single(id: u8) {}\n\
         fn logs(token: &str) {\n    log::info!(token = token);\n}\n\
         #[tracing::instrument(skip_all)]\n#[instrument]\nfn stacked(id: u8) {}\n\
         #[trace::instrument]\nfn aliased(token: &str) {}\n\
         #[cfg(test)]\nmod tests {\n    #[instrument]\n    fn recorded(token: &str) {}\n}\n\
         #[tracing_attributes::instrument]\nfn canonical(id: u8) {}\n\
         #[cfg_attr(feature = \"spans\", tracing::instrument)]\nfn conditional(id: u8) {}\n\
         #[cfg_attr(feature = \"spans\", tracing::instrument(skip_all))]\nfn skipped(id: u8) {}\n\
         #[cfg_attr(test, tracing::instrument)]\nfn tested(token: &str) {}\n\
         #[cfg_attr(all(test, unix), tracing::instrument)]\nfn tested_on_unix(token: &str) {}\n",
    );
    assert_eq!(
        fixture.violations(Rule::TracingFields),
        [
            records_arguments(1),
            records_arguments(9),
            records_arguments(11),
            records_arguments(18),
            records_arguments(20)
        ]
    );
}
