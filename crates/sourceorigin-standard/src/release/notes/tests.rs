//! Drafts notes from scratch repositories, with canned answers from a local
//! server in place of `OpenAI`'s.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::thread::{self, JoinHandle};

use serde_json::{Value, json};

use super::{FirstRelease, Model, Notes, Style};
use crate::Workspace;
use crate::testing::Repository;

const NOTES: Notes<'static> = Notes {
    project: "Example",
    audience: "people who run it",
    style: Style::Full,
    first_release: FirstRelease::History,
};

/// The notes of [`repository`]'s breaking changes, from their descriptions.
const UPGRADE: &str = "\
## Breaking changes and upgrading

- feat(api)!: drop `v1` — see #2 for upgrade details.

  Move the data, then ask &#64;ops:

  ### Linux

  #1 `needs
  it <all>` first.

  ```sh
  # keep a copy
  cp -r data <backup>

  example migrate
  ```
- chore: rename the data directory — see #3 for upgrade details.

  - Renamed it, so the old
    name is gone. **Breaking:** move it:

    1. Stop.

    2. Move.

  BREAKING CHANGE: in short:

  1. Stop.

  2. Run:

  ```sh
  mv data state
  ```

";

/// A release tagged `v0.1.0`, then a feature, two breaking changes and a fix.
fn repository() -> Repository {
    let repository = Repository::new();
    let commit = |message: &str| {
        repository.git(&["commit", "--quiet", "--allow-empty", "--message", message]);
    };
    commit("feat!: start (#0)");
    repository.git(&["tag", "v0.1.0"]);
    commit("feat(cli): add `list` (#1)\n\nLists every item.\n\n## Testing\n\nRan it.");
    commit(
        "feat(api)!: drop `v1` (#2)\n\nThe API has one version.\n\n## Testing\n\nRan it.\n\n\
         ## Upgrade notes\n\nMove the data, then ask @ops:\n\n### Linux\n\n#1 `needs\nit <all>` first.\n\n```sh\n# keep a copy\n\
         cp -r data <backup>\n\nexample migrate\n```\n\n> [!NOTE]\n> Written by a model",
    );
    commit(
        "chore: rename the data directory (#3)\n\n```data``` was unclear.\n\n\
         - Renamed it, so the old\n  name is gone. **Breaking:** move it:\n\n  1. Stop.\n\n  \
         2. Move.\n- Unrelated.\n\nBREAKING CHANGE: in short:\n\n1. Stop.\n\n2. Run:\n\n```sh\nmv data state",
    );
    commit("fix: keep the order (#4)");
    repository
}

/// Serves `answers`, one per request: with status 200, the notes a response
/// holds, or else its body. Returns its URL, and the requests once it has
/// served them all.
fn serve(answers: Vec<(u16, Value)>) -> (String, JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let url = format!("http://{}", listener.local_addr().expect("an address"));
    let requests = thread::spawn(move || {
        answers
            .into_iter()
            .map(|(status, answer)| {
                let (mut stream, _) = listener.accept().expect("a request");
                let mut reader = BufReader::new(&stream);
                let mut request = String::new();
                while !request.ends_with("\r\n\r\n") {
                    reader.read_line(&mut request).expect("a header");
                }
                let length = request
                    .lines()
                    .find_map(|line| line.strip_prefix("Content-Length: "))
                    .and_then(|length| length.parse().ok())
                    .expect("a length");
                reader
                    .take(length)
                    .read_to_string(&mut request)
                    .expect("a body");
                let text = answer.to_string();
                let body = match status {
                    200 => json!({
                        "status": "completed",
                        "output": [{"content": [{"type": "output_text", "text": text}]}],
                    })
                    .to_string(),
                    _ => text,
                };
                write!(
                    stream,
                    "HTTP/1.1 {status} Status\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .expect("the response is sent");
                request
            })
            .collect()
    });
    (url, requests)
}

#[test]
fn a_draft_keeps_the_breaking_change_the_model_leaves_out() {
    let repository = repository();
    let workspace = Workspace::new(repository.root());
    let (endpoint, requests) = serve(vec![
        (
            200,
            json!({"items": [
                {"text": "List items", "commits": [1]},
                "malformed",
                {"text": "Not in the log", "commits": [5]},
            ]}),
        ),
        (
            200,
            json!({
                "highlights": [{"text": "**Lists** <b>all</b> from https://example.com", "commits": [1]}],
                "upgrades": [{"text": "Not extracted", "commits": [2]}],
                "sections": {
                    "": [],
                    "CLI": [{"text": "`example list <kind>`", "commits": [1]}]},
            }),
        ),
    ]);
    let model = Model {
        workspace,
        key: "secret\n",
        endpoint: &endpoint,
    };
    let (notes, gaps) = NOTES
        .draft_with(workspace, Some("v0.1.0"), Some(&model))
        .expect("the commits are read");
    let marked = gaps.mark("");
    assert_eq!(marked.matches("> - skipped a ").count(), 4);
    assert_eq!(marked.matches("> - the model left out ").count(), 2);
    assert_eq!(
        notes,
        format!(
            "## Highlights\n\n- **Lists** &lt;b>all&lt;/b> from https&#58;//example.com\n\n\
             {UPGRADE}## CLI\n\n- `example list <kind>`\n\n\
             **Other fixes and performance improvements** · 1\n"
        )
    );
    let requests = requests.join().expect("two requests");
    assert!(requests[0].contains("Authorization: Bearer secret\r\n"));
    assert!(requests[0].contains("Write Example release notes for people who run it."));
    assert!(requests[0].contains("example migrate"));
    assert!(!requests[0].contains("Ran it."));
    assert!(requests[1].contains("List items"));
}

#[test]
fn breaking_changes_stay_without_a_key_or_an_answer() {
    let repository = repository();
    let workspace = Workspace::new(repository.root());
    let expected = format!("{UPGRADE}**Other fixes and performance improvements** · 1\n");
    let draft = |previous| NOTES.draft(workspace, Some(previous), Some(""));
    assert_eq!(draft("v0.1.0").expect("the commits are read"), expected);
    assert_eq!(draft("HEAD~1").expect("the commits are read"), "");
    draft("HEAD").expect_err("no changes");

    let (endpoint, requests) = serve(vec![(429, json!({"error": {"message": "no quota"}}))]);
    let model = Model {
        workspace,
        key: "secret",
        endpoint: &endpoint,
    };
    let (notes, gaps) = NOTES
        .draft_with(workspace, Some("v0.1.0"), Some(&model))
        .expect("the commits are read");
    assert_eq!(notes, expected);
    assert!(gaps.mark(&notes).starts_with("> [!WARNING]\n"));
    requests.join().expect("one request");

    let breaking = |revision| Notes::breaking_since(workspace, revision).expect("a revision");
    assert_eq!(
        breaking("v0.1.0"),
        [
            "feat(api)!: drop `v1` (#2)",
            "chore: rename the data directory (#3)"
        ]
    );
    assert_eq!(breaking("HEAD~1"), <[&str; 0]>::default());
    repository.git(&["checkout", "--quiet", "v0.1.0"]);
    Notes::breaking_since(workspace, "main").expect_err("not in HEAD's history");
}

#[test]
fn a_first_release_breaks_nothing() {
    let repository = repository();
    let workspace = Workspace::new(repository.root());
    let text = Notes {
        first_release: FirstRelease::Text("The first release.\n"),
        ..NOTES
    };
    assert_eq!(
        text.draft(workspace, None, Some("unused"))
            .expect("the text"),
        "The first release.\n"
    );
    assert_eq!(NOTES.draft(workspace, None, None).expect("no key"), "");

    let (endpoint, requests) = serve(vec![(
        200,
        json!({
            "highlights": [{"text": "Lists items", "commits": [2]}],
            "upgrades": [{"text": "Move the data", "commits": [3]}],
        }),
    )]);
    let model = Model {
        workspace,
        key: "secret",
        endpoint: &endpoint,
    };
    let brief = Notes {
        style: Style::Brief,
        ..NOTES
    };
    let (notes, gaps) = brief
        .draft_with(workspace, None, Some(&model))
        .expect("the commits are read");
    assert_eq!(gaps.mark(&notes), notes);
    assert_eq!(notes, "## Highlights\n\n- Lists items\n\n");
    let requests = requests.join().expect("one request");
    assert!(requests[0].contains("This is the first release"));
    assert!(!requests[0].contains(r#"\"breaking\":true"#));
}
