//! Response and request models, hand-written from the OpenAPI spec
//! (`openapi/goodput.yaml`).
//!
//! Fields are `Option` or defaulted so that a field the server drops or
//! adds doesn't break older clients. Nested objects whose schema is loose or
//! still moving are kept as [`serde_json::Value`]. Unknown top-level fields
//! land in `extra` where a struct has one.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

// ---------------------------------------------------------------- shared

/// `prod`, `dev` or `all`: which traffic a read counts.
pub type ProfileFilter = String;

/// Query for workload reads.
#[derive(Debug, Clone, Default)]
pub struct WorkloadsQuery {
    /// `7d`, `30d` (default) or `90d`.
    pub window: Option<String>,
    /// `prod` (default), `dev` or `all`.
    pub profile: Option<ProfileFilter>,
}

/// Share of requests and cost per model.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModelShare {
    pub model: String,
    #[serde(default)]
    pub share_requests: Option<f64>,
    #[serde(default)]
    pub share_cost: Option<f64>,
}

/// Shares of outcomes by how they're known.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OutcomeCoverage {
    #[serde(default)]
    pub reported: Option<f64>,
    #[serde(default)]
    pub inferred: Option<f64>,
    #[serde(default)]
    pub unknown: Option<f64>,
}

// ---------------------------------------------------------------- workloads

/// `GET /v1/workloads`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkloadList {
    #[serde(default)]
    pub workloads: Vec<Workload>,
    #[serde(default)]
    pub unassigned: Option<Unassigned>,
}

/// A workload's configuration and stats (`GET /v1/workloads/{id}`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Workload {
    pub id: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub default_hints: Option<String>,
    #[serde(default)]
    pub baseline_model: Option<String>,
    #[serde(default)]
    pub capture: Option<String>,
    #[serde(default)]
    pub explore: Option<String>,
    #[serde(default)]
    pub pin_fallback: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub last_seen_at: Option<String>,
    #[serde(default)]
    pub frozen: Option<bool>,
    #[serde(default)]
    pub policy: Option<Value>,
    #[serde(default)]
    pub budget: Option<Value>,
    #[serde(default)]
    pub guards: Option<Value>,
    #[serde(default)]
    pub outcome: Option<Value>,
    #[serde(default)]
    pub stats: Option<WorkloadStats>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A workload's stats for the window.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkloadStats {
    #[serde(default)]
    pub window: Option<String>,
    #[serde(default)]
    pub runs: Option<i64>,
    #[serde(default)]
    pub success_rate: Option<f64>,
    #[serde(default)]
    pub coverage: Option<OutcomeCoverage>,
    #[serde(default)]
    pub cost_usd: Option<f64>,
    #[serde(default)]
    pub baseline_usd: Option<f64>,
    #[serde(default)]
    pub openrouter_auto_usd_est: Option<f64>,
    #[serde(default)]
    pub saved_vs_openrouter_auto_usd_est: Option<f64>,
    #[serde(default)]
    pub cost_per_successful_outcome_usd: Option<f64>,
    #[serde(default)]
    pub cache_hit_rate: Option<f64>,
    #[serde(default)]
    pub trend: Vec<Option<f64>>,
}

/// Untagged traffic and the workloads Goodput suggests for it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Unassigned {
    #[serde(default)]
    pub window: Option<String>,
    #[serde(default)]
    pub requests: Option<i64>,
    #[serde(default)]
    pub cost_usd_month: Option<f64>,
    #[serde(default)]
    pub est_extra_saving_usd_month: Option<Range>,
    #[serde(default)]
    pub suggestions: Vec<Suggestion>,
}

/// A low/high range.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Range {
    #[serde(default)]
    pub low: Option<f64>,
    #[serde(default)]
    pub high: Option<f64>,
}

/// A suggested workload for a group of untagged requests.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Suggestion {
    pub id: String,
    #[serde(default)]
    pub suggested_workload_id: Option<String>,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub requests: Option<i64>,
    #[serde(default)]
    pub basis: Option<String>,
    #[serde(default)]
    pub how_to_tag: Option<String>,
}

/// `POST /v1/workloads/suggestions/{id}/accept`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SuggestionAccepted {
    pub workload_id: String,
    #[serde(default)]
    pub created: Option<bool>,
    #[serde(default)]
    pub next_step: Option<String>,
}

// ---------------------------------------------------------------- estimates

/// `GET /v1/workloads/{id}/estimate`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LiveEstimate {
    #[serde(default)]
    pub workload_id: Option<String>,
    #[serde(default)]
    pub window: Option<String>,
    #[serde(default)]
    pub activity: Option<Activity>,
    #[serde(default)]
    pub cost: Option<EstimateCost>,
    #[serde(default)]
    pub opportunities: Vec<Opportunity>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// What a workload did in the window.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Activity {
    #[serde(default)]
    pub requests: Option<i64>,
    #[serde(default)]
    pub runs: Option<i64>,
    #[serde(default)]
    pub tokens: Option<Value>,
    #[serde(default)]
    pub step_mix: Option<Value>,
    #[serde(default)]
    pub model_mix: Vec<ModelShare>,
    #[serde(default)]
    pub switches_per_run: Option<f64>,
    #[serde(default)]
    pub escalations_per_run: Option<f64>,
    #[serde(default)]
    pub outcomes: Option<Value>,
}

/// Cost figures shared by live and pre-flight estimates.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EstimateCost {
    #[serde(default)]
    pub actual_usd: Option<f64>,
    #[serde(default)]
    pub baseline_usd: Option<f64>,
    #[serde(default)]
    pub openrouter_auto_est_usd: Option<f64>,
    #[serde(default)]
    pub cost_per_successful_outcome_usd: Option<f64>,
    #[serde(default)]
    pub baseline_cost_per_successful_outcome_usd: Option<f64>,
    #[serde(default)]
    pub projected_monthly_usd: Option<f64>,
    #[serde(default)]
    pub projected_baseline_monthly_usd: Option<f64>,
    #[serde(default)]
    pub confidence: Option<String>,
}

/// Something that would make the workload cheaper.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Opportunity {
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub est_saving_pct: Option<f64>,
    #[serde(default)]
    pub est_saving_usd_month: Option<f64>,
    #[serde(default)]
    pub requires: Vec<String>,
}

/// `POST /v1/estimate` response.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PreflightEstimate {
    #[serde(default)]
    pub cost: Option<EstimateCost>,
    #[serde(default)]
    pub model_mix: Vec<ModelShare>,
    #[serde(default)]
    pub opportunities: Vec<Opportunity>,
    #[serde(default)]
    pub basis: Option<Value>,
    #[serde(default)]
    pub warnings: Vec<Value>,
}

// ---------------------------------------------------------------- performance

/// `GET /v1/workloads/{id}/performance`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Performance {
    #[serde(default)]
    pub workload_id: Option<String>,
    #[serde(default)]
    pub window: Option<PerformanceWindow>,
    #[serde(default)]
    pub total: Option<PerformanceStats>,
    #[serde(default)]
    pub by: Vec<PerformanceStats>,
    #[serde(default)]
    pub note: Option<String>,
}

/// The window a performance report covers.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PerformanceWindow {
    #[serde(default)]
    pub hours: Option<i64>,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
}

/// Latency, time to first token and errors for one model (or workload).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PerformanceStats {
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub workload_id: Option<String>,
    #[serde(default)]
    pub requests: Option<i64>,
    #[serde(default)]
    pub errors: Option<i64>,
    #[serde(default)]
    pub error_rate: Option<f64>,
    #[serde(default)]
    pub latency_ms: Option<Quantiles>,
    #[serde(default)]
    pub ttft_ms: Option<Quantiles>,
}

/// Mean and approximate percentiles in milliseconds.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Quantiles {
    #[serde(default)]
    pub requests: Option<i64>,
    #[serde(default)]
    pub mean: Option<f64>,
    #[serde(default)]
    pub p50: Option<f64>,
    #[serde(default)]
    pub p95: Option<f64>,
}

// ---------------------------------------------------------------- runs

/// Query for `GET /v1/runs`.
#[derive(Debug, Clone, Default)]
pub struct RunsQuery {
    pub profile: Option<ProfileFilter>,
    pub q: Option<String>,
    pub workload_id: Option<String>,
    /// `success`, `failure` or `unknown`.
    pub outcome: Option<String>,
    /// `recent` (default), `cost` or `failed_first`.
    pub sort: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

/// `GET /v1/runs`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RunPage {
    #[serde(default)]
    pub runs: Vec<RunSummary>,
    #[serde(default)]
    pub next_cursor: Option<String>,
    #[serde(default)]
    pub total_estimate: Option<i64>,
}

/// One run in a list, or the header of a run receipt.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RunSummary {
    pub run_id: String,
    #[serde(default)]
    pub workload_id: Option<String>,
    #[serde(default)]
    pub started_at: Option<String>,
    #[serde(default)]
    pub steps: Option<i64>,
    #[serde(default)]
    pub models_used: Option<i64>,
    #[serde(default)]
    pub switches: Option<i64>,
    #[serde(default)]
    pub escalations: Option<i64>,
    #[serde(default)]
    pub outcome: Option<RunOutcome>,
    #[serde(default)]
    pub cost_usd: Option<f64>,
    #[serde(default)]
    pub baseline_usd: Option<f64>,
    #[serde(default)]
    pub openrouter_auto_usd_est: Option<f64>,
    #[serde(default)]
    pub saving_vs_baseline_pct: Option<f64>,
    #[serde(default)]
    pub user: Option<String>,
    #[serde(default)]
    pub guard_events: Option<i64>,
}

/// A run's outcome.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RunOutcome {
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub score: Option<f64>,
}

/// `GET /v1/runs/{run_id}`: a run receipt.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Run {
    #[serde(flatten)]
    pub summary: RunSummary,
    #[serde(default)]
    pub timeline: Vec<RunStep>,
}

/// One step of a run.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RunStep {
    #[serde(default)]
    pub index: Option<i64>,
    #[serde(default)]
    pub receipt_id: Option<String>,
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub type_source: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub started_at: Option<String>,
    #[serde(default)]
    pub latency_ms: Option<f64>,
    #[serde(default)]
    pub cost_usd: Option<f64>,
    #[serde(default)]
    pub baseline_usd: Option<f64>,
    #[serde(default)]
    pub switched_from: Option<String>,
    #[serde(default)]
    pub escalated: Option<bool>,
    #[serde(default)]
    pub failover: Option<bool>,
    #[serde(default)]
    pub guards_triggered: Vec<Value>,
}

// ---------------------------------------------------------------- receipts

/// `GET /v1/receipts/{id}`. The receipt is large; the parts the CLI shows
/// are typed and the rest stays as JSON.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Receipt {
    pub id: String,
    #[serde(default)]
    pub created: Option<i64>,
    #[serde(default)]
    pub workload_id: Option<String>,
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub step: Option<Value>,
    #[serde(default)]
    pub chosen: Option<Chosen>,
    #[serde(default)]
    pub why: Option<Value>,
    #[serde(default)]
    pub cost: Option<ReceiptCost>,
    #[serde(default)]
    pub counterfactual: Option<Counterfactual>,
    #[serde(default)]
    pub latency: Option<Value>,
    #[serde(default)]
    pub outcome: Option<Value>,
    #[serde(default)]
    pub warnings: Vec<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The model that served a request.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Chosen {
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub reasoning_effort: Option<String>,
    #[serde(default)]
    pub selection: Option<String>,
}

/// What a request cost.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReceiptCost {
    #[serde(default)]
    pub usd: Option<f64>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub tokens: Option<Value>,
}

/// What the same work would have cost elsewhere.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Counterfactual {
    #[serde(default)]
    pub baseline_model: Option<String>,
    #[serde(default)]
    pub baseline_usd: Option<f64>,
    #[serde(default)]
    pub openrouter_auto_usd_est: Option<f64>,
    #[serde(default)]
    pub openrouter_auto_basis: Option<String>,
}

/// Query for `GET /v1/export/receipts`. Times are RFC 3339.
#[derive(Debug, Clone, Default)]
pub struct ExportQuery {
    pub from: String,
    pub to: String,
    pub workload: Option<String>,
    /// `prod` or `dev`.
    pub profile: Option<String>,
}

/// `GET /v1/export/receipts`: JSON Lines plus the paging headers.
#[derive(Debug, Clone, Default)]
pub struct ReceiptExport {
    /// One receipt per line, oldest first.
    pub ndjson: String,
    /// More receipts matched than one call returns (10,000).
    pub truncated: bool,
    /// Where to start the next call when truncated.
    pub next_from: Option<String>,
}

// ---------------------------------------------------------------- outcomes

/// `POST /v1/outcomes` body. Send `run_id` or `receipt_id`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OutcomeReport {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub receipt_id: Option<String>,
    /// `success`, `failure` or `unknown`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// `POST /v1/outcomes` response.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Outcome {
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub receipt_id: Option<String>,
    #[serde(default)]
    pub workload_id: Option<String>,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub score: Option<f64>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub recorded_at: Option<String>,
}

// ---------------------------------------------------------------- guards

/// `GET /v1/guards`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GuardsOverview {
    #[serde(default)]
    pub settings: Option<Value>,
    #[serde(default)]
    pub prohibited_content: Option<Value>,
    #[serde(default)]
    pub spend: Option<Spend>,
    #[serde(default)]
    pub freezes: Vec<Freeze>,
    #[serde(default)]
    pub events: Vec<Value>,
}

/// Spend so far.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Spend {
    #[serde(default)]
    pub month_to_date_usd: Option<f64>,
    #[serde(default)]
    pub today_usd: Option<f64>,
}

/// `POST /v1/guards/freeze` and `/unfreeze` body.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FreezeRequest {
    /// `user`, `key`, `workload` or `account`.
    pub scope: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// An active freeze.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Freeze {
    pub scope: String,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
}

// ---------------------------------------------------------------- keys

/// `GET /v1/keys`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KeyList {
    #[serde(default)]
    pub keys: Vec<ApiKey>,
}

/// A Goodput API key (never the secret).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ApiKey {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub masked: Option<String>,
    #[serde(default)]
    pub workload_scope: Vec<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub last_used_at: Option<String>,
    #[serde(default)]
    pub frozen: Option<bool>,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub dev_daily_cap_usd: Option<f64>,
    /// The tool the key was made for, e.g. `goodput-cli` for a key from
    /// `goodput auth login`; `null` for keys created in the console.
    #[serde(default)]
    pub client: Option<String>,
}

// ---------------------------------------------------------------- identity

/// The account (organisation) a key or session belongs to.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
}

/// A console user.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
}

/// `GET /v1/me`: who the credentials belong to.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Me {
    /// `key` for an API key, `session` for a console session.
    pub auth: String,
    pub account: Account,
    /// The console user: for a session, the signed-in user; for a key, the
    /// user who created or approved it, if known.
    #[serde(default)]
    pub user: Option<User>,
    /// The key making the request (`null` for a session).
    #[serde(default)]
    pub key: Option<ApiKey>,
}

// ---------------------------------------------------------------- billing

/// `GET /v1/billing`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Billing {
    #[serde(default)]
    pub period: Option<Period>,
    #[serde(default)]
    pub outcomes: Option<BillingOutcomes>,
    #[serde(default)]
    pub plan: Option<Plan>,
    #[serde(default)]
    pub usage: Option<Value>,
    #[serde(default)]
    pub estimated_invoice_usd: Option<f64>,
    #[serde(default)]
    pub lines: Vec<BillingLine>,
    #[serde(default)]
    pub invoices: Vec<Value>,
    #[serde(default)]
    pub subscription_status: Option<String>,
}

/// A billing period.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Period {
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
}

/// Outcomes and savings for the period.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BillingOutcomes {
    #[serde(default)]
    pub outcomes: Option<i64>,
    #[serde(default)]
    pub success_rate: Option<f64>,
    #[serde(default)]
    pub cost_per_successful_outcome_usd: Option<f64>,
    #[serde(default)]
    pub saved_vs_baseline_usd: Option<f64>,
    #[serde(default)]
    pub saved_vs_openrouter_auto_usd_est: Option<f64>,
    #[serde(default)]
    pub upstream_spend_usd: Option<f64>,
}

/// The plan.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Plan {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub price_usd_month: Option<f64>,
    #[serde(default)]
    pub renews_at: Option<String>,
}

/// One line of the estimated invoice.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BillingLine {
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub quantity: Option<Value>,
    #[serde(default)]
    pub amount_usd: Option<f64>,
}

// ---------------------------------------------------------------- chat

/// A chat message. `content` is a string or an array of parts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChatMessage {
    pub role: String,
    #[serde(default)]
    pub content: Value,
}

impl ChatMessage {
    pub fn new(role: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: Value::String(content.into()),
        }
    }

    /// The text of the message, joining text parts.
    pub fn text(&self) -> String {
        content_text(&self.content)
    }
}

fn content_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

/// `POST /v1/chat/completions` body. Anything not modelled goes in `extra`
/// (for example `goodput`, `tools` or `response_format`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl ChatRequest {
    pub fn new(model: impl Into<String>, messages: Vec<ChatMessage>) -> Self {
        Self {
            model: model.into(),
            messages,
            stream: false,
            max_tokens: None,
            temperature: None,
            extra: Map::new(),
        }
    }
}

/// A non-streamed chat completion.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChatCompletion {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub choices: Vec<ChatChoice>,
    #[serde(default)]
    pub usage: Option<Usage>,
    #[serde(default)]
    pub goodput: Option<GoodputMeta>,
}

impl ChatCompletion {
    /// The first choice's text.
    pub fn text(&self) -> String {
        self.choices
            .first()
            .and_then(|c| c.message.as_ref())
            .map(ChatMessage::text)
            .unwrap_or_default()
    }
}

/// One choice of a completion.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChatChoice {
    #[serde(default)]
    pub index: Option<u32>,
    #[serde(default)]
    pub message: Option<ChatMessage>,
    #[serde(default)]
    pub finish_reason: Option<String>,
}

/// Token usage.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Usage {
    #[serde(default)]
    pub prompt_tokens: Option<u64>,
    #[serde(default)]
    pub completion_tokens: Option<u64>,
    #[serde(default)]
    pub total_tokens: Option<u64>,
}

/// The `goodput` object on a completion (or the last streamed chunk).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GoodputMeta {
    #[serde(default)]
    pub receipt_id: Option<String>,
    #[serde(default)]
    pub receipt: Option<Value>,
    #[serde(default, rename = "loop")]
    pub loop_info: Option<Value>,
}

/// A streamed chunk (`chat.completion.chunk`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChatChunk {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub choices: Vec<ChunkChoice>,
    #[serde(default)]
    pub usage: Option<Usage>,
    #[serde(default)]
    pub goodput: Option<GoodputMeta>,
}

impl ChatChunk {
    /// The text delta of the first choice.
    pub fn delta_text(&self) -> String {
        self.choices
            .first()
            .and_then(|c| c.delta.as_ref())
            .and_then(|d| d.content.as_ref())
            .map(content_text)
            .unwrap_or_default()
    }
}

/// One choice of a chunk.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChunkChoice {
    #[serde(default)]
    pub index: Option<u32>,
    #[serde(default)]
    pub delta: Option<Delta>,
    #[serde(default)]
    pub finish_reason: Option<String>,
}

/// A streamed message delta.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Delta {
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub content: Option<Value>,
}

/// The `x-goodput-*` headers on every chat response, streamed or not.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReceiptHeaders {
    pub receipt_id: Option<String>,
    pub model: Option<String>,
    pub provider: Option<String>,
    pub cost_usd: Option<f64>,
    pub baseline_usd: Option<f64>,
    pub warnings: Vec<String>,
}

impl ReceiptHeaders {
    /// Read the headers from a response.
    pub fn from_headers(h: &reqwest::header::HeaderMap) -> Self {
        let get = |k: &str| {
            h.get(k)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
                .filter(|s| !s.is_empty())
        };
        Self {
            receipt_id: get("x-goodput-receipt-id"),
            model: get("x-goodput-model"),
            provider: get("x-goodput-provider"),
            cost_usd: get("x-goodput-cost-usd").and_then(|s| s.parse().ok()),
            baseline_usd: get("x-goodput-baseline-usd").and_then(|s| s.parse().ok()),
            warnings: get("x-goodput-warnings")
                .map(|s| s.split(',').map(|w| w.trim().to_string()).collect())
                .unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn run_flattens_summary_and_timeline() {
        let r: Run = serde_json::from_value(json!({
            "run_id": "run_1", "steps": 2, "cost_usd": 0.1,
            "outcome": {"status": "success", "source": "reported"},
            "timeline": [{"index": 1, "type": "plan", "model": "m"}]
        }))
        .unwrap();
        assert_eq!(r.summary.run_id, "run_1");
        assert_eq!(r.timeline.len(), 1);
        assert_eq!(r.timeline[0].kind.as_deref(), Some("plan"));
    }

    #[test]
    fn chat_request_serialises_extra_and_skips_defaults() {
        let mut r = ChatRequest::new("goodput/auto", vec![ChatMessage::new("user", "hi")]);
        r.extra
            .insert("goodput".into(), json!({"workload_id": "w"}));
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["model"], "goodput/auto");
        assert!(v.get("stream").is_none());
        assert!(v.get("max_tokens").is_none());
        assert_eq!(v["goodput"]["workload_id"], "w");
    }

    #[test]
    fn content_parts_join() {
        let m = ChatMessage {
            role: "assistant".into(),
            content: json!([{"type": "text", "text": "a"}, {"type": "text", "text": "b"}]),
        };
        assert_eq!(m.text(), "ab");
    }
}
