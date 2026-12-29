//! The local channel between a command and the agent on the same PC: one JSON line per
//! message. The agent sends its own token first; the command checks it, then sends one request
//! carrying the client token; the agent sends `out`/`err` lines, `busy` while it works, then one
//! `exit`, or `stopping` (it did nothing, go back to waiting) instead of `exit`.
//!
//! Two tokens, both in the private `agent.json`: the agent's proves the agent to the command,
//! the client's proves the command to the agent, so the token the agent sends first is no use
//! to anyone who would echo it back.
//!
//! The token line and the fields `token`, `protocol`, `version`, `command`, `out`, `err`,
//! `busy`, `exit` and `stopping` never change. Adding a command or an answer kind raises
//! PROTOCOL only; a client ignores answer kinds it does not know.
//!
//! Behaviour: openspec/changes/add-team-agent/design.md ("Messages")

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt};

/// The newest protocol this program speaks, and the oldest it still accepts.
pub const PROTOCOL: u32 = 1;
pub const MIN_PROTOCOL: u32 = 1;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Longest line either side accepts, like the network messages.
pub const MAX_LINE: usize = 64 * 1024;
/// What the agent keeps in the data folder while it runs.
pub const AGENT_FILE: &str = "agent.json";
#[cfg(unix)]
pub const SOCKET_FILE: &str = "agent.sock";

/// `agent.json`: how to reach the running agent and prove it is the agent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentFile {
    pub address: String,
    /// Sent by the agent first on every connection.
    pub agent_token: String,
    /// Sent by the command in its request.
    pub client_token: String,
    pub pid: u32,
    /// [MIN_PROTOCOL, PROTOCOL] of the agent.
    pub protocol: [u32; 2],
    pub version: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TokenLine {
    pub token: String,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub token: String,
    pub protocol: u32,
    pub version: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// Where the command was run, for later requests with relative paths. Left out when it is
    /// not valid text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
}

/// One line from the agent.
#[derive(Debug, PartialEq)]
pub enum Answer {
    Out(String),
    Err(String),
    /// Still working or waiting its turn; resets the client's 60 second limit.
    Busy,
    Exit(i32),
    /// The agent is stopping and did nothing: go back to waiting, then work on the files.
    Stopping,
    /// A kind this client does not know (from a newer agent): ignored.
    Unknown,
}

impl Answer {
    pub fn to_line(&self) -> String {
        let v = match self {
            Answer::Out(s) => serde_json::json!({ "out": s }),
            Answer::Err(s) => serde_json::json!({ "err": s }),
            Answer::Busy => serde_json::json!({ "busy": true }),
            Answer::Exit(code) => serde_json::json!({ "exit": code }),
            Answer::Stopping => serde_json::json!({ "stopping": true }),
            Answer::Unknown => serde_json::json!({}),
        };
        let mut line = v.to_string();
        line.push('\n');
        line
    }

    /// A line that is not a JSON object is an error; an object with no field we know is Unknown.
    pub fn parse(line: &str) -> Result<Answer, String> {
        let v: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(line).map_err(|e| format!("bad answer from the agent: {e}"))?;
        let text = |k: &str| v.get(k).and_then(|s| s.as_str()).map(str::to_string);
        Ok(if let Some(s) = text("out") {
            Answer::Out(s)
        } else if let Some(s) = text("err") {
            Answer::Err(s)
        } else if let Some(code) = v.get("exit").and_then(|c| c.as_i64()) {
            Answer::Exit(i32::try_from(code).unwrap_or(1))
        } else if v.contains_key("busy") {
            Answer::Busy
        } else if v.contains_key("stopping") {
            Answer::Stopping
        } else {
            Answer::Unknown
        })
    }
}

/// Is a request's protocol one this agent accepts? The message says which side is older and
/// what to do about it.
pub fn check_range(theirs: u32, their_version: &str) -> Result<(), String> {
    check_range_of(theirs, their_version, MIN_PROTOCOL, PROTOCOL, VERSION)
}

fn check_range_of(
    theirs: u32,
    their_version: &str,
    min: u32,
    max: u32,
    mine: &str,
) -> Result<(), String> {
    if theirs > max {
        return Err(format!(
            "the running agent ({mine}) is older than this command ({their_version}); press Ctrl-C where run is going, then start it again"
        ));
    }
    if theirs < min {
        return Err(format!(
            "this potframe-team ({their_version}) is older than the running agent ({mine}); use the new program"
        ));
    }
    Ok(())
}

pub fn unknown_command(command: &str) -> String {
    format!("the running agent does not know {command}; restart run with the new program")
}

/// Compare two tokens without stopping at the first difference.
pub fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// Read one line of at most MAX_LINE bytes, without its newline. `Ok(None)` at the end of the
/// stream; an error for a longer line or one cut off before its newline.
pub async fn read_line<R: AsyncBufRead + AsyncRead + Unpin>(
    r: &mut R,
) -> std::io::Result<Option<String>> {
    let mut buf = Vec::new();
    let n = (&mut *r)
        .take(MAX_LINE as u64 + 1)
        .read_until(b'\n', &mut buf)
        .await?;
    if n == 0 {
        return Ok(None);
    }
    if buf.pop() != Some(b'\n') {
        let why = if n > MAX_LINE {
            "a line longer than 64 KiB"
        } else {
            "a line cut off before its end"
        };
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, why));
    }
    String::from_utf8(buf).map(Some).map_err(|_| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, "a line that is not text")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_range_says_which_side_is_older() {
        assert!(check_range_of(2, "0.5.0", 2, 3, "0.6.0").is_ok());
        let newer_client = check_range_of(4, "0.7.0", 2, 3, "0.6.0").unwrap_err();
        assert!(
            newer_client.contains("running agent (0.6.0) is older than this command (0.7.0)")
                && newer_client.contains("Ctrl-C"),
            "{newer_client}"
        );
        let older_client = check_range_of(1, "0.4.0", 2, 3, "0.6.0").unwrap_err();
        assert!(
            older_client
                .contains("this potframe-team (0.4.0) is older than the running agent (0.6.0)")
                && older_client.contains("use the new program"),
            "{older_client}"
        );
        assert!(check_range(PROTOCOL, VERSION).is_ok());
    }

    #[test]
    fn unknown_commands_and_answer_kinds() {
        assert!(unknown_command("render").contains("does not know render"));
        // A newer agent's new kind of line is ignored, not an error.
        assert_eq!(Answer::parse(r#"{"progress":5}"#), Ok(Answer::Unknown));
        for a in [
            Answer::Out("x".into()),
            Answer::Err("y".into()),
            Answer::Busy,
            Answer::Exit(2),
            Answer::Stopping,
        ] {
            assert_eq!(Answer::parse(a.to_line().trim_end()), Ok(a));
        }
        assert!(Answer::parse("not json").is_err());
        assert!(Answer::parse("[1,2]").is_err());
    }

    #[test]
    fn requests_leave_out_a_missing_folder_and_old_fields_stay() {
        let r = Request {
            token: "t".into(),
            protocol: 1,
            version: "0.4.0".into(),
            command: "remove".into(),
            args: vec!["bob".into()],
            cwd: None,
        };
        let line = serde_json::to_string(&r).unwrap();
        assert!(!line.contains("cwd"), "{line}");
        assert_eq!(serde_json::from_str::<Request>(&line).unwrap(), r);
    }

    #[test]
    fn tokens_compare_whole() {
        assert!(same_token("abc", "abc"));
        assert!(!same_token("abc", "abd") && !same_token("abc", "ab") && !same_token("", "a"));
    }

    #[tokio::test]
    async fn lines_that_are_too_long_cut_off_or_not_text_are_refused() {
        let read = |bytes: Vec<u8>| async move {
            let mut r = tokio::io::BufReader::new(std::io::Cursor::new(bytes));
            read_line(&mut r).await
        };
        assert_eq!(
            read(b"hello\n".to_vec()).await.unwrap(),
            Some("hello".into())
        );
        assert_eq!(read(vec![]).await.unwrap(), None);
        assert!(read(b"no newline".to_vec()).await.is_err());
        assert!(read(vec![b'a'; MAX_LINE + 10]).await.is_err());
        let mut long = vec![b'a'; MAX_LINE];
        long.push(b'\n');
        assert!(
            read(long).await.is_ok(),
            "exactly 64 KiB plus the newline is fine"
        );
        assert!(read(vec![0xff, b'\n']).await.is_err());
    }
}
