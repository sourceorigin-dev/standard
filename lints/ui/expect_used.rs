//! `expect_used`'s cases: an `expect` on an `Option` or `Result`, and an
//! `expect_err`, are flagged; one on a write into a `String`, one in a
//! `const` context and one a macro writes are not.

use std::fmt::Write as _;
use std::io::Write as _;

fn flagged(text: &str, mut file: std::fs::File) {
    let _ = text.parse::<u32>().expect("a number");
    let _ = text.chars().next().expect("not empty");
    let _ = text.parse::<u32>().expect_err("not a number");
    writeln!(file, "{text}").expect("the file takes the line");
}

macro_rules! number {
    ($text:expr) => {
        $text.parse::<u32>().expect("a number")
    };
}

fn not_flagged(text: &str, mut buffer: String) -> String {
    let _ = number!(text);
    let mut line = String::new();
    write!(line, "{text}").expect("a `String` takes any write");
    writeln!(&mut line, "{text}").expect("a `String` takes any write");
    let line_ref = &mut line;
    writeln!(line_ref, "{text}").expect("a `String` takes any write");
    buffer.write_str(text).expect("a `String` takes any write");
    let _ = text.parse::<u32>().unwrap_or_default();
    buffer.push_str(&line);
    buffer
}

const EIGHT: std::num::NonZeroU32 = std::num::NonZeroU32::new(8).expect("8 isn't zero");

fn expected(text: &str) {
    #[expect(expect_used, reason = "the case an exception covers")]
    let _ = text.parse::<u32>().expect("a number");
}

fn main() {
    flagged("1", std::fs::File::open("/dev/null").unwrap());
    not_flagged("1", String::new());
    expected("1");
    let _ = EIGHT;
}
