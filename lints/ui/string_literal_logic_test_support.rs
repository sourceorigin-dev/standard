//! `string_literal_logic`'s cases in test-support code, built with the
//! `fake`, `testing` and `metrics` features: code a `#[cfg]` naming `test`
//! or a test feature compiles in is not flagged; code of another feature,
//! and the crate's other code, still is.
#![allow(unexpected_cfgs, reason = "the features are set with `--cfg`")]

#[cfg(feature = "fake")]
mod fake {
    fn reference(image: &str) -> bool {
        image.contains("@sha256:")
    }
}

#[cfg(any(test, feature = "testing"))]
mod testing {
    fn marker(text: &str) -> bool {
        text == "fail"
    }
}

#[cfg(feature = "metrics")]
mod metrics {
    fn marker(text: &str) -> bool {
        text == "fail"
    }
}

fn production(text: &str) -> bool {
    text == "fail"
}

fn main() {}
