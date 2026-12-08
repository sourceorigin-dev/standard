use super::{Fixture, INHERITS};
use crate::rules::Rule;

#[test]
fn a_test_sleeps_only_under_a_wall_clock_comment_or_on_a_paused_clock() {
    let fixture = Fixture::new();
    fixture.add_crate("core", INHERITS).write(
        "crates/core/src/lib.rs",
        "fn backoff() {\n    std::thread::sleep(PAUSE);\n}\n\n\
         #[cfg(test)]\nmod tests {\n    #[test]\n    fn drops() {\n        \
         std::thread::sleep(PAUSE);\n        \
         // wall-clock: the worker signals nothing when it parks.\n        \
         #[expect(clippy::let_underscore_untyped, reason = \"r\")]\n        \
         let _ = std::thread::sleep(PAUSE);\n    }\n\n    \
         #[tokio::test(start_paused = true)]\n    async fn expires() {\n        \
         tokio::time::sleep(TTL).await;\n    }\n\n    \
         #[tokio::test]\n    async fn polls() {\n        loop {\n            \
         tokio::time::sleep_until(next).await;\n        }\n    }\n}\n",
    );
    assert_eq!(
        fixture.violations(Rule::TestSleeps),
        [
            "crates/core/src/lib.rs:9: the test waits on the clock with `sleep`: await the \
             channel, notification or state change that shows what it waits for, or, when \
             nothing signals it, say why in a `// wall-clock: <why>` comment above the \
             statement (test-sleeps)",
            "crates/core/src/lib.rs:23: the test waits on the clock with `sleep_until`: await \
             the channel, notification or state change that shows what it waits for, or, when \
             nothing signals it, say why in a `// wall-clock: <why>` comment above the \
             statement (test-sleeps)",
        ]
    );
}
