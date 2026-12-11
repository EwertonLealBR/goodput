//! Command-line definitions.

use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

/// Goodput: route every LLM call to the cheapest model that still gets the job done,
/// with a receipt for each decision.
#[derive(Debug, Parser)]
#[command(
    name = "goodput",
    version,
    about,
    propagate_version = true,
    after_help = "Docs: https://docs.goodput.dev · Console: https://console.goodput.dev"
)]
pub struct Cli {
    /// Print the API's JSON response instead of tables.
    #[arg(long, global = true)]
    pub json: bool,

    /// Config profile to use [default: the file's default_profile, else "default"].
    #[arg(long, global = true, env = "GOODPUT_PROFILE", value_name = "NAME")]
    pub profile: Option<String>,

    /// API origin [default: https://api.goodput.dev].
    #[arg(long, global = true, env = "GOODPUT_BASE_URL", value_name = "URL")]
    pub base_url: Option<String>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Sign in (browser or API key), check or remove credentials.
    #[command(subcommand)]
    Auth(AuthCmd),
    /// Workloads: named streams of traffic, with stats, estimates and performance.
    #[command(subcommand, visible_alias = "wl")]
    Workloads(WorkloadsCmd),
    /// Suggested workloads for untagged traffic.
    #[command(subcommand)]
    Suggestions(SuggestionsCmd),
    /// Agent runs: requests grouped by `goodput.run_id`.
    #[command(subcommand)]
    Runs(RunsCmd),
    /// Per-request receipts: what was chosen, why, and what it cost.
    #[command(subcommand)]
    Receipts(ReceiptsCmd),
    /// Report whether a run or request succeeded.
    Outcomes(OutcomesArgs),
    /// Estimate cost before sending traffic (pre-flight).
    Estimate(EstimateArgs),
    /// Budgets, guards and the kill switch.
    #[command(subcommand)]
    Guards(GuardsCmd),
    /// Goodput API keys.
    #[command(subcommand)]
    Keys(KeysCmd),
    /// Outcomes, savings, usage and the estimated bill for this period.
    Billing,
    /// Send a chat completion through goodput/auto.
    Chat(ChatArgs),
    /// Print shell completions.
    Completions {
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
}

// ---------------------------------------------------------------- auth

#[derive(Debug, Subcommand)]
pub enum AuthCmd {
    /// Sign in with your browser: approve this device in the console and a new
    /// API key is saved to the profile.
    Login(LoginArgs),
    /// Save an API key to the profile, after checking it works.
    UseKey {
        /// The `gp_…` key. Omit (or pass `-`) to read it from stdin.
        key: Option<String>,
        /// Save without checking the key against the API.
        #[arg(long)]
        no_verify: bool,
    },
    /// Show the active profile, key and whether it works.
    Status,
    /// Remove the API key from the profile.
    Logout,
}

#[derive(Debug, Args)]
pub struct LoginArgs {
    /// Don't try to open a browser; just print the URL and code.
    #[arg(long)]
    pub no_browser: bool,
    /// Name for the new key [default: "goodput-cli on <hostname>"].
    #[arg(long, value_name = "NAME")]
    pub name: Option<String>,
    /// Make the new key a dev key (dev traffic: separate stats, caps and retention).
    #[arg(long)]
    pub dev: bool,
}

// ---------------------------------------------------------------- workloads

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Window {
    #[value(name = "7d")]
    D7,
    #[value(name = "30d")]
    D30,
    #[value(name = "90d")]
    D90,
}

impl Window {
    pub fn as_str(self) -> &'static str {
        match self {
            Window::D7 => "7d",
            Window::D30 => "30d",
            Window::D90 => "90d",
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Traffic {
    Prod,
    Dev,
    All,
}

impl Traffic {
    pub fn as_str(self) -> &'static str {
        match self {
            Traffic::Prod => "prod",
            Traffic::Dev => "dev",
            Traffic::All => "all",
        }
    }
}

#[derive(Debug, Args)]
pub struct WindowArgs {
    /// Time window.
    #[arg(long, short, value_enum)]
    pub window: Option<Window>,
    /// Which traffic to count [default: prod].
    #[arg(long, value_enum)]
    pub traffic: Option<Traffic>,
}

#[derive(Debug, Subcommand)]
pub enum WorkloadsCmd {
    /// List workloads with their stats.
    #[command(visible_alias = "ls")]
    List(WindowArgs),
    /// Show one workload's configuration and stats.
    Show {
        id: String,
        #[command(flatten)]
        w: WindowArgs,
    },
    /// Live estimate: cost vs your baseline and openrouter/auto, and how to save.
    Estimate {
        /// Workload id (`unassigned` for untagged traffic).
        id: String,
        #[arg(long, short, value_enum)]
        window: Option<Window>,
    },
    /// Latency, time to first token and error rate per model.
    Performance {
        id: String,
        /// Hours to look back (1 to 168).
        #[arg(long, default_value_t = 24, value_parser = clap::value_parser!(u32).range(1..=168))]
        hours: u32,
    },
}

#[derive(Debug, Subcommand)]
pub enum SuggestionsCmd {
    /// List suggested workloads for untagged traffic.
    #[command(visible_alias = "ls")]
    List,
    /// Create the suggested workload.
    Accept {
        /// Suggestion id (from `goodput suggestions list`).
        id: String,
        /// Workload id to create [default: the suggested id].
        #[arg(long)]
        workload: Option<String>,
    },
}

// ---------------------------------------------------------------- runs, receipts

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum OutcomeFilter {
    Success,
    Failure,
    Unknown,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum RunSort {
    Recent,
    Cost,
    FailedFirst,
}

#[derive(Debug, Subcommand)]
pub enum RunsCmd {
    /// Search runs, newest first.
    #[command(visible_alias = "ls")]
    List {
        /// Only this workload.
        #[arg(long)]
        workload: Option<String>,
        /// Only runs with this outcome.
        #[arg(long, value_enum)]
        outcome: Option<OutcomeFilter>,
        #[arg(long, value_enum)]
        sort: Option<RunSort>,
        /// Match part of a run id.
        #[arg(long, short)]
        query: Option<String>,
        /// Page size (1 to 200).
        #[arg(long, short = 'n', value_parser = clap::value_parser!(u32).range(1..=200))]
        limit: Option<u32>,
        /// `next_cursor` from the previous page.
        #[arg(long)]
        cursor: Option<String>,
        #[arg(long, value_enum)]
        traffic: Option<Traffic>,
    },
    /// Show a run receipt with its step timeline.
    Show { run_id: String },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ExportProfile {
    Prod,
    Dev,
}

#[derive(Debug, Subcommand)]
pub enum ReceiptsCmd {
    /// Show one receipt.
    Show { id: String },
    /// Export receipts as JSON Lines (at most 10,000 per call, 92 days per range).
    Export {
        /// Start: RFC 3339, YYYY-MM-DD, or a duration ago like 24h or 7d [default: 24h].
        #[arg(long)]
        from: Option<String>,
        /// End: same forms [default: now].
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        workload: Option<String>,
        #[arg(long, value_enum)]
        traffic: Option<ExportProfile>,
        /// Write to a file instead of stdout.
        #[arg(long, short)]
        output: Option<PathBuf>,
    },
}

// ---------------------------------------------------------------- outcomes, estimate

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum OutcomeStatus {
    Success,
    Failure,
    Unknown,
}

#[derive(Debug, Args)]
#[command(group(clap::ArgGroup::new("target").required(true).args(["run", "receipt"])))]
#[command(group(clap::ArgGroup::new("result").required(true).args(["success", "failure", "status"])))]
pub struct OutcomesArgs {
    /// The run id sent in `goodput.run_id`.
    #[arg(long)]
    pub run: Option<String>,
    /// A single request's receipt id.
    #[arg(long)]
    pub receipt: Option<String>,
    /// The work succeeded.
    #[arg(long)]
    pub success: bool,
    /// The work failed.
    #[arg(long)]
    pub failure: bool,
    #[arg(long, value_enum)]
    pub status: Option<OutcomeStatus>,
    /// Quality score from 0 to 1.
    #[arg(long)]
    pub score: Option<f64>,
    /// Short label, e.g. ticket_resolved.
    #[arg(long)]
    pub label: Option<String>,
}

#[derive(Debug, Args)]
pub struct EstimateArgs {
    /// The model you use today (the baseline), e.g. anthropic/claude-opus-5.5.
    #[arg(long, required_unless_present = "body")]
    pub current_model: Option<String>,
    /// Requests per month.
    #[arg(long, required_unless_present = "body")]
    pub requests_per_month: Option<f64>,
    /// Average steps per agent run.
    #[arg(long)]
    pub steps_per_run: Option<f64>,
    /// Workload id this traffic will use.
    #[arg(long)]
    pub workload: Option<String>,
    /// Hints, e.g. legal+batch.
    #[arg(long)]
    pub hints: Option<String>,
    /// Describe the workload instead of sending samples (lower confidence).
    #[arg(long)]
    pub description: Option<String>,
    #[arg(long)]
    pub avg_input_tokens: Option<u64>,
    #[arg(long)]
    pub avg_output_tokens: Option<u64>,
    /// Sample requests: a JSON array or JSON Lines of `{"messages": [...]}`,
    /// message arrays or plain prompt strings (up to 50 are priced, never stored).
    #[arg(long, value_name = "FILE")]
    pub sample: Option<PathBuf>,
    /// A full request body (JSON file, or `-` for stdin). Flags override its fields.
    #[arg(long, value_name = "FILE")]
    pub body: Option<String>,
}

// ---------------------------------------------------------------- guards, keys

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum FreezeScope {
    User,
    Key,
    Workload,
    Account,
}

impl FreezeScope {
    pub fn as_str(self) -> &'static str {
        match self {
            FreezeScope::User => "user",
            FreezeScope::Key => "key",
            FreezeScope::Workload => "workload",
            FreezeScope::Account => "account",
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum GuardsCmd {
    /// Guard settings, spend, active freezes and recent guard events.
    #[command(visible_alias = "ls")]
    List,
    /// Stop traffic now for a user, key, workload or the whole account.
    Freeze {
        #[arg(value_enum)]
        scope: FreezeScope,
        /// User id, key id or workload id (not needed for `account`).
        target: Option<String>,
        #[arg(long)]
        reason: Option<String>,
    },
    /// Lift a freeze.
    Unfreeze {
        #[arg(value_enum)]
        scope: FreezeScope,
        target: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum KeysCmd {
    /// List API keys (needs a console session today).
    #[command(visible_alias = "ls")]
    List,
}

// ---------------------------------------------------------------- chat

#[derive(Debug, Args)]
pub struct ChatArgs {
    /// The prompt. Omit (or pass `-`) to read it from stdin.
    pub prompt: Option<String>,
    /// Model string: goodput/auto, goodput/auto:cheap, goodput/auto|id:my-workload, a pinned model...
    #[arg(long, short, default_value = "goodput/auto")]
    pub model: String,
    /// System prompt.
    #[arg(long, short)]
    pub system: Option<String>,
    /// Workload id (sent as `goodput.workload_id`).
    #[arg(long)]
    pub workload: Option<String>,
    #[arg(long)]
    pub max_tokens: Option<u32>,
    #[arg(long)]
    pub temperature: Option<f64>,
    /// Wait for the whole answer instead of streaming it.
    #[arg(long)]
    pub no_stream: bool,
}
