//! `runtime_checked_constant`'s cases: an `expect` or `unwrap` on a
//! constructor or `parse` of constants that is a `const fn` or the crate's
//! own is flagged; one of a value known only at runtime, one in a `const`
//! context, one of a constructor that is neither, and other fallible calls
//! are not. A `Result`'s help says to `match` in a `const`, as `HTTP` does.
#![warn(runtime_checked_constant)]

use std::net::{Ipv4Addr, SocketAddr};
use std::num::NonZeroU32;
use std::str::FromStr;

const NAME: &str = "web";

/// A name checked when built, like an identifier type.
struct Name(String);

impl Name {
    fn new(name: &str) -> Option<Self> {
        (!name.is_empty()).then(|| Self(name.to_owned()))
    }

    fn parse_lowercase(name: &str) -> Result<Self, String> {
        Self::new(&name.to_lowercase()).ok_or_else(|| name.to_owned())
    }

    fn open(path: &str) -> std::io::Result<Self> {
        std::fs::read_to_string(path).map(Self)
    }

    fn placeholder() -> Option<Self> {
        Self::new("placeholder")
    }
}

/// A port checked when built, by a `const fn`.
struct Port(u16);

impl Port {
    const fn new(port: u16) -> Result<Self, u16> {
        if port == 0 { Err(port) } else { Ok(Self(port)) }
    }
}

impl FromStr for Name {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        Self::new(name).ok_or_else(|| name.to_owned())
    }
}

impl TryFrom<&str> for Name {
    type Error = String;

    fn try_from(name: &str) -> Result<Self, String> {
        name.parse()
    }
}

fn flagged() {
    let _ = Name::new("web").expect("`web` is a valid name");
    let _ = Name::new(NAME).unwrap();
    let _ = Name::parse_lowercase("Web").expect("valid by construction");
    let _ = NonZeroU32::new(8).expect("8 isn't zero");
    let _ = Port::new(80).expect("80 isn't zero");
    let _ = Name::from_str("web").unwrap();
    let _ = "web".parse::<Name>().expect("valid constant");
    let _ = Name::try_from("web").unwrap();
    let _: Name = "web".try_into().unwrap();
    let _ = env!("CARGO_PKG_NAME").parse::<Name>().unwrap();
}

fn not_flagged(input: &str) {
    let _ = Name::new(input).expect("checked by the caller");
    let _ = input.parse::<u32>().unwrap();
    let _ = Name::open("name.txt").expect("the file exists");
    let _ = Name::placeholder().expect("a placeholder is a valid name");
    let _ = Name::new("web").unwrap_or_else(|| Name(String::new()));
    let _ = const { NonZeroU32::new(8).unwrap() };
    let _ = Ipv4Addr::from_str("127.0.0.1").unwrap();
    let _ = "127.0.0.1:80".parse::<SocketAddr>().unwrap();
    let _ = u8::try_from(200_u32).unwrap();
}

const EIGHT: NonZeroU32 = NonZeroU32::new(8).unwrap();

const HTTP: Port = match Port::new(80) {
    Ok(port) => port,
    Err(_) => panic!("80 isn't zero"),
};

fn expected() {
    #[expect(runtime_checked_constant, reason = "the case an exception covers")]
    let _ = Name::new("web").unwrap();
}

fn main() {
    flagged();
    not_flagged("web");
    expected();
    let _ = EIGHT;
    let _ = HTTP;
}
