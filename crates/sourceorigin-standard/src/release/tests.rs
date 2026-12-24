//! Tests of the versions releases and nightlies get, on scratch repositories.

use super::{Build, Channel, Release, ReleaseError, Version};
use crate::testing::Repository;
use crate::{File, Workspace};

fn version(text: &str) -> Version {
    text.parse().expect("major.minor.patch")
}

/// A workspace at 0.1.0 with path dependencies on `app`, which inherits its
/// version, `own`, which doesn't, `internal`, without a requirement, and
/// `other/lib`, which inherits another workspace's.
fn workspace() -> Repository {
    let repository = Repository::new();
    repository.write(
        "Cargo.toml",
        r#"[workspace]
resolver = "3"
members = ["app", "own", "internal"]

[workspace.package]
version = "0.1.0" # released together

[workspace.dependencies]
app      = { version = "=0.1.0", path = "app" }
own      = { version = "0.1.0", path = "own" }
internal = { path = "internal" }
other    = { version = "0.1.0", path = "other/lib" }
"#,
    );
    repository.write(
        "other/Cargo.toml",
        "[workspace]\nmembers = [\"lib\"]\n\n[workspace.package]\nversion = \"0.1.0\"\n",
    );
    for (name, version) in [
        ("app", "version.workspace = true"),
        ("own", "version = \"0.1.0\""),
        ("internal", "version.workspace = true"),
        ("other/lib", "version.workspace = true"),
    ] {
        repository.write(
            &format!("{name}/Cargo.toml"),
            &format!(
                "[package]\nname = \"{}\"\n{version}\nedition = \"2024\"\n",
                name.replace('/', "-")
            ),
        );
        repository.write(&format!("{name}/src/lib.rs"), "");
    }
    repository
}

#[test]
fn a_version_is_major_minor_patch_only() {
    for text in [
        "0.2",
        "0.2.1-nightly.1",
        "0.2.1.0",
        "+0.2.1",
        "00.2.1",
        "0..1",
    ] {
        text.parse::<Version>().expect_err(text);
    }
}

#[test]
fn a_release_starts_from_the_unreleased_version_then_the_next_minor() {
    let repository = workspace();
    repository.git(&["add", "."]);
    repository.git(&["commit", "--quiet", "--message", "feat: start"]);
    let origin = Repository::new();
    let url = origin.root().to_str().expect("a UTF-8 path");
    repository.git(&["remote", "add", "origin", url]);
    let release = Release::new(Workspace::new(repository.root()), false);

    let first = release.next_version(None).expect("the first release");
    assert_eq!(first, version("0.1.0"));
    assert_eq!(release.previous(first).expect("no tags"), None);

    for tag in ["v0.0.9", "v0.1.0", "v0.2.0-nightly.1"] {
        repository.git(&["tag", tag]);
        repository.git(&["push", "--quiet", "origin", tag]);
        repository.git(&["tag", "--delete", tag]);
    }
    let next = release.next_version(None).expect("a second release");
    assert_eq!(next, version("0.2.0"));
    assert_eq!(release.previous(next).expect("tags"), Some(first));
    repository.git(&["rev-parse", "--verify", "--quiet", "v0.1.0"]);

    assert!(matches!(
        release.next_version(Some(first)),
        Err(ReleaseError::Released(released)) if released == first
    ));
    assert!(matches!(
        release.next_version(Some(version("0.0.9"))),
        Err(ReleaseError::Behind { .. })
    ));
}

#[test]
fn setting_the_version_follows_inherited_versions_and_can_run_again() {
    let repository = workspace();
    let read = |path: &str| {
        File(&repository.root().join(path))
            .required_text()
            .expect("the file exists")
    };
    let release = |dry_run| Release::new(Workspace::new(repository.root()), dry_run);
    let before = read("Cargo.toml");
    release(true)
        .set_version(version("0.2.0"))
        .expect("a dry run");
    assert_eq!(read("Cargo.toml"), before);
    assert!(!repository.root().join("Cargo.lock").exists());

    for _ in 0..2 {
        release(false)
            .set_version(version("0.2.0"))
            .expect("the version is set");
        assert_eq!(
            read("Cargo.toml"),
            before
                .replace("\nversion = \"0.1.0\"", "\nversion = \"0.2.0\"")
                .replace("=0.1.0", "=0.2.0")
        );
        let lock = read("Cargo.lock");
        assert_eq!(lock.matches("version = \"0.2.0\"").count(), 2);
        repository.write("Cargo.lock", &lock.replace("0.2.0", "0.1.0"));
    }
}

#[test]
fn a_channel_moves_on_from_its_previous_build() {
    let repository = workspace();
    let origin = Repository::new();
    let url = origin.root().to_str().expect("a UTF-8 path");
    repository.git(&["remote", "add", "origin", url]);
    repository.git(&["add", "."]);
    let commit = || repository.git(&["commit", "--quiet", "--allow-empty", "--message", "feat: x"]);
    let tag = |tag: &str| {
        repository.git(&["tag", "--annotate", "--message", tag, tag]);
        repository.git(&["push", "--quiet", "origin", tag]);
    };
    let release = Release::new(Workspace::new(repository.root()), false);
    let build = |channel| release.build(channel).expect("a build of HEAD");
    let previous = |build: &Build| release.previous_build(build).expect("origin's tags");
    let published = |build: &Build| release.is_published(build).expect("origin's tags");

    commit();
    let stable = build(Channel::Stable);
    assert_eq!(previous(&stable), None);
    assert!(matches!(
        release.publish(&stable, "app 0.1.0", "", &[]),
        Err(ReleaseError::Untagged { .. })
    ));
    tag("v0.1.0");
    assert_eq!(previous(&build(Channel::Nightly)), None);
    assert!(!published(&stable));
    tag("stable");
    assert!(published(&stable));

    commit();
    let nightly = build(Channel::Nightly);
    let number = nightly.version.to_string();
    let time = number.strip_prefix("0.2.0-nightly.").expect("a nightly");
    assert_eq!(time.len(), "20261125T143012".len());
    assert_eq!(previous(&nightly).as_deref(), Some("v0.1.0"));
    tag("v0.2.0-nightly.20200101T000000");
    assert_eq!(
        previous(&nightly).as_deref(),
        Some("v0.2.0-nightly.20200101T000000")
    );
    assert!(!published(&nightly));
    tag("v0.2.0-nightly.99991231T235959");
    assert!(published(&nightly));
    release
        .publish(&nightly, "app nightly", "", &[])
        .expect("an older nightly changes nothing");
}
