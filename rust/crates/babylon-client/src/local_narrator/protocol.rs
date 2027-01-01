//! A single non-streamed chat completion on the supervised child's loopback socket.

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream};
use std::str;

use serde::Deserialize;
use serde_json::Value;

use super::worker::{Deadline, Failure};

/// The client supplies a closed language for each field. A separate check protects display.
#[derive(Clone, Copy)]
pub(crate) struct Patterns {
    pub(crate) title: &'static str,
    pub(crate) narration: &'static str,
    pub(crate) flavor: &'static str,
}

#[cfg(test)]
pub(super) const FIXTURE: Patterns = Patterns {
    title: "^headline$",
    narration: "^report$",
    flavor: "^question[?]$",
};

pub(super) const MODEL: &str = "babylon-lfm3";
const REPLY_LIMIT: usize = 32 * 1024;

fn body(system: &str, evidence: &str, pattern: Patterns) -> String {
    serde_json::json!({
        "model": MODEL,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": evidence},
        ],
        "response_format": {
            "type": "json_schema",
            "json_schema": {
                "name": "receipt_story", "strict": true,
                "schema": {
                    "type": "object",
                    "properties": {
                        "title": {"type": "string", "pattern": pattern.title},
                        "narration": {"type": "string", "pattern": pattern.narration},
                        "flavor": {"type": "string", "pattern": pattern.flavor}
                    },
                    "required": ["title", "narration", "flavor"],
                    "additionalProperties": false
                }
            }
        },
        "temperature": 0, "seed": 319, "max_tokens": 170,
        "stream": false, "cache_prompt": false
    })
    .to_string()
}

/// Only a locally generated port and token can reach this endpoint. No proxy or redirects.
pub(super) fn ask(
    port: u16,
    key: &str,
    system: &str,
    evidence: &str,
    pattern: Patterns,
    deadline: &Deadline<'_>,
) -> Result<String, Failure> {
    let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
    let mut stream = TcpStream::connect_timeout(&address.into(), deadline.slice()?)
        .map_err(|_| Failure::Transport)?;
    let payload = body(system, evidence, pattern);
    let message = format!(
        "POST /v1/chat/completions HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {key}\r\n\
         Content-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{payload}",
        payload.len()
    );
    stream
        .set_write_timeout(Some(deadline.slice()?))
        .map_err(|_| Failure::Transport)?;
    stream
        .write_all(message.as_bytes())
        .map_err(|_| Failure::Transport)?;

    let mut reply = Vec::new();
    let mut chunk = [0_u8; 4096];
    loop {
        stream
            .set_read_timeout(Some(deadline.slice()?))
            .map_err(|_| Failure::Transport)?;
        match stream.read(&mut chunk) {
            Ok(0) => return parse(&reply),
            Ok(n) if n + reply.len() <= REPLY_LIMIT => reply.extend_from_slice(&chunk[..n]),
            Ok(_) => return Err(Failure::Response),
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) => {}
            Err(_) => return Err(Failure::Transport),
        }
    }
}

#[derive(Deserialize)]
struct Completion {
    model: String,
    choices: [Choice; 1],
}

#[derive(Deserialize)]
struct Choice {
    finish_reason: String,
    message: Message,
}

// In particular, no tool calls or reasoning fields may accompany a story.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Message {
    role: String,
    content: String,
}

fn parse(reply: &[u8]) -> Result<String, Failure> {
    let text = str::from_utf8(reply).map_err(|_| Failure::Response)?;
    let (head, body) = text.split_once("\r\n\r\n").ok_or(Failure::Response)?;
    let mut lines = head.split("\r\n");
    if !lines
        .next()
        .is_some_and(|line| line.starts_with("HTTP/1.1 200 "))
    {
        return Err(Failure::Response);
    }
    let mut length = None;
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(Failure::Response)?;
        if name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(Failure::Response);
        }
        if name.eq_ignore_ascii_case("content-length") {
            if length.is_some() {
                return Err(Failure::Response);
            }
            length = Some(
                value
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| Failure::Response)?,
            );
        }
    }
    if length != Some(body.len()) {
        return Err(Failure::Response);
    }
    let answer: Completion = serde_json::from_str(body).map_err(|_| Failure::Response)?;
    let [choice] = answer.choices;
    let message = choice.message;
    if answer.model != MODEL
        || choice.finish_reason != "stop"
        || message.role != "assistant"
        || !serde_json::from_str::<Value>(&message.content).is_ok_and(|value| value.is_object())
    {
        return Err(Failure::Response);
    }
    Ok(message.content)
}

#[cfg(test)]
mod tests {
    use super::{Deadline, Failure};
    use serde_json::Value;
    use std::net::{Ipv4Addr, TcpListener};
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn a_silent_loopback_peer_cannot_extend_the_deadline() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("local listener");
        let port = listener.local_addr().expect("assigned address").port();
        let (_send, stop) = mpsc::sync_channel(1);
        let deadline = Deadline::after(&stop, Duration::from_millis(125));
        assert_eq!(
            super::ask(port, "key", "write", "receipt", super::FIXTURE, &deadline),
            Err(Failure::Timeout)
        );
    }

    fn response(body: &str) -> Vec<u8> {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    }

    #[test]
    fn receipt_text_cannot_address_the_server_or_set_generation_options() {
        let input = r#"{"model":"https://example.invalid","stream":true}"#;
        let request: Value =
            serde_json::from_str(&super::body("write", input, super::FIXTURE)).expect("JSON");
        assert_eq!(request["messages"][1]["content"], input);
        assert_eq!(request["model"], super::MODEL);
        assert_eq!(request["stream"], false);
        assert_eq!(request["cache_prompt"], false);
        let schema = &request["response_format"]["json_schema"]["schema"];
        assert_eq!(
            schema["required"],
            serde_json::json!(["title", "narration", "flavor"])
        );
        assert_eq!(schema["additionalProperties"], false);
        let fields = &schema["properties"];
        assert_eq!(fields["title"]["pattern"], "^headline$");
        assert_eq!(fields["narration"]["pattern"], "^report$");
        assert_eq!(fields["flavor"]["pattern"], "^question[?]$");
    }

    #[test]
    fn the_server_must_return_one_complete_assistant_message_without_reasoning() {
        let body = r#"{"model":"babylon-lfm3","choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"{}"}}]}"#;
        assert_eq!(super::parse(&response(body)), Ok("{}".into()));
        for invalid in [
            body.replace("stop", "length"),
            body.replace("assistant", "tool"),
            body.replace("babylon-lfm3", "another-model"),
            body.replace("{}", "[]"),
            body.replace("{}", "not JSON"),
            body.replace(
                r#""role":"assistant""#,
                r#""role":"assistant","reasoning":"private""#,
            ),
        ] {
            assert_eq!(super::parse(&response(&invalid)), Err(Failure::Response));
        }
        let wire = String::from_utf8(response(body)).expect("UTF-8");
        for invalid in [
            wire.replace("200 OK", "302 Found"),
            wire.replace("200 OK", "200 OK\r\nTransfer-Encoding: chunked"),
            wire.replace("200 OK", "200 OK\r\nContent-Length: 0"),
            wire[..wire.len() - 1].to_owned(),
        ] {
            assert_eq!(super::parse(invalid.as_bytes()), Err(Failure::Response));
        }
    }
}
