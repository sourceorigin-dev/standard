//! `string_literal_logic`'s cases in test-support code, built with the
//! `fake`, `testing` and `latest-api` features: code a `#[cfg]` naming `test`
//! or a test feature compiles in is not flagged; code another feature
//! also compiles in, and the crate's other code, still is.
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

#[cfg(any(test, feature = "latest-api"))]
mod latest {
    fn marker(text: &str) -> bool {
        text == "fail"
    }
}

fn production(text: &str) -> bool {
    text == "fail"
}

fn main() {}
