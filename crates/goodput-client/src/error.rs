//! Errors, with readable messages, hints and stable process exit codes.

use crate::CONSOLE_KEYS_URL;
use crate::device::DeviceLoginFailure;
use serde_json::Value;
use std::fmt;

/// Shorthand for results from this crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Exit codes a CLI built on this crate should use. `2` is left for
/// command-line usage errors.
pub mod exit {
    pub const OK: i32 = 0;
    pub const FAILURE: i32 = 1;
    pub const USAGE: i32 = 2;
    pub const AUTH: i32 = 3;
    pub const FORBIDDEN: i32 = 4;
    pub const NOT_FOUND: i32 = 5;
    pub const LIMITED: i32 = 6;
    pub const UNAVAILABLE: i32 = 7;
}

/// Anything that can go wrong talking to the API.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The API answered with an error status.
    #[error("{0}")]
    Api(Box<ApiError>),
    /// No API key was found in the environment or the profile.
    #[error("no API key configured")]
    MissingApiKey,
    /// The request never got an HTTP answer.
    #[error("could not reach {url}: {reason}")]
    Transport { url: String, reason: String },
    /// The API answered 2xx with a body we could not read.
    #[error("unexpected response from the API: {0}")]
    Decode(String),
    /// The config file could not be read or written.
    #[error("config: {0}")]
    Config(String),
    /// The base URL isn't a usable URL.
    #[error("invalid base URL {0:?}")]
    InvalidBaseUrl(String),
    /// A device sign-in ended without a key: expired, denied, or an
    /// unknown or already used device code.
    #[error("sign-in failed: {message}")]
    DeviceLogin {
        failure: DeviceLoginFailure,
        message: String,
    },
}

/// An error answer from the API: `{"error": {"message", "type", "param", "code"}}`.
#[derive(Debug, Clone, PartialEq)]
pub struct ApiError {
    pub status: u16,
    pub code: Option<String>,
    pub kind: Option<String>,
    pub message: String,
    pub param: Option<String>,
    pub retry_after: Option<String>,
    /// The parsed body, when it was JSON.
    pub body: Option<Value>,
}

impl ApiError {
    /// Build from a status, an optional `Retry-After` and the raw body.
    pub fn from_parts(status: u16, retry_after: Option<String>, body: &[u8]) -> Self {
        let json: Option<Value> = serde_json::from_slice(body).ok();
        let err = json.as_ref().and_then(|v| v.get("error"));
        let s = |k: &str| {
            err.and_then(|e| e.get(k))
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        let message = s("message")
            .or_else(|| {
                // Some proxies answer `{"error": "text"}` or `{"message": ...}`.
                err.and_then(Value::as_str).map(str::to_string).or_else(|| {
                    json.as_ref()
                        .and_then(|v| v.get("message"))
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
            })
            .unwrap_or_else(|| {
                let text = String::from_utf8_lossy(body).trim().to_string();
                if text.is_empty() || text.len() > 300 {
                    default_reason(status).to_string()
                } else {
                    text
                }
            });
        ApiError {
            status,
            code: s("code"),
            kind: s("type"),
            message,
            param: s("param"),
            retry_after,
            body: json,
        }
    }

    /// The endpoint is managed from the console and refuses API keys.
    pub fn is_session_only(&self) -> bool {
        self.status == 403 && self.message.to_ascii_lowercase().contains("console")
    }
}

fn default_reason(status: u16) -> &'static str {
    match status {
        400 => "bad request",
        401 => "unauthorized",
        402 => "payment required",
        403 => "forbidden",
        404 => "not found",
        409 => "conflict",
        422 => "unprocessable request",
        429 => "too many requests",
        500 => "internal server error",
        502 => "bad gateway",
        503 => "service unavailable",
        504 => "gateway timeout",
        _ => "request failed",
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = &self.message;
        match self.status {
            400 | 422 => {
                write!(f, "Invalid request: {m}")?;
                if let Some(p) = &self.param {
                    write!(f, " (field: {p})")?;
                }
                Ok(())
            }
            401 => write!(f, "Authentication failed: {m}"),
            402 => write!(f, "Limit reached: {m}"),
            403 => write!(f, "Not allowed: {m}"),
            404 => write!(f, "Not found: {m}"),
            409 => write!(f, "Conflict: {m}"),
            429 => {
                write!(f, "Rate limited: {m}")?;
                if let Some(r) = &self.retry_after {
                    write!(f, " (retry after {r}s)")?;
                }
                Ok(())
            }
            s if s >= 500 => write!(f, "Goodput API error (HTTP {s}): {m}"),
            s => write!(f, "HTTP {s}: {m}"),
        }
    }
}

impl Error {
    /// The HTTP status, for API errors.
    pub fn status(&self) -> Option<u16> {
        match self {
            Error::Api(e) => Some(e.status),
            _ => None,
        }
    }

    /// The process exit code for this error (see [`exit`]).
    pub fn exit_code(&self) -> i32 {
        match self {
            Error::MissingApiKey => exit::AUTH,
            Error::Transport { .. } => exit::UNAVAILABLE,
            Error::Decode(_) | Error::Config(_) => exit::FAILURE,
            Error::InvalidBaseUrl(_) => exit::USAGE,
            Error::DeviceLogin { .. } => exit::AUTH,
            Error::Api(e) => match e.status {
                401 => exit::AUTH,
                403 => exit::FORBIDDEN,
                404 => exit::NOT_FOUND,
                402 | 429 => exit::LIMITED,
                s if s >= 500 => exit::UNAVAILABLE,
                _ => exit::FAILURE,
            },
        }
    }

    /// A suggestion for what to do next, if there is an obvious one.
    pub fn hint(&self) -> Option<String> {
        let auth = format!(
            "Run `goodput auth login`, or `goodput auth use-key <key>`, or set GOODPUT_API_KEY. Create a key at {CONSOLE_KEYS_URL}"
        );
        match self {
            Error::MissingApiKey => Some(auth),
            Error::DeviceLogin { failure, .. } => Some(
                match failure {
                    DeviceLoginFailure::Expired => {
                        "Codes are valid for 15 minutes. Start the sign-in again and approve it in the console"
                    }
                    DeviceLoginFailure::Denied => {
                        "If that was a mistake, start the sign-in again and approve it"
                    }
                    DeviceLoginFailure::InvalidGrant => "Start the sign-in again",
                }
                .into(),
            ),
            Error::Transport { .. } => {
                Some("Check your network connection, or the base URL (--base-url / GOODPUT_BASE_URL)".into())
            }
            Error::Api(e) if e.status == 401 => Some(auth),
            Error::Api(e) if e.is_session_only() => Some(format!(
                "This is managed from the Goodput console and isn't available with API-key auth yet: {}",
                crate::CONSOLE_URL
            )),
            Error::Api(e) if e.status == 404 && e.code.as_deref() == Some("not_found") => None,
            Error::Api(e) if e.status == 404 => Some(
                "The endpoint may not exist on this server. Check --base-url and that your CLI is up to date".into(),
            ),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api(status: u16, body: &str) -> Error {
        Error::Api(Box::new(ApiError::from_parts(
            status,
            None,
            body.as_bytes(),
        )))
    }

    #[test]
    fn parses_goodput_error_body() {
        let e = ApiError::from_parts(
            400,
            None,
            br#"{"error":{"message":"bad model","type":"invalid_request_error","param":"model","code":"invalid_model_string"}}"#,
        );
        assert_eq!(e.message, "bad model");
        assert_eq!(e.code.as_deref(), Some("invalid_model_string"));
        assert_eq!(e.param.as_deref(), Some("model"));
        assert_eq!(e.to_string(), "Invalid request: bad model (field: model)");
    }

    #[test]
    fn non_json_bodies_fall_back() {
        let e = ApiError::from_parts(502, None, b"");
        assert_eq!(e.message, "bad gateway");
        assert_eq!(e.to_string(), "Goodput API error (HTTP 502): bad gateway");
        let e = ApiError::from_parts(503, None, b"upstream down");
        assert_eq!(e.message, "upstream down");
        let e = ApiError::from_parts(400, None, br#"{"error":"plain"}"#);
        assert_eq!(e.message, "plain");
    }

    #[test]
    fn exit_codes() {
        assert_eq!(api(401, "{}").exit_code(), exit::AUTH);
        assert_eq!(api(403, "{}").exit_code(), exit::FORBIDDEN);
        assert_eq!(api(404, "{}").exit_code(), exit::NOT_FOUND);
        assert_eq!(api(402, "{}").exit_code(), exit::LIMITED);
        assert_eq!(api(429, "{}").exit_code(), exit::LIMITED);
        assert_eq!(api(503, "{}").exit_code(), exit::UNAVAILABLE);
        assert_eq!(api(400, "{}").exit_code(), exit::FAILURE);
        assert_eq!(Error::MissingApiKey.exit_code(), exit::AUTH);
        assert_eq!(
            Error::Transport {
                url: "x".into(),
                reason: "y".into()
            }
            .exit_code(),
            exit::UNAVAILABLE
        );
    }

    #[test]
    fn hints() {
        let unauth = api(
            401,
            r#"{"error":{"message":"We couldn't recognise that API key","code":"invalid_api_key"}}"#,
        );
        assert!(unauth.hint().unwrap().contains("auth use-key"));
        assert!(
            Error::MissingApiKey
                .hint()
                .unwrap()
                .contains("GOODPUT_API_KEY")
        );

        let session = api(
            403,
            r#"{"error":{"message":"This is managed from the Goodput console. Sign in there to change it","code":"forbidden"}}"#,
        );
        let Error::Api(ref inner) = session else {
            unreachable!()
        };
        assert!(inner.is_session_only());
        assert!(session.hint().unwrap().contains("API-key auth"));

        let scoped = api(
            403,
            r#"{"error":{"message":"This API key is limited to one workload","code":"forbidden"}}"#,
        );
        assert!(scoped.hint().is_none());
    }

    #[test]
    fn rate_limit_message_includes_retry_after() {
        let e = ApiError::from_parts(
            429,
            Some("12".into()),
            br#"{"error":{"message":"Slow down"}}"#,
        );
        assert_eq!(e.to_string(), "Rate limited: Slow down (retry after 12s)");
    }
}
