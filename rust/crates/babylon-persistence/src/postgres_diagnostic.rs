//! Secret-safe diagnostics captured at `PostgreSQL` failure boundaries.

use postgres::error::SqlState;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

/// Maximum UTF-8 byte length retained from one sanitized server message.
pub const MAX_POSTGRES_DIAGNOSTIC_MESSAGE_BYTES: usize = 256;

const MAX_ERROR_SOURCE_DEPTH: usize = 16;
const MAX_POSTGRES_DIAGNOSTIC_SCAN_BYTES: usize = MAX_POSTGRES_DIAGNOSTIC_MESSAGE_BYTES * 4;
const REDACTED: &str = "<redacted>";
const SENSITIVE_FIELD_NAMES: [&str; 10] = [
    "password", "passwd", "pwd", "dsn", "uri", "url", "token", "secret", "sslkey", "sslcert",
];

/// Stable classification of one `PostgreSQL` client or server failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostgresFailureClass {
    /// The server rejected authentication or authorization establishment.
    Authentication,
    /// The database connection could not be established or has closed.
    Reachability,
    /// A bounded client or server operation timed out.
    Timeout,
    /// The server rejected a startup setting it does not implement.
    UnsupportedStartupSetting,
    /// The server returned a structured database error.
    ServerRejected,
    /// The client failed without a server diagnostic or transport classification.
    Client,
}

/// Bounded diagnostic retained from a `postgres::Error` without connection material.
#[derive(Clone, PartialEq, Eq)]
pub struct PostgresDiagnostic {
    classification: PostgresFailureClass,
    sqlstate: Option<Box<str>>,
    message: Box<str>,
}

impl PostgresDiagnostic {
    /// Capture a stable classification and bounded safe message.
    ///
    /// Only the primary server message is considered. Detail, hint, query text,
    /// connection configuration, and the raw client error chain are never retained.
    #[must_use]
    pub fn capture(error: &postgres::Error) -> Self {
        if let Some(server) = error.as_db_error() {
            let classification = classify_server(server.code(), server.message());
            let message = match classification {
                PostgresFailureClass::Authentication => "authentication rejected".into(),
                PostgresFailureClass::UnsupportedStartupSetting => {
                    "unrecognized configuration parameter <redacted>".into()
                }
                PostgresFailureClass::Timeout => "database operation timed out".into(),
                PostgresFailureClass::ServerRejected => {
                    sanitize_server_message(server.message()).into_boxed_str()
                }
                PostgresFailureClass::Reachability | PostgresFailureClass::Client => {
                    unreachable!("server errors have a server classification")
                }
            };
            return Self {
                classification,
                sqlstate: Some(server.code().code().into()),
                message,
            };
        }

        let classification = if error_chain_has_timeout(error) {
            PostgresFailureClass::Timeout
        } else if error.is_closed() || error_chain_has_io(error) {
            PostgresFailureClass::Reachability
        } else {
            PostgresFailureClass::Client
        };
        let message = match classification {
            PostgresFailureClass::Timeout => "database operation timed out",
            PostgresFailureClass::Reachability if error.is_closed() => "database connection closed",
            PostgresFailureClass::Reachability => "database endpoint unreachable",
            PostgresFailureClass::Client => "database client rejected operation",
            PostgresFailureClass::Authentication
            | PostgresFailureClass::UnsupportedStartupSetting
            | PostgresFailureClass::ServerRejected => {
                unreachable!("client errors have a client classification")
            }
        };
        Self {
            classification,
            sqlstate: None,
            message: message.into(),
        }
    }

    /// What a server that refused with `code` and `message` leaves, without a server.
    #[cfg(test)]
    pub(crate) fn refused_by_server(code: &str, message: &str) -> Self {
        Self {
            classification: classify_server(&SqlState::from_code(code), message),
            sqlstate: Some(code.into()),
            message: message.into(),
        }
    }

    /// Return the stable failure classification.
    #[must_use]
    pub const fn classification(&self) -> PostgresFailureClass {
        self.classification
    }

    /// Return the five-character SQLSTATE when the server supplied one.
    #[must_use]
    pub fn sqlstate(&self) -> Option<&str> {
        self.sqlstate.as_deref()
    }

    /// Return the bounded sanitized diagnostic message.
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        Some(&self.message)
    }
}

impl std::fmt::Debug for PostgresDiagnostic {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        formatter
            .debug_struct("PostgresDiagnosticV1")
            .field("classification", &self.classification)
            .field("sqlstate", &self.sqlstate)
            .field("message", &self.message)
            .finish()
    }
}

fn classify_server(code: &SqlState, message: &str) -> PostgresFailureClass {
    if message.starts_with("unrecognized configuration parameter") {
        PostgresFailureClass::UnsupportedStartupSetting
    } else if code.code().starts_with("28") {
        PostgresFailureClass::Authentication
    } else if code == &SqlState::QUERY_CANCELED
        || code == &SqlState::LOCK_NOT_AVAILABLE
        || code == &SqlState::IDLE_IN_TRANSACTION_SESSION_TIMEOUT
    {
        PostgresFailureClass::Timeout
    } else {
        PostgresFailureClass::ServerRejected
    }
}

fn error_chain_has_timeout(error: &(dyn std::error::Error + 'static)) -> bool {
    error_chain_has(error, |source| {
        source
            .downcast_ref::<std::io::Error>()
            .is_some_and(|io_error| {
                matches!(
                    io_error.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                )
            })
    })
}

fn error_chain_has_io(error: &(dyn std::error::Error + 'static)) -> bool {
    error_chain_has(error, |source| {
        source.downcast_ref::<std::io::Error>().is_some()
    })
}

fn error_chain_has(
    error: &(dyn std::error::Error + 'static),
    predicate: fn(&(dyn std::error::Error + 'static)) -> bool,
) -> bool {
    let mut current = Some(error);
    for _depth in 0..MAX_ERROR_SOURCE_DEPTH {
        let Some(source) = current else {
            return false;
        };
        if predicate(source) {
            return true;
        }
        current = source.source();
    }
    false
}

fn sanitize_server_message(message: &str) -> String {
    let mut normalized = String::with_capacity(MAX_POSTGRES_DIAGNOSTIC_MESSAGE_BYTES);
    let mut quote = None;
    let mut prior_space = false;
    let mut scanned_bytes = 0_usize;

    for character in message.chars() {
        let character_bytes = character.len_utf8();
        if scanned_bytes.saturating_add(character_bytes) > MAX_POSTGRES_DIAGNOSTIC_SCAN_BYTES {
            break;
        }
        scanned_bytes += character_bytes;

        if let Some(active_quote) = quote {
            if character == active_quote {
                if normalized.len().saturating_add(character_bytes)
                    > MAX_POSTGRES_DIAGNOSTIC_MESSAGE_BYTES
                {
                    break;
                }
                normalized.push(active_quote);
                quote = None;
            }
            continue;
        }
        if matches!(character, '\'' | '"') {
            if normalized
                .len()
                .saturating_add(character_bytes)
                .saturating_add(REDACTED.len())
                > MAX_POSTGRES_DIAGNOSTIC_MESSAGE_BYTES
            {
                break;
            }
            normalized.push(character);
            normalized.push_str(REDACTED);
            quote = Some(character);
            prior_space = false;
            continue;
        }
        if character.is_control() || character.is_whitespace() {
            if !prior_space && !normalized.is_empty() {
                if normalized.len() == MAX_POSTGRES_DIAGNOSTIC_MESSAGE_BYTES {
                    break;
                }
                normalized.push(' ');
            }
            prior_space = true;
            continue;
        }
        if normalized.len().saturating_add(character_bytes) > MAX_POSTGRES_DIAGNOSTIC_MESSAGE_BYTES
        {
            break;
        }
        normalized.push(character);
        prior_space = false;
    }
    if let Some(active_quote) = quote {
        if normalized.len().saturating_add(active_quote.len_utf8())
            <= MAX_POSTGRES_DIAGNOSTIC_MESSAGE_BYTES
        {
            normalized.push(active_quote);
        }
    }

    redact_normalized_message(&normalized)
}

fn redact_normalized_message(normalized: &str) -> String {
    let tokens: Vec<&str> = normalized.split_whitespace().collect();
    let mut redacted = String::with_capacity(normalized.len());
    let mut index = 0_usize;
    while index < tokens.len() {
        let token = tokens[index];
        let lowercase = token.to_ascii_lowercase();
        if token.contains("://") {
            push_token(&mut redacted, "<redacted-uri>");
            index += 1;
        } else if is_sensitive_field_name(&lowercase)
            && tokens
                .get(index + 1)
                .is_some_and(|next| next.starts_with('='))
        {
            push_token(&mut redacted, token);
            push_token(&mut redacted, "=");
            push_token(&mut redacted, REDACTED);
            index += if tokens[index + 1] == "=" { 3 } else { 2 };
        } else if is_sensitive_assignment(&lowercase) {
            push_token(&mut redacted, REDACTED);
            index += if lowercase.ends_with('=') && index + 1 < tokens.len() {
                2
            } else {
                1
            };
        } else {
            push_token(&mut redacted, token);
            index += 1;
        }
    }
    truncate_utf8(&mut redacted, MAX_POSTGRES_DIAGNOSTIC_MESSAGE_BYTES);
    redacted
}

fn push_token(output: &mut String, token: &str) {
    if !output.is_empty() {
        output.push(' ');
    }
    output.push_str(token);
}

fn is_sensitive_field_name(token: &str) -> bool {
    SENSITIVE_FIELD_NAMES.contains(&token)
}

fn is_sensitive_assignment(token: &str) -> bool {
    SENSITIVE_FIELD_NAMES.iter().any(|field| {
        token
            .find(field)
            .is_some_and(|offset| token[offset + field.len()..].starts_with('='))
    })
}

fn truncate_utf8(value: &mut String, max_bytes: usize) {
    if value.len() <= max_bytes {
        return;
    }
    let mut boundary = max_bytes;
    while !value.is_char_boundary(boundary) {
        boundary -= 1;
    }
    value.truncate(boundary);
}

#[cfg(test)]
mod tests {
    use super::{PostgresFailureClass, SqlState, MAX_POSTGRES_DIAGNOSTIC_MESSAGE_BYTES};

    #[test]
    fn idle_timeout_is_a_timeout_but_other_transaction_refusals_are_not() {
        assert_eq!(
            super::classify_server(
                &SqlState::from_code("25P03"),
                "terminating connection due to idle-in-transaction timeout",
            ),
            PostgresFailureClass::Timeout
        );
        assert_eq!(
            super::classify_server(
                &SqlState::from_code("25P02"),
                "current transaction is aborted",
            ),
            PostgresFailureClass::ServerRejected
        );
    }

    #[test]
    fn server_message_redacts_quoted_values_sensitive_assignments_and_uri_userinfo() {
        let message = "role \"PER288_ROLE_CANARY\" password=PER288_PASSWORD_CANARY \
                       postgres://PER288_USER:PER288_URI_PASSWORD@localhost/db";
        let sanitized = super::sanitize_server_message(message);

        assert_eq!(sanitized, "role \"<redacted>\" <redacted> <redacted-uri>");
    }

    #[test]
    fn server_message_redacts_spaced_assignments_and_uris_without_userinfo() {
        let message = "password = PER288_SPACED_CANARY dsn= PER288_DSN_CANARY \
                       postgres://localhost/db?password=PER288_URI_CANARY";
        let sanitized = super::sanitize_server_message(message);

        assert_eq!(sanitized, "password = <redacted> <redacted> <redacted-uri>");
        assert!(!sanitized.contains("PER288_SPACED_CANARY"));
        assert!(!sanitized.contains("PER288_DSN_CANARY"));
        assert!(!sanitized.contains("PER288_URI_CANARY"));
    }

    #[test]
    fn server_message_is_bounded_on_a_utf8_boundary() {
        let sanitized =
            super::sanitize_server_message(&"λ".repeat(MAX_POSTGRES_DIAGNOSTIC_MESSAGE_BYTES));

        assert!(sanitized.len() <= MAX_POSTGRES_DIAGNOSTIC_MESSAGE_BYTES);
        assert!(sanitized.is_char_boundary(sanitized.len()));
    }

    #[test]
    fn server_message_scanning_is_bounded_before_redaction() {
        let message = format!(
            "{} password=PER288_BEYOND_SCAN_CANARY",
            "x".repeat(MAX_POSTGRES_DIAGNOSTIC_MESSAGE_BYTES * 64)
        );
        let sanitized = super::sanitize_server_message(&message);

        assert_eq!(sanitized.len(), MAX_POSTGRES_DIAGNOSTIC_MESSAGE_BYTES);
        assert!(!sanitized.contains("PER288_BEYOND_SCAN_CANARY"));
    }

    #[test]
    fn unterminated_quoted_value_keeps_its_original_delimiter_without_the_value() {
        assert_eq!(
            super::sanitize_server_message("role 'PER288_UNTERMINATED_CANARY"),
            "role '<redacted>'"
        );
    }
}
