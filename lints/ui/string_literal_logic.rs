//! `string_literal_logic`'s cases: logic on string literals is flagged;
//! parsing, validating, display, serde, test and test-support code is not,
//! unless it parses one name into an enum, nor are values from outside the
//! crate: URLs, HTTP headers, the environment, command output and a
//! dependency's structs.

use std::fmt;
use std::str::FromStr;

use http::header::{ACCEPT, HeaderMap, HeaderName, HeaderValue, ToStrError};
use serde::de::{self, Deserializer, Visitor};
use url::Url;

enum Mode {
    Fast,
    Slow,
}

fn equals(mode: &str) -> bool {
    mode == "fast"
}

fn not_equals(mode: String) -> bool {
    "slow" != mode
}

fn matched(mode: &str) -> u8 {
    match mode {
        "fast" => 0,
        "slow" | "slower" => 1,
        _ => 2,
    }
}

fn prefixed(path: &str) -> bool {
    path.starts_with("/api") || path.to_owned().ends_with(".json")
}

const FAST: &str = "fast";
static SLOW: &str = "slow";

fn constants(mode: &str) -> bool {
    mode == FAST || SLOW != mode
}

fn constant_pattern(mode: &str) -> u8 {
    match mode {
        FAST => 0,
        _ => 1,
    }
}

fn optional(mode: Option<&str>) -> bool {
    mode == Some("fast")
}

fn split(header: &str) -> Option<&str> {
    header
        .strip_prefix("Bearer ")
        .or_else(|| header.split_once(": ").map(|(_, value)| value))
}

fn empty(mode: &str) -> bool {
    mode == ""
}

fn chars(mode: &str) -> bool {
    mode.starts_with('/')
}

fn from_macro(mode: &str) -> bool {
    matches!(mode, "fast")
}

macro_rules! names {
    ($($variant:ident => $name:literal),+) => {
        fn mode_named(name: &str) -> Option<Mode> {
            match name {
                $($name => Some(Mode::$variant),)+
                _ => None,
            }
        }
    };
}

names!(Fast => "fast", Slow => "slow");

impl FromStr for Mode {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "fast" => Ok(Self::Fast),
            "slow" => Ok(Self::Slow),
            other => Err(format!("unknown mode {other}")),
        }
    }
}

impl From<&str> for Mode {
    fn from(text: &str) -> Self {
        match text {
            "fast" => Self::Fast,
            "slow" => Self::Slow,
            _ => Self::Fast,
        }
    }
}

impl Mode {
    fn named(name: &str) -> Option<Self> {
        if name == "fast" {
            Some(Self::Fast)
        } else if name == "slow" {
            Some(Self::Slow)
        } else {
            None
        }
    }

    fn is_fast_name(name: &str) -> bool {
        name == "fast"
    }
}

impl TryFrom<&String> for Mode {
    type Error = String;

    fn try_from(text: &String) -> Result<Self, Self::Error> {
        if text.eq_ignore_ascii_case("fast") {
            Ok(Self::Fast)
        } else if text.eq_ignore_ascii_case("slow") {
            Ok(Self::Slow)
        } else {
            text.parse()
        }
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Fast => "fast",
            Self::Slow => "slow",
        };
        if name == "fast" {
            f.write_str("FAST")
        } else {
            f.write_str(name)
        }
    }
}

struct ModeVisitor;

impl Visitor<'_> for ModeVisitor {
    type Value = Mode;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a mode")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Mode, E> {
        if text == "fast" {
            Ok(Mode::Fast)
        } else {
            Ok(Mode::Slow)
        }
    }
}

fn deserialize_mode<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Mode, D::Error> {
    let fast = deserializer.deserialize_str(ModeVisitor)?;
    Ok(fast)
}

#[cfg(test)]
mod tests {
    fn in_test(mode: &str) -> bool {
        mode == "fast"
    }
}

#[expect(string_literal_logic, reason = "the case an exception covers")]
fn expected(mode: &str) -> bool {
    mode == "fast"
}

fn valid_name(name: &str) -> bool {
    !name.starts_with("-")
}

fn is_valid_mode(mode: &str) -> bool {
    mode == "fast" || mode == "slow"
}

fn invalid(mode: &str) -> bool {
    mode == "slow"
}

impl Mode {
    fn parse_all<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<Self> {
        names
            .into_iter()
            .map(|name| {
                if name == "fast" {
                    Self::Fast
                } else if name == "slow" {
                    Self::Slow
                } else {
                    Self::Fast
                }
            })
            .collect()
    }

    fn parse_line(line: &str) -> Result<Option<Self>, String> {
        match line {
            "" => Ok(None),
            "fast" => Ok(Some(Self::Fast)),
            "slow" => Ok(Some(Self::Slow)),
            other => Err(format!("unknown mode {other}")),
        }
    }

    fn from_str_lossy(text: &str) -> Self {
        if text.starts_with("fast") {
            Self::Fast
        } else if text.starts_with("slow") {
            Self::Slow
        } else {
            Self::Fast
        }
    }
}

fn secure(url: &Url) -> bool {
    url.scheme() == "https" && url.path() != "/" && url.host_str() != Some("localhost")
}

fn web(url: &Url) -> bool {
    match url.scheme() {
        "http" | "https" => true,
        _ => false,
    }
}

fn wants_html(headers: &HeaderMap) -> bool {
    headers
        .get(ACCEPT)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.contains("text/html"))
}

fn navigates(headers: &HeaderMap) -> bool {
    headers
        .get("sec-fetch-mode")
        .is_some_and(|mode| mode == "navigate")
}

fn no_store(cache_control: &HeaderValue) -> Result<bool, ToStrError> {
    let directives = cache_control.to_str()?;
    Ok(directives
        .split(',')
        .any(|directive| directive.trim() == "no-store"))
}

fn is_accept(name: &HeaderName) -> bool {
    name == "accept"
}

fn same_scheme(url: &Url, scheme: &str) -> bool {
    url.scheme() == scheme && scheme == "https"
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--fast") {
        let _ = Mode::Fast;
    }
}

fn unrelated_tuple_field(mode: &str, url: &Url) -> bool {
    match (mode, url) {
        ("fast", _) => true,
        _ => false,
    }
}

fn unrelated_success_value(mode: Result<&str, http::Error>) -> bool {
    mode.unwrap() == "fast"
}

fn host_from_match(url: &Url) -> bool {
    match url.host_str() {
        Some(host) => host == "localhost",
        None => false,
    }
}

fn host_from_let(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    host == "localhost"
}

fn header_from_let_else(value: &HeaderValue) -> bool {
    let Ok(directives) = value.to_str() else {
        return false;
    };
    directives.contains("no-store")
}

fn header_from_if_let(headers: &HeaderMap) -> bool {
    if let Some(Ok(accept)) = headers.get(ACCEPT).map(HeaderValue::to_str) {
        accept.contains("text/html")
    } else {
        false
    }
}

fn header_from_for(value: &HeaderValue) -> Result<bool, ToStrError> {
    for directive in value.to_str()?.split(',') {
        if directive.trim() == "no-store" {
            return Ok(true);
        }
    }
    Ok(false)
}

fn request_body(request: &http::Request<String>) -> bool {
    request.body() == "paid"
}

fn endpoint_names(endpoints: &std::collections::HashMap<String, Url>) -> bool {
    endpoints.keys().any(|name| name == "admin")
}

fn from_stream(mode: &str) -> bool {
    mode == "fast"
}

fn api_route(uri: &http::Uri) -> bool {
    uri.path() == "/api" && uri.scheme_str() == Some("https")
}

fn header_from_closure(headers: &HeaderMap) -> bool {
    let text = |name| headers.get(name).and_then(|value| value.to_str().ok());
    text("sec-fetch-mode").is_some_and(|mode| mode == "navigate")
}

fn header_from_call(value: &HeaderValue) -> bool {
    String::from_utf8_lossy(value.as_bytes()) == "no-store"
}

fn url_parts(url: &Url) -> bool {
    match (url.scheme(), url.host_str()) {
        ("https", Some("localhost")) => true,
        _ => false,
    }
}

fn mode_beside_url<'a>(mode: &'a str, _url: &Url) -> &'a str {
    mode
}

fn unrelated_argument(url: &Url, mode: &str) -> bool {
    mode_beside_url(mode, url) == "fast"
}

fn error_branch(value: Result<HeaderValue, &str>) -> bool {
    match value {
        Ok(_) => false,
        Err(error) => error == "fast",
    }
}

fn header_from_block_closure(headers: &HeaderMap) -> bool {
    let text = |name| {
        let value = headers.get(name);
        value.and_then(|value| value.to_str().ok())
    };
    text("sec-fetch-mode").is_some_and(|mode| mode == "navigate")
}

fn url_from_block(url: &Url) -> bool {
    let scheme = { url.scheme() };
    scheme == "https"
}

struct Sessions;

impl Sessions {
    fn role_of(&self, _token: &HeaderValue) -> &'static str {
        "user"
    }
}

fn role_through_map(headers: &HeaderMap, sessions: &Sessions) -> bool {
    headers
        .get("authorization")
        .map(|token| sessions.role_of(token))
        == Some("admin")
}

fn role_of(_sessions: &Sessions, _url: &Url) -> &'static str {
    "user"
}

fn role_through_call(sessions: &Sessions, url: &Url) -> bool {
    role_of(sessions, url) == "admin"
}

fn segment_by_index(url: &Url) -> bool {
    let segments: Vec<&str> = url.path_segments().into_iter().flatten().collect();
    segments[0] == "api"
}

fn segments_by_slice(uri: &http::Uri) -> u8 {
    let segments: Vec<&str> = uri.path().split('/').collect();
    match segments[..] {
        ["", "api", _] => 0,
        _ => 1,
    }
}

fn host_from_match_initialiser(url: &Url) -> bool {
    let host = match url.host_str() {
        Some(host) => host,
        None => return false,
    };
    host == "localhost"
}

fn segments_iterator(url: &Url) -> bool {
    let Some(mut segments) = url.path_segments() else {
        return false;
    };
    segments.next() == Some("api")
}

fn reassigned_directive(value: &HeaderValue) -> bool {
    let mut directive = value.to_str().unwrap_or_default();
    directive = directive.trim();
    directive == "no-store"
}

fn method_and_path(request: &http::Request<()>) -> u16 {
    match (request.method(), request.uri().path()) {
        (&http::Method::GET, "/health") => 200,
        _ => 404,
    }
}

fn url_tuple_field(url: &Url) -> bool {
    let parts = (url.scheme(), url.host_str());
    parts.0 == "https"
}

fn authority_host(authority: &http::uri::Authority) -> bool {
    authority.host() == "localhost"
}

fn role_from_token(_token: &HeaderValue) -> &'static str {
    "user"
}

fn role_through_function(headers: &HeaderMap) -> bool {
    headers.get("authorization").map(role_from_token) == Some("admin")
}

fn role_through_bound_closure(headers: &HeaderMap, sessions: &Sessions) -> bool {
    let role = |token| sessions.role_of(token);
    headers.get("authorization").map(role) == Some("admin")
}

fn result_error_by_unwrap(value: Result<HeaderValue, &str>) -> bool {
    value.unwrap_err() == "fast"
}

fn result_error_by_err(value: Result<HeaderValue, &str>) -> bool {
    value.err() == Some("fast")
}

fn smtp_loopback(url: &Url) -> Result<bool, ()> {
    let host = match url.host().ok_or_else(|| ())? {
        url::Host::Ipv6(ip) => ip.to_string(),
        host => host.to_string(),
    };
    let loopback = match host.parse::<std::net::IpAddr>() {
        Ok(ip) => ip.is_loopback(),
        Err(_) => host.eq_ignore_ascii_case("localhost"),
    };
    Ok(loopback)
}

fn host_after_filter(url: &Url) -> bool {
    url.host_str().filter(|host| !host.is_empty()) == Some("localhost")
}

fn host_or_error(url: &Url) -> Result<bool, ()> {
    let host = url.host_str().ok_or_else(|| ())?;
    Ok(host == "localhost")
}

fn header_or_error(value: &HeaderValue) -> Result<bool, ()> {
    let text = value.to_str().map_err(|_| ())?;
    Ok(text == "no-store")
}

fn role_or_query(role: Option<&str>, uri: &http::Uri) -> bool {
    role.or_else(|| uri.query()) == Some("admin")
}

struct Session {
    role: String,
}

impl Session {
    fn load(_token: &HeaderValue) -> Self {
        Self {
            role: String::new(),
        }
    }
}

fn session_field(token: &HeaderValue) -> bool {
    let session = Session::load(token);
    session.role == "admin"
}

fn query_key(url: &Url) -> bool {
    url.query_pairs()
        .find(|(key, _)| !key.is_empty())
        .is_some_and(|(key, _)| key == "token")
}

fn header_contains_after_map_err(value: &HeaderValue) -> Result<bool, ()> {
    let text = value.to_str().map_err(|_| ())?;
    Ok(text.contains("no-store"))
}

fn accept_after_filter(headers: &HeaderMap) -> bool {
    headers
        .get(ACCEPT)
        .and_then(|value| value.to_str().ok())
        .filter(|value| value.len() > 1)
        .is_some_and(|value| value.contains("text/html"))
}

fn mode_from_query(url: &Url) -> bool {
    url.query_pairs()
        .find(|(name, _)| name == "mode")
        .is_some_and(|(_, value)| value == "fast")
}

struct Claims {
    role: String,
}

fn claims(_headers: &HeaderMap) -> Claims {
    Claims {
        role: String::new(),
    }
}

fn claims_role(headers: &HeaderMap) -> bool {
    claims(headers).role == "admin"
}

fn owned_host(headers: &HeaderMap) -> bool {
    let host = headers
        .get("host")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    host.as_deref() == Some("localhost")
}

fn string_host(headers: &HeaderMap) -> bool {
    headers
        .get("host")
        .and_then(|value| value.to_str().ok())
        .map(String::from)
        .is_some_and(|host| host == "localhost")
}

impl Sessions {
    fn role_of_token(&self, _token: &str) -> Option<&'static str> {
        Some("user")
    }
}

fn role_of_text(headers: &HeaderMap, sessions: &Sessions) -> bool {
    headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|token| sessions.role_of_token(token))
        == Some("admin")
}

fn role_from_str(_token: &str) -> &'static str {
    "user"
}

fn role_of_text_through_function(headers: &HeaderMap) -> bool {
    headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .map(role_from_str)
        == Some("admin")
}

fn gzip_directive(value: &HeaderValue) -> bool {
    value
        .to_str()
        .is_ok_and(|text| text.split(',').map(str::trim).any(|part| part == "gzip"))
}

fn bearer_scheme(value: &HeaderValue) -> bool {
    value
        .to_str()
        .is_ok_and(|auth| auth.split(char::is_whitespace).next() == Some("Bearer"))
}

fn lowercase_host(url: &Url) -> bool {
    url.host_str().map(str::to_ascii_lowercase).as_deref() == Some("localhost")
}

fn role_for_host(_host: &str) -> &'static str {
    "user"
}

fn role_of_host(url: &Url) -> bool {
    url.host_str().map(role_for_host) == Some("admin")
}

fn block_closure(headers: &HeaderMap) -> bool {
    headers
        .get("host")
        .and_then(|value| value.to_str().ok())
        .map({
            let start = 0;
            move |text: &str| &text[start..]
        })
        == Some("localhost")
}

#[derive(Debug)]
struct MissingHost;

fn host_or_typed_error(url: &Url) -> Result<bool, MissingHost> {
    let host = url.host_str().ok_or_else(|| MissingHost)?;
    Ok(host == "localhost")
}

fn header_or_text_error(value: &HeaderValue) -> Result<bool, String> {
    let text = value
        .to_str()
        .map_err(|error| format!("bad header: {error}"))?;
    Ok(text == "gzip")
}

fn header_or_default(headers: &HeaderMap) -> bool {
    headers
        .get("content-encoding")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_else(|| "identity")
        == "gzip"
}

fn role_cow(role: std::borrow::Cow<'_, str>) -> std::borrow::Cow<'_, str> {
    role
}

fn role_from_cow(value: &HeaderValue) -> bool {
    Some(String::from_utf8_lossy(value.as_bytes()))
        .map(role_cow)
        .is_some_and(|role| role == "admin")
}

enum Verb {
    Get,
    Other,
}

impl From<&str> for Verb {
    fn from(text: &str) -> Self {
        if text == "GET" {
            Self::Get
        } else {
            Self::Other
        }
    }
}

impl FromStr for Verb {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "GET" => Ok(Self::Get),
            _ => Ok(Self::Other),
        }
    }
}

impl fmt::Display for Verb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = if matches!(self, Self::Get) {
            "GET"
        } else {
            "OTHER"
        };
        if name == "GET" {
            f.write_str("get")
        } else {
            f.write_str(name)
        }
    }
}

struct Port;

impl Port {
    fn in_use(message: &str) -> bool {
        ["port is already allocated", "address already in use"]
            .iter()
            .any(|known| message.contains(known))
    }

    fn in_use_by_for(message: &str) -> bool {
        for known in ["port is already allocated", "address already in use"] {
            if message.contains(known) {
                return true;
            }
        }
        false
    }

    fn in_use_by_equality(message: &str) -> bool {
        [FAST, "slow"].iter().any(|known| message == *known)
    }

    fn in_any_list(message: &str, known: &[&str]) -> bool {
        known.iter().any(|known| message.contains(known))
    }
}

fn from_env() -> bool {
    std::env::var("CI").is_ok_and(|ci| ci == "true")
        || std::env::vars().any(|(name, _)| name.starts_with("CARGO_"))
}

fn env_by_for() -> bool {
    for (name, value) in std::env::vars() {
        if name == "RUSTFLAGS" && value.contains("-D") {
            return true;
        }
    }
    false
}

fn setting(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

struct Settings;

impl Settings {
    fn get(&self, name: &str) -> Option<String> {
        std::env::var(name).ok().filter(|value| !value.is_empty())
    }
}

fn from_env_wrapper(settings: &Settings) -> bool {
    setting("PROFILE").as_deref() == Some("release")
        || settings.get("MODE").is_some_and(|mode| mode == "fast")
}

fn not_from_env(mode: &str) -> Option<String> {
    Some(mode.to_owned())
}

fn not_a_wrapper() -> bool {
    not_from_env("fast").as_deref() == Some("fast")
}

fn from_command(output: &std::process::Output) -> bool {
    String::from_utf8_lossy(&output.stdout).contains("ready")
        || std::str::from_utf8(&output.stderr).is_ok_and(|text| text.starts_with("error:"))
}

fn from_command_lines(output: std::process::Output) -> bool {
    String::from_utf8(output.stdout)
        .unwrap_or_default()
        .lines()
        .any(|line| line == "ok")
}

fn shared_session_field(session: &std::sync::Arc<Session>) -> bool {
    session.role == "admin"
}

#[cfg(not(feature = "mock"))]
mod real {
    fn reference(image: &str) -> bool {
        image.contains("@sha256:")
    }
}

fn run(program: &str) -> String {
    let output = std::process::Command::new(program)
        .output()
        .unwrap_or_else(|_| unreachable!());
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn from_command_wrapper() -> bool {
    run("git").lines().any(|line| line.starts_with("worktree "))
}

fn counts_of_literals(n: usize, k: usize) -> bool {
    let verbs = ["GET", "POST"].len();
    n == verbs || ["GET", "POST"].iter().enumerate().any(|(i, _)| i == k)
}

fn position(method: &str) -> Option<usize> {
    for (i, verb) in ["GET", "POST"].iter().rev().enumerate() {
        if method == *verb {
            return Some(i);
        }
    }
    None
}
