//! `OpenAI`'s Responses API, asked through `curl`.

use std::io::{self, Write as _};
use std::process::Stdio;

use serde_json::{Value, json};

use crate::CommandError;
use crate::workspace::{Workspace, stdout};

/// How a request reaches the model.
pub(super) struct Model<'a> {
    pub(super) workspace: Workspace<'a>,
    /// The API key, which `curl` reads from its environment.
    pub(super) key: &'a str,
    /// The URL of the Responses API.
    pub(super) endpoint: &'a str,
}

/// Why the model gave no notes.
#[derive(Debug, thiserror::Error)]
pub(super) enum ModelError {
    /// `curl` didn't start, or got no response.
    #[error(transparent)]
    Command(#[from] CommandError),
    /// `curl` didn't read the request.
    #[error("send the request to curl")]
    Send(#[source] io::Error),
    /// The response, or the notes in it, aren't JSON.
    #[error("parse the response")]
    Json(#[from] serde_json::Error),
    /// The API refused the request, saying why.
    #[error("the API refused the request: {0}")]
    Refused(String),
    /// The response stopped early, or holds no text.
    #[error("the response is incomplete")]
    Incomplete,
    /// The answer holds no usable notes.
    #[error("the response holds no usable notes")]
    Empty,
}

impl<'a> Model<'a> {
    /// The model the notes are drafted with.
    const NAME: &'static str = "gpt-6.1-terra";

    /// How many seconds `curl` waits for each answer.
    const TIMEOUT: &'static str = "180";

    /// `OpenAI`'s model, asked with `key`, or `None` without one or when it is
    /// blank.
    pub(super) fn new(workspace: Workspace<'a>, key: Option<&'a str>) -> Option<Self> {
        key.filter(|key| !key.trim().is_empty()).map(|key| Self {
            workspace,
            key,
            endpoint: "https://api.openai.com/v1/responses",
        })
    }

    /// The JSON it answers `instructions` about `input` with.
    pub(super) fn ask(&self, instructions: &str, input: &[Value]) -> Result<Value, ModelError> {
        let request = json!({
            "model": Self::NAME,
            "store": false,
            "reasoning": {"effort": "low"},
            "instructions": instructions,
            "input": format!("Return JSON.\n{}", serde_json::to_string(input)?),
            "text": {"format": {"type": "json_object"}},
        });
        let response: Value = serde_json::from_str(&self.post(&request.to_string())?)?;
        if let Some(message) = response["error"]["message"].as_str() {
            return Err(ModelError::Refused(message.to_owned()));
        }
        if response["status"] != "completed" {
            return Err(ModelError::Incomplete);
        }
        let text = response["output"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| item["content"].as_array())
            .flatten()
            .find(|part| part["type"] == "output_text")
            .and_then(|part| part["text"].as_str())
            .ok_or(ModelError::Incomplete)?;
        Ok(serde_json::from_str(text)?)
    }

    /// Posts `body` to the endpoint and returns the response's.
    fn post(&self, body: &str) -> Result<String, ModelError> {
        let mut curl = self.workspace.command("curl");
        curl.args(["--disable", "--silent", "--show-error"])
            .args(["--max-time", Self::TIMEOUT])
            .args(["--variable", "%OPENAI_API_KEY"])
            .args([
                "--expand-header",
                "Authorization: Bearer {{OPENAI_API_KEY:trim}}",
            ])
            .args(["--header", "Content-Type: application/json"])
            .args(["--data-binary", "@-", self.endpoint])
            .env("OPENAI_API_KEY", self.key)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut sent = Ok(());
        let output = curl.spawn().and_then(|mut child| {
            if let Some(mut stdin) = child.stdin.take() {
                sent = stdin.write_all(body.as_bytes());
            }
            child.wait_with_output()
        });
        let response = stdout(&curl, output)?;
        sent.map_err(ModelError::Send)?;
        Ok(response)
    }
}
