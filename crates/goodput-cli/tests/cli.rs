//! End-to-end tests of the `goodput` binary against a mock API.

use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::json;
use std::path::{Path, PathBuf};
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "gp_test_0123456789abcdef";

struct Env {
    _dir: tempfile::TempDir,
    config: PathBuf,
}

impl Env {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("goodput").join("config.toml");
        Self { _dir: dir, config }
    }

    /// The binary with a private config file and no inherited GOODPUT_* vars.
    fn cmd(&self, server: &MockServer) -> Command {
        let mut c = Command::cargo_bin("goodput").unwrap();
        for v in [
            "GOODPUT_API_KEY",
            "GOODPUT_PROFILE",
            "GOODPUT_BASE_URL",
            "GOODPUT_CONFIG",
        ] {
            c.env_remove(v);
        }
        c.env("GOODPUT_CONFIG", &self.config)
            .env("GOODPUT_BASE_URL", server.uri());
        c
    }

    fn config_text(&self) -> String {
        read(&self.config)
    }
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

async fn mock_workloads(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/v1/workloads"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "workloads": [
                {"id": "contract-review", "display_name": "Contract review", "frozen": false,
                 "last_seen_at": "2026-12-05T10:00:03Z",
                 "stats": {"window": "30d", "runs": 9210, "success_rate": 0.93,
                           "cost_usd": 812.4, "baseline_usd": 3120.0,
                           "cost_per_successful_outcome_usd": 0.095}},
                {"id": "support-bot", "frozen": true, "stats": {"runs": 0}}
            ],
            "unassigned": {"window": "30d", "requests": 41000, "cost_usd_month": 412.0,
                           "suggestions": [{"id": "sg_1", "suggested_workload_id": "billing-qa"}]}
        })))
        .mount(server)
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn workloads_list_prints_a_table() {
    let server = MockServer::start().await;
    mock_workloads(&server).await;
    let env = Env::new();
    env.cmd(&server)
        .env("GOODPUT_API_KEY", KEY)
        .args(["workloads", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("contract-review"))
        .stdout(predicate::str::contains("9,210"))
        .stdout(predicate::str::contains("93.0%"))
        .stdout(predicate::str::contains("$3,120.00"))
        .stdout(predicate::str::contains("frozen"))
        .stdout(predicate::str::contains("goodput suggestions list"));
}

#[tokio::test(flavor = "multi_thread")]
async fn workloads_list_json_is_the_raw_response() {
    let server = MockServer::start().await;
    mock_workloads(&server).await;
    let env = Env::new();
    let out = env
        .cmd(&server)
        .env("GOODPUT_API_KEY", KEY)
        .args(["--json", "workloads", "list"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["workloads"][0]["id"], "contract-review");
    assert_eq!(v["unassigned"]["requests"], 41000);
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_key_exits_3_with_hint() {
    let server = MockServer::start().await;
    let env = Env::new();
    env.cmd(&server)
        .args(["workloads", "list"])
        .assert()
        .code(3)
        .stderr(predicate::str::contains("no API key configured"))
        .stderr(predicate::str::contains("goodput auth use-key"));
}

#[tokio::test(flavor = "multi_thread")]
async fn not_found_exits_5() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/runs/run_nope"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({
            "error": {"message": "No run run_nope in your run history", "type": "not_found_error", "code": "not_found"}
        })))
        .mount(&server)
        .await;
    let env = Env::new();
    env.cmd(&server)
        .env("GOODPUT_API_KEY", KEY)
        .args(["runs", "show", "run_nope"])
        .assert()
        .code(5)
        .stderr(predicate::str::contains("Not found: No run run_nope"));
}

#[tokio::test(flavor = "multi_thread")]
async fn auth_use_key_verifies_then_saves() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/onboarding"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "object": "goodput.onboarding",
            "steps": [{"step": "signed_up", "at": "2026-12-01T00:00:00Z"}, {"step": "first_request", "at": null}]
        })))
        .expect(2)
        .mount(&server)
        .await;
    let env = Env::new();
    env.cmd(&server)
        .args(["--profile", "work", "auth", "use-key", KEY])
        .assert()
        .success()
        .stdout(predicate::str::contains("verified and saved"))
        .stdout(predicate::str::contains("\"work\""));
    let cfg = env.config_text();
    assert!(cfg.contains("[profiles.work]"), "{cfg}");
    assert!(cfg.contains(KEY), "{cfg}");

    // The saved key is used from now on.
    env.cmd(&server)
        .args(["--profile", "work", "auth", "status"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Authenticated"))
        .stdout(predicate::str::contains("yes"))
        .stdout(predicate::str::contains("1/2 steps"));
}

#[tokio::test(flavor = "multi_thread")]
async fn auth_use_key_rejects_a_bad_key_and_saves_nothing() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/onboarding"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "error": {"message": "We couldn't recognise that API key", "type": "authentication_error", "code": "invalid_api_key"}
        })))
        .mount(&server)
        .await;
    let env = Env::new();
    env.cmd(&server)
        .args(["auth", "use-key", "gp_wrong"])
        .assert()
        .code(3)
        .stderr(predicate::str::contains("rejected that key"));
    assert!(!env.config.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn auth_use_key_reads_stdin_and_logout_removes_it() {
    let server = MockServer::start().await;
    let env = Env::new();
    env.cmd(&server)
        .args(["auth", "use-key", "--no-verify"])
        .write_stdin(format!("{KEY}\n"))
        .assert()
        .success();
    assert!(env.config_text().contains(KEY));
    env.cmd(&server)
        .args(["auth", "logout"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Removed"));
    assert!(!env.config_text().contains(KEY));
}

#[tokio::test(flavor = "multi_thread")]
async fn chat_streams_text_and_prints_receipt() {
    let server = MockServer::start().await;
    let sse = concat!(
        "data: {\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"Hello, \"}}]}\n\n",
        "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"world\"},\"finish_reason\":\"stop\"}]}\n\n",
        "data: {\"choices\":[],\"goodput\":{\"receipt_id\":\"rcpt_42\"}}\n\n",
        "data: [DONE]\n\n",
    );
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(body_partial_json(json!({
            "model": "goodput/auto:cheap",
            "stream": true,
            "messages": [{"role": "user", "content": "Say hello"}]
        })))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-goodput-receipt-id", "rcpt_42")
                .insert_header("x-goodput-model", "qwen/qwen3-235b")
                .set_body_raw(sse, "text/event-stream"),
        )
        .expect(1)
        .mount(&server)
        .await;
    let env = Env::new();
    env.cmd(&server)
        .env("GOODPUT_API_KEY", KEY)
        .args(["chat", "Say hello", "--model", "goodput/auto:cheap"])
        .assert()
        .success()
        .stdout("Hello, world\n")
        .stderr(predicate::str::contains("receipt rcpt_42"))
        .stderr(predicate::str::contains("qwen/qwen3-235b"));
}

#[tokio::test(flavor = "multi_thread")]
async fn chat_json_is_not_streamed() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(body_partial_json(
            json!({"goodput": {"workload_id": "demo"}}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "c1",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "Hi"}}],
            "goodput": {"receipt_id": "rcpt_7"}
        })))
        .mount(&server)
        .await;
    let env = Env::new();
    let out = env
        .cmd(&server)
        .env("GOODPUT_API_KEY", KEY)
        .args(["--json", "chat", "hi", "--workload", "demo"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["goodput"]["receipt_id"], "rcpt_7");
    // A non-streamed request doesn't send `stream`.
    let reqs = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&reqs[0].body).unwrap();
    assert!(body.get("stream").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn keys_list_explains_session_only() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/keys"))
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({
            "error": {"message": "This is managed from the Goodput console. Sign in there to change it",
                      "type": "permission_error", "code": "forbidden"}
        })))
        .mount(&server)
        .await;
    let env = Env::new();
    env.cmd(&server)
        .env("GOODPUT_API_KEY", KEY)
        .args(["keys", "list"])
        .assert()
        .code(4)
        .stderr(predicate::str::contains(
            "isn't available with API-key auth yet",
        ))
        .stderr(predicate::str::contains("console.goodput.dev/keys"));
}

#[tokio::test(flavor = "multi_thread")]
async fn auth_login_points_to_use_key() {
    let server = MockServer::start().await;
    let env = Env::new();
    env.cmd(&server)
        .args(["auth", "login"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("coming soon"))
        .stderr(predicate::str::contains("goodput auth use-key"));
}

#[tokio::test(flavor = "multi_thread")]
async fn guards_freeze_needs_a_target() {
    let server = MockServer::start().await;
    let env = Env::new();
    env.cmd(&server)
        .env("GOODPUT_API_KEY", KEY)
        .args(["guards", "freeze", "workload"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("give the workload"));
}
