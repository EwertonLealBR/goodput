//! Per-invocation state: config, resolved settings and the API client.

use crate::cli::Cli;
use anyhow::Result;
use goodput_client::Client;
use goodput_client::config::{Config, ENV_API_KEY, Overrides, Settings};

pub struct Ctx {
    pub json: bool,
    pub config: Config,
    pub settings: Settings,
    pub client: Client,
}

impl Ctx {
    pub fn new(cli: &Cli) -> Result<Self> {
        let config = Config::load_default()?;
        let overrides = Overrides {
            profile: cli.profile.clone().filter(|s| !s.is_empty()),
            base_url: cli.base_url.clone().filter(|s| !s.is_empty()),
            api_key: std::env::var(ENV_API_KEY)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
        };
        let settings = config.resolve(&overrides);
        let client = Client::builder()
            .base_url(&settings.base_url)
            .api_key(settings.api_key.clone())
            .user_agent(format!("goodput-cli/{}", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            json: cli.json,
            config,
            settings,
            client,
        })
    }
}
