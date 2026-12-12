//! Typed client for the [Goodput](https://goodput.dev) API.
//!
//! Goodput is an outcome router that sits upstream of OpenRouter: point an
//! OpenAI-compatible client at it, set `model` to a `goodput/auto` string,
//! and every request comes back with a receipt saying what was chosen, why,
//! and what it cost against your baseline.
//!
//! This crate is the shared building block for the `goodput` CLI and for
//! other tools that talk to the API. It provides:
//!
//! * [`config`]: profiles in `~/.config/goodput/config.toml` and the
//!   precedence rules for the API key and base URL;
//! * [`Client`]: an async HTTP client (reqwest + rustls) with typed methods
//!   for the main endpoints, plus `*_raw` variants returning the exact JSON;
//! * [`types`]: response models from the OpenAPI spec, with
//!   `serde_json::Value` fallbacks where the schema is loose;
//! * [`device`]: browser sign-in for command-line tools (the device
//!   authorization grant), reusable by any tool with its own `client` name;
//! * [`Error`]: HTTP and transport errors mapped to readable messages and
//!   stable exit codes.
//!
//! ```no_run
//! # async fn run() -> Result<(), goodput_client::Error> {
//! use goodput_client::{Client, config::{Config, Overrides}};
//!
//! let cfg = Config::load_default()?;
//! let settings = cfg.resolve(&Overrides::from_env());
//! let client = Client::from_settings(&settings)?;
//! let workloads = client.list_workloads(&Default::default()).await?;
//! for w in workloads.workloads {
//!     println!("{} {:?}", w.id, w.stats.and_then(|s| s.cost_usd));
//! }
//! # Ok(()) }
//! ```

pub mod client;
pub mod config;
pub mod device;
pub mod error;
pub mod stream;
pub mod types;

pub use client::{Client, ClientBuilder};
pub use error::{Error, Result};

/// The production API origin. Paths are appended as `/v1/...`.
pub const DEFAULT_BASE_URL: &str = "https://api.goodput.dev";

/// Where API keys are created and managed.
pub const CONSOLE_KEYS_URL: &str = "https://console.goodput.dev/keys";

/// The console origin.
pub const CONSOLE_URL: &str = "https://console.goodput.dev";
