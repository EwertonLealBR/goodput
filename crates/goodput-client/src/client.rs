//! The HTTP client.

use crate::config::Settings;
use crate::error::ApiError;
use crate::stream::ChatStream;
use crate::types::*;
use crate::{DEFAULT_BASE_URL, Error, Result};
use reqwest::header::{ACCEPT, HeaderMap, RETRY_AFTER};
use reqwest::{Method, RequestBuilder, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::time::Duration;
use url::Url;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);

/// Builds a [`Client`].
#[derive(Debug, Clone)]
pub struct ClientBuilder {
    base_url: String,
    api_key: Option<String>,
    user_agent: String,
    timeout: Duration,
}

impl Default for ClientBuilder {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_string(),
            api_key: None,
            user_agent: format!("goodput-client/{}", env!("CARGO_PKG_VERSION")),
            timeout: DEFAULT_TIMEOUT,
        }
    }
}

impl ClientBuilder {
    /// The API origin, e.g. `https://api.goodput.dev`. A trailing `/v1` is
    /// accepted and dropped.
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into();
        self
    }

    /// The `gp_…` API key sent as the bearer token.
    pub fn api_key(mut self, key: Option<String>) -> Self {
        self.api_key = key;
        self
    }

    /// The `User-Agent` header, e.g. `goodput-cli/0.1.0`.
    pub fn user_agent(mut self, ua: impl Into<String>) -> Self {
        self.user_agent = ua.into();
        self
    }

    /// Overall request timeout (streams excepted). Default 120 s.
    pub fn timeout(mut self, t: Duration) -> Self {
        self.timeout = t;
        self
    }

    pub fn build(self) -> Result<Client> {
        let base = normalise_base(&self.base_url)?;
        let http = reqwest::Client::builder()
            .user_agent(self.user_agent)
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| Error::Config(format!("HTTP client: {e}")))?;
        Ok(Client {
            http,
            base,
            api_key: self.api_key,
            timeout: self.timeout,
        })
    }
}

fn normalise_base(raw: &str) -> Result<Url> {
    let trimmed = raw.trim().trim_end_matches('/');
    let trimmed = trimmed.strip_suffix("/v1").unwrap_or(trimmed);
    let url = Url::parse(trimmed).map_err(|_| Error::InvalidBaseUrl(raw.to_string()))?;
    if !matches!(url.scheme(), "http" | "https") || url.cannot_be_a_base() {
        return Err(Error::InvalidBaseUrl(raw.to_string()));
    }
    Ok(url)
}

/// An async client for the Goodput API.
///
/// Typed methods return models from [`crate::types`]; each has a `*_raw`
/// twin returning the response JSON unchanged (what `goodput --json` prints).
#[derive(Debug, Clone)]
pub struct Client {
    http: reqwest::Client,
    base: Url,
    api_key: Option<String>,
    timeout: Duration,
}

macro_rules! typed {
    ($(#[$m:meta])* $name:ident => $raw:ident ( $($arg:ident : $ty:ty),* ) -> $out:ty) => {
        $(#[$m])*
        pub async fn $name(&self, $($arg: $ty),*) -> Result<$out> {
            decode(self.$raw($($arg),*).await?)
        }
    };
}

impl Client {
    /// Start building a client.
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// A client for resolved [`Settings`].
    pub fn from_settings(s: &Settings) -> Result<Self> {
        Self::builder()
            .base_url(&s.base_url)
            .api_key(s.api_key.clone())
            .build()
    }

    /// The API origin requests go to.
    pub fn base_url(&self) -> &Url {
        &self.base
    }

    /// Whether an API key is set.
    pub fn has_api_key(&self) -> bool {
        self.api_key.is_some()
    }

    /// The same client with a different key.
    pub fn with_api_key(&self, key: impl Into<String>) -> Self {
        let mut c = self.clone();
        c.api_key = Some(key.into());
        c
    }

    /// The URL for path segments under the base, each percent-encoded.
    pub fn url(&self, segments: &[&str]) -> Url {
        let mut u = self.base.clone();
        {
            // `build` rejected cannot-be-a-base URLs, so this can't fail.
            let mut p = u.path_segments_mut().expect("base URL");
            p.pop_if_empty();
            p.extend(segments);
        }
        u
    }

    pub(crate) fn request(
        &self,
        method: Method,
        segments: &[&str],
        auth: bool,
    ) -> Result<RequestBuilder> {
        let mut rb = self.http.request(method, self.url(segments));
        if auth {
            let key = self.api_key.as_ref().ok_or(Error::MissingApiKey)?;
            rb = rb.bearer_auth(key);
        }
        Ok(rb)
    }

    async fn send(&self, rb: RequestBuilder, timeout: bool) -> Result<Response> {
        let rb = if timeout {
            rb.timeout(self.timeout)
        } else {
            rb
        };
        let (client, req) = rb.build_split();
        let req = req.map_err(|e| Error::Config(e.to_string()))?;
        let url = req.url().to_string();
        let resp = client.execute(req).await.map_err(|e| Error::Transport {
            url: url.clone(),
            reason: describe(&e),
        })?;
        if resp.status().is_success() {
            return Ok(resp);
        }
        let status = resp.status().as_u16();
        let retry_after = resp
            .headers()
            .get(RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let body = resp.bytes().await.unwrap_or_default();
        Err(Error::Api(Box::new(ApiError::from_parts(
            status,
            retry_after,
            &body,
        ))))
    }

    pub(crate) async fn json(&self, rb: RequestBuilder) -> Result<Value> {
        let resp = self.send(rb, true).await?;
        let url = resp.url().to_string();
        let bytes = resp.bytes().await.map_err(|e| Error::Transport {
            url,
            reason: describe(&e),
        })?;
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&bytes).map_err(|e| Error::Decode(e.to_string()))
    }

    /// `GET` an authenticated path and return the JSON.
    pub async fn get_raw(&self, segments: &[&str], query: &[(&str, String)]) -> Result<Value> {
        self.json(self.request(Method::GET, segments, true)?.query(query))
            .await
    }

    /// `POST` JSON to an authenticated path and return the JSON (`null` for
    /// an empty body such as `204`).
    pub async fn post_raw<B: Serialize + ?Sized>(
        &self,
        segments: &[&str],
        body: &B,
    ) -> Result<Value> {
        self.json(self.request(Method::POST, segments, true)?.json(body))
            .await
    }

    // ------------------------------------------------------------ account

    /// `GET /v1/onboarding`: a cheap authenticated read, used to check a key.
    pub async fn onboarding_raw(&self) -> Result<Value> {
        self.get_raw(&["v1", "onboarding"], &[]).await
    }

    /// Check the key works. Returns the onboarding steps reached.
    pub async fn verify_key(&self) -> Result<Value> {
        self.onboarding_raw().await
    }

    /// `GET /v1/me`: the account, user and key behind the credentials.
    pub async fn me_raw(&self) -> Result<Value> {
        self.get_raw(&["v1", "me"], &[]).await
    }
    typed!(
        /// `GET /v1/me`.
        me => me_raw() -> Me
    );

    // ------------------------------------------------------------ workloads

    pub async fn list_workloads_raw(&self, q: &WorkloadsQuery) -> Result<Value> {
        self.get_raw(&["v1", "workloads"], &workloads_query(q))
            .await
    }
    typed!(
        /// `GET /v1/workloads`.
        list_workloads => list_workloads_raw(q: &WorkloadsQuery) -> WorkloadList
    );

    pub async fn get_workload_raw(&self, id: &str, q: &WorkloadsQuery) -> Result<Value> {
        self.get_raw(&["v1", "workloads", id], &workloads_query(q))
            .await
    }
    typed!(
        /// `GET /v1/workloads/{id}`.
        get_workload => get_workload_raw(id: &str, q: &WorkloadsQuery) -> Workload
    );

    pub async fn workload_estimate_raw(&self, id: &str, window: Option<&str>) -> Result<Value> {
        let q = opt_pairs(&[("window", window)]);
        self.get_raw(&["v1", "workloads", id, "estimate"], &q).await
    }
    typed!(
        /// `GET /v1/workloads/{id}/estimate`.
        workload_estimate => workload_estimate_raw(id: &str, window: Option<&str>) -> LiveEstimate
    );

    pub async fn workload_performance_raw(&self, id: &str, hours: Option<u32>) -> Result<Value> {
        let q: Vec<_> = hours
            .map(|h| ("hours", h.to_string()))
            .into_iter()
            .collect();
        self.get_raw(&["v1", "workloads", id, "performance"], &q)
            .await
    }
    typed!(
        /// `GET /v1/workloads/{id}/performance?hours=`.
        workload_performance => workload_performance_raw(id: &str, hours: Option<u32>) -> Performance
    );

    pub async fn accept_suggestion_raw(&self, id: &str, workload_id: &str) -> Result<Value> {
        self.post_raw(
            &["v1", "workloads", "suggestions", id, "accept"],
            &json!({ "workload_id": workload_id }),
        )
        .await
    }
    typed!(
        /// `POST /v1/workloads/suggestions/{id}/accept`.
        accept_suggestion => accept_suggestion_raw(id: &str, workload_id: &str) -> SuggestionAccepted
    );

    // ------------------------------------------------------------ runs, receipts, outcomes

    pub async fn list_runs_raw(&self, q: &RunsQuery) -> Result<Value> {
        let mut pairs = opt_pairs(&[
            ("profile", q.profile.as_deref()),
            ("q", q.q.as_deref()),
            ("workload_id", q.workload_id.as_deref()),
            ("outcome", q.outcome.as_deref()),
            ("sort", q.sort.as_deref()),
            ("cursor", q.cursor.as_deref()),
        ]);
        if let Some(l) = q.limit {
            pairs.push(("limit", l.to_string()));
        }
        self.get_raw(&["v1", "runs"], &pairs).await
    }
    typed!(
        /// `GET /v1/runs`.
        list_runs => list_runs_raw(q: &RunsQuery) -> RunPage
    );

    pub async fn get_run_raw(&self, run_id: &str) -> Result<Value> {
        self.get_raw(&["v1", "runs", run_id], &[]).await
    }
    typed!(
        /// `GET /v1/runs/{run_id}`.
        get_run => get_run_raw(run_id: &str) -> Run
    );

    pub async fn get_receipt_raw(&self, id: &str) -> Result<Value> {
        self.get_raw(&["v1", "receipts", id], &[]).await
    }
    typed!(
        /// `GET /v1/receipts/{id}`.
        get_receipt => get_receipt_raw(id: &str) -> Receipt
    );

    /// `GET /v1/export/receipts`: JSON Lines, at most 10,000 per call.
    pub async fn export_receipts(&self, q: &ExportQuery) -> Result<ReceiptExport> {
        let mut pairs = vec![("from", q.from.clone()), ("to", q.to.clone())];
        pairs.extend(opt_pairs(&[
            ("workload", q.workload.as_deref()),
            ("profile", q.profile.as_deref()),
        ]));
        let rb = self
            .request(Method::GET, &["v1", "export", "receipts"], true)?
            .query(&pairs);
        let resp = self.send(rb, true).await?;
        let h = resp.headers().clone();
        let url = resp.url().to_string();
        let ndjson = resp.text().await.map_err(|e| Error::Transport {
            url,
            reason: describe(&e),
        })?;
        Ok(ReceiptExport {
            ndjson,
            truncated: header(&h, "x-goodput-export-truncated").as_deref() == Some("true"),
            next_from: header(&h, "x-goodput-export-next-from"),
        })
    }

    pub async fn report_outcome_raw(&self, r: &OutcomeReport) -> Result<Value> {
        self.post_raw(&["v1", "outcomes"], r).await
    }
    typed!(
        /// `POST /v1/outcomes`.
        report_outcome => report_outcome_raw(r: &OutcomeReport) -> Outcome
    );

    // ------------------------------------------------------------ estimates

    /// `POST /v1/estimate` with a `PreflightEstimateRequest` body.
    pub async fn preflight_estimate_raw(&self, body: &Value) -> Result<Value> {
        self.post_raw(&["v1", "estimate"], body).await
    }
    typed!(
        /// `POST /v1/estimate`.
        preflight_estimate => preflight_estimate_raw(body: &Value) -> PreflightEstimate
    );

    // ------------------------------------------------------------ guards

    pub async fn guards_raw(&self) -> Result<Value> {
        self.get_raw(&["v1", "guards"], &[]).await
    }
    typed!(
        /// `GET /v1/guards`.
        guards => guards_raw() -> GuardsOverview
    );

    pub async fn freeze_raw(&self, r: &FreezeRequest) -> Result<Value> {
        self.post_raw(&["v1", "guards", "freeze"], r).await
    }
    typed!(
        /// `POST /v1/guards/freeze`.
        freeze => freeze_raw(r: &FreezeRequest) -> Freeze
    );

    /// `POST /v1/guards/unfreeze` (204).
    pub async fn unfreeze(&self, r: &FreezeRequest) -> Result<()> {
        self.post_raw(&["v1", "guards", "unfreeze"], r).await?;
        Ok(())
    }

    // ------------------------------------------------------------ keys, billing

    /// `GET /v1/keys`. Console sessions only today: API keys get `403`
    /// (see [`ApiError::is_session_only`]).
    pub async fn list_keys_raw(&self) -> Result<Value> {
        self.get_raw(&["v1", "keys"], &[]).await
    }
    typed!(
        /// `GET /v1/keys`.
        list_keys => list_keys_raw() -> KeyList
    );

    pub async fn billing_raw(&self) -> Result<Value> {
        self.get_raw(&["v1", "billing"], &[]).await
    }
    typed!(
        /// `GET /v1/billing`.
        billing => billing_raw() -> Billing
    );

    // ------------------------------------------------------------ chat

    /// `POST /v1/chat/completions` without streaming. Returns the raw body
    /// and the receipt headers.
    pub async fn chat_completion_raw(&self, req: &ChatRequest) -> Result<(Value, ReceiptHeaders)> {
        let mut req = req.clone();
        req.stream = false;
        let rb = self
            .request(Method::POST, &["v1", "chat", "completions"], true)?
            .json(&req);
        let resp = self.send(rb, true).await?;
        let headers = ReceiptHeaders::from_headers(resp.headers());
        let url = resp.url().to_string();
        let v = resp
            .json::<Value>()
            .await
            .map_err(|e| Error::Decode(format!("{url}: {e}")))?;
        Ok((v, headers))
    }

    /// `POST /v1/chat/completions` without streaming.
    pub async fn chat_completion(
        &self,
        req: &ChatRequest,
    ) -> Result<(ChatCompletion, ReceiptHeaders)> {
        let (v, h) = self.chat_completion_raw(req).await?;
        Ok((decode(v)?, h))
    }

    /// `POST /v1/chat/completions` with `stream: true` (server-sent events).
    pub async fn chat_completion_stream(&self, req: &ChatRequest) -> Result<ChatStream> {
        let mut req = req.clone();
        req.stream = true;
        let rb = self
            .request(Method::POST, &["v1", "chat", "completions"], true)?
            .header(ACCEPT, "text/event-stream")
            .json(&req);
        let resp = self.send(rb, false).await?;
        let headers = ReceiptHeaders::from_headers(resp.headers());
        Ok(ChatStream::new(headers, resp))
    }
}

pub(crate) fn decode<T: DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|e| Error::Decode(e.to_string()))
}

fn workloads_query(q: &WorkloadsQuery) -> Vec<(&'static str, String)> {
    opt_pairs(&[
        ("window", q.window.as_deref()),
        ("profile", q.profile.as_deref()),
    ])
}

fn opt_pairs(pairs: &[(&'static str, Option<&str>)]) -> Vec<(&'static str, String)> {
    pairs
        .iter()
        .filter_map(|(k, v)| v.map(|v| (*k, v.to_string())))
        .collect()
}

fn header(h: &HeaderMap, k: &str) -> Option<String> {
    h.get(k).and_then(|v| v.to_str().ok()).map(str::to_string)
}

fn describe(e: &reqwest::Error) -> String {
    use std::error::Error as _;
    let mut s = if e.is_timeout() {
        "timed out".to_string()
    } else if e.is_connect() {
        "connection failed".to_string()
    } else {
        e.to_string()
    };
    let mut src = e.source();
    while let Some(inner) = src {
        s.push_str(": ");
        s.push_str(&inner.to_string());
        src = inner.source();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_url_normalisation() {
        for raw in [
            "https://api.goodput.dev",
            "https://api.goodput.dev/",
            "https://api.goodput.dev/v1",
            "https://api.goodput.dev/v1/",
        ] {
            let c = Client::builder().base_url(raw).build().unwrap();
            assert_eq!(
                c.url(&["v1", "workloads"]).as_str(),
                "https://api.goodput.dev/v1/workloads",
                "{raw}"
            );
        }
        let c = Client::builder()
            .base_url("http://localhost:8080/proxy")
            .build()
            .unwrap();
        assert_eq!(
            c.url(&["v1", "runs", "run 1/x"]).as_str(),
            "http://localhost:8080/proxy/v1/runs/run%201%2Fx"
        );
    }

    #[test]
    fn bad_base_urls() {
        for raw in ["not a url", "ftp://x", "mailto:a@b"] {
            assert!(matches!(
                Client::builder().base_url(raw).build(),
                Err(Error::InvalidBaseUrl(_))
            ));
        }
    }

    #[tokio::test]
    async fn missing_key_fails_before_sending() {
        let c = Client::builder()
            .base_url("http://127.0.0.1:9")
            .build()
            .unwrap();
        assert!(matches!(c.billing().await, Err(Error::MissingApiKey)));
    }
}
