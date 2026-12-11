//! Browser sign-in for command-line tools: the OAuth 2.0 device
//! authorization grant ([RFC 8628](https://www.rfc-editor.org/rfc/rfc8628)).
//!
//! 1. [`Client::device_start`] asks the API for a device code and a short
//!    user code (`POST /v1/auth/device`, no credentials).
//! 2. The tool shows the user code and the console URL; the user signs in
//!    to the console, checks the request and approves it.
//! 3. [`Client::device_poll`] polls `POST /v1/auth/device/token` until the
//!    user decides. Once approved, the API mints a new API key for the
//!    account, tagged with the tool (`client`), and returns it once.
//!
//! [`Client::device_login`] runs the whole flow, honouring the server's
//! `interval` and `slow_down`. Any tool can use it with its own `client`
//! name:
//!
//! ```no_run
//! # async fn run() -> Result<(), goodput_client::Error> {
//! use goodput_client::Client;
//! use goodput_client::device::DeviceLoginRequest;
//!
//! let client = Client::builder().build()?;
//! let req = DeviceLoginRequest::new("ultrallm").name("ultrallm on build-01");
//! let token = client
//!     .device_login(&req, |auth| {
//!         eprintln!("Open {} and enter {}", auth.verification_uri, auth.user_code);
//!     })
//!     .await?;
//! // Store token.access_token somewhere safe; it is shown only once.
//! println!("Signed in to {}", token.account.id);
//! # Ok(()) }
//! ```
//!
//! Errors keep the API's shape (`{"error": {"code", ...}}`, status 400) with
//! RFC 8628's names as `code`. `authorization_pending` and `slow_down` are
//! [`DevicePoll`] states; `expired_token`, `access_denied` and
//! `invalid_grant` become [`Error::DeviceLogin`].

use crate::client::decode;
use crate::types::{Account, ApiKey};
use crate::{Client, Error, Result};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fmt;
use std::time::{Duration, Instant};

/// The RFC 8628 grant type sent with each poll.
pub const GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:device_code";

/// The poll interval when the server doesn't give one (RFC 8628 §3.2).
pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(5);

/// How much `slow_down` adds when the server doesn't say (RFC 8628 §3.5).
const SLOW_DOWN_STEP: Duration = Duration::from_secs(5);

/// Network errors, 429s and 5xx answers in a row before polling gives up.
const MAX_TRANSIENT_FAILURES: u32 = 5;

/// What to ask for in `POST /v1/auth/device`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceLoginRequest {
    /// The tool signing in: `goodput-cli`, `ultrallm`, `lmdistill`, ...
    /// (1 to 40 of `a-z 0-9 - _ .`). Shown in the console and stored on the
    /// key.
    pub client: String,
    /// The new key's name (up to 100 characters). The API defaults it to
    /// `<client> sign-in`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The new key's traffic profile: `prod` (the API's default) or `dev`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}

impl DeviceLoginRequest {
    /// A request for `client` with the API's default name and profile.
    pub fn new(client: impl Into<String>) -> Self {
        Self {
            client: client.into(),
            name: None,
            profile: None,
        }
    }

    /// Name the key, e.g. `goodput-cli on laptop`.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Set the key's profile: `prod` or `dev`.
    pub fn profile(mut self, profile: impl Into<String>) -> Self {
        self.profile = Some(profile.into());
        self
    }
}

/// `POST /v1/auth/device`: the codes for one sign-in.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceAuthorization {
    /// The secret the tool polls with. Never show it.
    pub device_code: String,
    /// What the user checks in the console, e.g. `BCDF-GHJK`.
    pub user_code: String,
    /// The console page where the user enters the code.
    pub verification_uri: String,
    /// The same page with the code filled in.
    #[serde(default)]
    pub verification_uri_complete: Option<String>,
    /// Seconds until the codes expire (15 minutes).
    pub expires_in: u64,
    /// Seconds to wait between polls.
    #[serde(default)]
    pub interval: Option<u64>,
}

impl DeviceAuthorization {
    /// The URL to open in a browser: the one with the code filled in, if
    /// the server sent it.
    pub fn browser_url(&self) -> &str {
        self.verification_uri_complete
            .as_deref()
            .unwrap_or(&self.verification_uri)
    }
}

impl fmt::Debug for DeviceAuthorization {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceAuthorization")
            .field("device_code", &"<redacted>")
            .field("user_code", &self.user_code)
            .field("verification_uri", &self.verification_uri)
            .field("verification_uri_complete", &self.verification_uri_complete)
            .field("expires_in", &self.expires_in)
            .field("interval", &self.interval)
            .finish()
    }
}

/// A successful sign-in: the new API key, returned once.
#[derive(Clone, Serialize, Deserialize)]
pub struct DeviceToken {
    /// The `gp_…` API key. The API never shows it again.
    pub access_token: String,
    /// `Bearer`.
    #[serde(default)]
    pub token_type: Option<String>,
    /// The new key as `GET /v1/keys` lists it (with `client`).
    pub key: ApiKey,
    /// The account that approved the sign-in and owns the key.
    pub account: Account,
}

impl fmt::Debug for DeviceToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceToken")
            .field("access_token", &"<redacted>")
            .field("token_type", &self.token_type)
            .field("key", &self.key)
            .field("account", &self.account)
            .finish()
    }
}

/// One answer from `POST /v1/auth/device/token`.
#[derive(Debug, Clone)]
pub enum DevicePoll {
    /// `authorization_pending`: not decided yet. Poll again after `interval`
    /// seconds (if given).
    Pending { interval: Option<u64> },
    /// `slow_down`: polled too soon. Wait `interval` seconds (the new,
    /// longer interval) from now on.
    SlowDown { interval: Option<u64> },
    /// Approved: the new key.
    Approved(Box<DeviceToken>),
}

/// Why a device sign-in ended without a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceLoginFailure {
    /// `expired_token`: nobody approved it in time (or the local deadline
    /// passed).
    Expired,
    /// `access_denied`: the user denied it in the console.
    Denied,
    /// `invalid_grant`: unknown device code, or its key was already
    /// collected.
    InvalidGrant,
}

impl DeviceLoginFailure {
    /// The RFC 8628 error name.
    pub fn code(self) -> &'static str {
        match self {
            Self::Expired => "expired_token",
            Self::Denied => "access_denied",
            Self::InvalidGrant => "invalid_grant",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        match code {
            "expired_token" => Some(Self::Expired),
            "access_denied" => Some(Self::Denied),
            "invalid_grant" => Some(Self::InvalidGrant),
            _ => None,
        }
    }
}

impl fmt::Display for DeviceLoginFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

fn error_interval(e: &crate::error::ApiError) -> Option<u64> {
    e.body
        .as_ref()
        .and_then(|b| b.pointer("/error/interval"))
        .and_then(Value::as_u64)
}

fn is_transient(e: &Error) -> bool {
    match e {
        Error::Transport { .. } => true,
        Error::Api(a) => a.status == 429 || a.status >= 500,
        _ => false,
    }
}

impl Client {
    /// `POST /v1/auth/device` (no credentials): start a sign-in.
    pub async fn device_start(&self, req: &DeviceLoginRequest) -> Result<DeviceAuthorization> {
        let v = self
            .json(
                self.request(Method::POST, &["v1", "auth", "device"], false)?
                    .json(req),
            )
            .await?;
        decode(v)
    }

    /// `POST /v1/auth/device/token` (no credentials; the device code is the
    /// credential): poll once.
    ///
    /// `authorization_pending` and `slow_down` are `Ok`; a sign-in that
    /// expired, was denied or is unknown is [`Error::DeviceLogin`]; anything
    /// else is the usual [`Error`].
    pub async fn device_poll(&self, device_code: &str) -> Result<DevicePoll> {
        let rb = self
            .request(Method::POST, &["v1", "auth", "device", "token"], false)?
            .json(&json!({ "device_code": device_code, "grant_type": GRANT_TYPE }));
        match self.json(rb).await {
            Ok(v) => Ok(DevicePoll::Approved(Box::new(decode(v)?))),
            Err(Error::Api(e)) if e.status == 400 => match e.code.as_deref() {
                Some("authorization_pending") => Ok(DevicePoll::Pending {
                    interval: error_interval(&e),
                }),
                Some("slow_down") => Ok(DevicePoll::SlowDown {
                    interval: error_interval(&e),
                }),
                Some(code) => match DeviceLoginFailure::from_code(code) {
                    Some(failure) => Err(Error::DeviceLogin {
                        failure,
                        message: e.message.clone(),
                    }),
                    None => Err(Error::Api(e)),
                },
                None => Err(Error::Api(e)),
            },
            Err(e) => Err(e),
        }
    }

    /// Run a whole device sign-in: start it, call `on_code` once with the
    /// codes to show the user (and the URL to open), then poll until the
    /// user approves or denies it or it expires.
    ///
    /// Polling waits `interval` seconds between requests, takes the
    /// server's new interval on `slow_down` (or adds 5 seconds), and retries
    /// a few network errors, 429s and 5xx answers in a row before giving up.
    /// It stops with [`DeviceLoginFailure::Expired`] once `expires_in` has
    /// passed. Drop the future to cancel.
    pub async fn device_login<F>(&self, req: &DeviceLoginRequest, on_code: F) -> Result<DeviceToken>
    where
        F: FnOnce(&DeviceAuthorization),
    {
        let auth = self.device_start(req).await?;
        on_code(&auth);
        self.device_wait(&auth).await
    }

    /// Poll for a sign-in started with [`Client::device_start`] until it
    /// ends (see [`Client::device_login`]).
    pub async fn device_wait(&self, auth: &DeviceAuthorization) -> Result<DeviceToken> {
        let deadline = Instant::now() + Duration::from_secs(auth.expires_in);
        let mut interval = auth.interval.map_or(DEFAULT_INTERVAL, Duration::from_secs);
        let mut transient = 0;
        loop {
            tokio::time::sleep(interval).await;
            match self.device_poll(&auth.device_code).await {
                Ok(DevicePoll::Approved(t)) => return Ok(*t),
                Ok(DevicePoll::Pending { interval: i }) => {
                    transient = 0;
                    if let Some(i) = i {
                        interval = Duration::from_secs(i);
                    }
                }
                Ok(DevicePoll::SlowDown { interval: i }) => {
                    transient = 0;
                    interval = i.map_or(interval + SLOW_DOWN_STEP, Duration::from_secs);
                }
                Err(e) if is_transient(&e) && transient < MAX_TRANSIENT_FAILURES => {
                    transient += 1;
                }
                Err(e) => return Err(e),
            }
            if Instant::now() >= deadline {
                return Err(Error::DeviceLogin {
                    failure: DeviceLoginFailure::Expired,
                    message: "The sign-in code expired before it was approved".into(),
                });
            }
        }
    }
}
