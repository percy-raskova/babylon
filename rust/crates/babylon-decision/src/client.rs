//! A loopback-only client for `llama-server`'s `/v1/systemone` (ADR096: the
//! inference lane listens on loopback and nothing else). Plain HTTP/1.1 over
//! a `TcpStream`: one request, `Connection: close`, a `Content-Length` reply.

use std::io::{Error, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream};
use std::time::Duration;

use serde_json::{json, Value};

use crate::answer::{self, DecisionError, ModelPin, RecordedOdds};
use crate::menu::ActMenu;

/// Largest reply read; a choice answer is a few hundred bytes.
const MAX_REPLY_BYTES: u64 = 1 << 20;

/// A local decision server: a loopback port, how long one answer may take,
/// and the pin of what it serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemOneServer {
    pub port: u16,
    pub timeout: Duration,
    pub pin: ModelPin,
}

impl SystemOneServer {
    fn post(&self, body: &[u8]) -> Result<Value, DecisionError> {
        let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, self.port);
        let transport = |e: Error| DecisionError::Transport(e.to_string());
        let mut stream =
            TcpStream::connect_timeout(&addr.into(), self.timeout).map_err(transport)?;
        stream
            .set_read_timeout(Some(self.timeout))
            .map_err(transport)?;
        stream
            .set_write_timeout(Some(self.timeout))
            .map_err(transport)?;
        let head = format!(
            "POST /v1/systemone HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            self.port,
            body.len()
        );
        let mut request = head.into_bytes();
        request.extend_from_slice(body);
        stream.write_all(&request).map_err(transport)?;
        let mut reply = Vec::new();
        stream
            .take(MAX_REPLY_BYTES + 1)
            .read_to_end(&mut reply)
            .map_err(transport)?;
        if reply.len() as u64 > MAX_REPLY_BYTES {
            return Err(DecisionError::Transport("reply exceeds 1 MiB".to_owned()));
        }
        parse_reply(&reply)
    }
}

/// Split an HTTP/1.1 reply into status and JSON body. Chunked replies are
/// refused loudly rather than half-read.
fn parse_reply(reply: &[u8]) -> Result<Value, DecisionError> {
    let split = reply
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| DecisionError::Transport("no header terminator".to_owned()))?;
    let head = std::str::from_utf8(&reply[..split])
        .map_err(|_| DecisionError::Transport("non-utf8 headers".to_owned()))?;
    let body = &reply[split + 4..];
    let mut lines = head.split("\r\n");
    let status: u16 = lines
        .next()
        .and_then(|l| l.split(' ').nth(1))
        .and_then(|c| c.parse().ok())
        .ok_or_else(|| DecisionError::Transport("bad status line".to_owned()))?;
    let mut length = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        if name == "transfer-encoding" && value.trim().eq_ignore_ascii_case("chunked") {
            return Err(DecisionError::Transport(
                "chunked reply not supported".to_owned(),
            ));
        }
        if name == "content-length" {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let body = match length {
        Some(n) if n <= body.len() => &body[..n],
        Some(n) => {
            return Err(DecisionError::Transport(format!(
                "body {} < length {n}",
                body.len()
            )))
        }
        None => body,
    };
    if status != 200 {
        return Err(DecisionError::Status(
            status,
            String::from_utf8_lossy(body).into_owned(),
        ));
    }
    serde_json::from_slice(body).map_err(|e| DecisionError::Answer(e.to_string()))
}

/// Ask one `choice` question about one sheet (A3: each actor alone, one
/// question) and record the odds as exact masses.
///
/// # Errors
/// Any [`DecisionError`] from transport, status, answer shape or Mass.
pub fn ask_choice(
    server: &SystemOneServer,
    sheet: &Value,
    menu: &ActMenu,
    instructions: &str,
) -> Result<RecordedOdds, DecisionError> {
    let question = menu.question(instructions);
    let body = json!({"state": sheet, "questions": {"act": question}});
    let body = serde_json::to_vec(&body).map_err(|e| DecisionError::Answer(e.to_string()))?;
    let reply = server.post(&body)?;
    let act = reply
        .get("answers")
        .and_then(|a| a.get("act"))
        .ok_or_else(|| DecisionError::Answer("no answers.act".to_owned()))?;
    answer::record_odds(server.pin.clone(), sheet, &question, menu, act)
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;

    use super::*;
    use crate::menu::Act;

    fn canned_server(reply: &'static str) -> u16 {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        thread::spawn(move || {
            let (mut s, _) = listener.accept().expect("accept one");
            // Read the whole request (headers, then Content-Length bytes)
            // before replying, so the client is never reset mid-write.
            let mut got = Vec::new();
            let mut buf = [0_u8; 4096];
            loop {
                let n = s.read(&mut buf).expect("read request");
                assert!(n > 0, "client closed before the request was complete");
                got.extend_from_slice(&buf[..n]);
                let Some(end) = got.windows(4).position(|w| w == b"\r\n\r\n") else {
                    continue;
                };
                let head = String::from_utf8_lossy(&got[..end]).to_ascii_lowercase();
                let length: usize = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse().ok())
                    .expect("request carries a content length");
                if got.len() >= end + 4 + length {
                    break;
                }
            }
            s.write_all(reply.as_bytes()).expect("write reply");
        });
        port
    }

    fn server(port: u16) -> SystemOneServer {
        SystemOneServer {
            port,
            timeout: Duration::from_secs(5),
            pin: ModelPin {
                weights_sha256: "w".to_owned(),
                runtime: "r".to_owned(),
                form: "f".to_owned(),
            },
        }
    }

    fn menu() -> ActMenu {
        ActMenu::new(vec![
            Act {
                id: "visit_1".to_owned(),
                description: "Visit one".to_owned(),
            },
            Act {
                id: "wait".to_owned(),
                description: "Make no visit".to_owned(),
            },
        ])
        .expect("valid menu")
    }

    #[test]
    fn a_choice_answer_is_recorded_from_the_wire() {
        let body = r#"{"answers":{"act":{"type":"choice","choice":"visit_1","probabilities":{"visit_1":0.6,"wait":0.4}}}}"#;
        let reply: &'static str = Box::leak(
            format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len())
                .into_boxed_str(),
        );
        let rec = ask_choice(
            &server(canned_server(reply)),
            &json!({"s": 1}),
            &menu(),
            "Which?",
        )
        .expect("answer records");
        assert_eq!(rec.masses[0], ("visit_1".to_owned(), 600_000_000));
    }

    #[test]
    fn a_server_error_is_a_status_error() {
        let reply = "HTTP/1.1 400 Bad Request\r\nContent-Length: 4\r\n\r\nnope";
        let err = ask_choice(&server(canned_server(reply)), &json!({}), &menu(), "Which?")
            .expect_err("400 is refused");
        assert_eq!(err, DecisionError::Status(400, "nope".to_owned()));
    }

    #[test]
    fn a_chunked_reply_is_refused() {
        assert!(matches!(
            parse_reply(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{}\r\n0\r\n\r\n"
            ),
            Err(DecisionError::Transport(_))
        ));
    }
}
