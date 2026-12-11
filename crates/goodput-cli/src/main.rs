//! `goodput`: the Goodput command line.

mod cli;
mod commands;
mod context;
mod output;

use clap::{CommandFactory, Parser};
use cli::{Cli, Command};
use context::Ctx;
use goodput_client::error::exit;
use std::fmt;
use std::process::ExitCode;

/// A failure with a chosen exit code and an optional hint.
#[derive(Debug)]
pub struct Exit {
    pub code: i32,
    pub message: String,
    pub hint: Option<String>,
}

impl Exit {
    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            hint: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl fmt::Display for Exit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Exit {}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let (code, hint) = classify(&e);
            eprintln!("error: {e}");
            if let Some(h) = hint {
                eprintln!("hint: {h}");
            }
            ExitCode::from(code as u8)
        }
    }
}

fn classify(e: &anyhow::Error) -> (i32, Option<String>) {
    if let Some(x) = e.downcast_ref::<Exit>() {
        return (x.code, x.hint.clone());
    }
    if let Some(g) = e.downcast_ref::<goodput_client::Error>() {
        return (g.exit_code(), g.hint());
    }
    (exit::FAILURE, None)
}

async fn run(cli: Cli) -> anyhow::Result<()> {
    if let Command::Completions { shell } = &cli.command {
        let mut cmd = Cli::command();
        clap_complete::generate(*shell, &mut cmd, "goodput", &mut std::io::stdout());
        return Ok(());
    }
    let mut ctx = Ctx::new(&cli)?;
    match cli.command {
        Command::Auth(c) => commands::auth::run(&mut ctx, c).await,
        Command::Workloads(c) => commands::workloads::run(&ctx, c).await,
        Command::Suggestions(c) => commands::workloads::suggestions(&ctx, c).await,
        Command::Runs(c) => commands::runs::run(&ctx, c).await,
        Command::Receipts(c) => commands::receipts::run(&ctx, c).await,
        Command::Outcomes(a) => commands::outcomes::run(&ctx, a).await,
        Command::Estimate(a) => commands::estimate::run(&ctx, a).await,
        Command::Guards(c) => commands::guards::run(&ctx, c).await,
        Command::Keys(c) => commands::keys::run(&ctx, c).await,
        Command::Billing => commands::billing::run(&ctx).await,
        Command::Chat(a) => commands::chat::run(&ctx, a).await,
        Command::Completions { .. } => unreachable!(),
    }
}
