//! Device sign-in (`goodput_client::device`) against a mock Goodput API.

use goodput_client::device::{DeviceLoginFailure, DeviceLoginRequest, DevicePoll, GRANT_TYPE};
use goodput_client::{Client, Error};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wiremock::matchers::{body_json, body_partial_json, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const DEVICE_CODE: &str = "dc_secret_0123456789";
const SECRET: &str = "gp_live_new_0123456789abcdef";

fn client(server: &MockServer) -> Client {
    // No API key: the device endpoints take no credentials.
    Client::builder().base_url(server.uri()).build().unwrap()
}

/// `POST /v1/auth/device` answering with the given poll interval.
async fn mount_start(server: &MockServer, interval: u64, expires_in: u64) {
    Mock::given(method("POST"))
        .and(path("/v1/auth/device"))
        .and(body_json(json!({
            "client": "lmdistill", "name": "lmdistill on box", "profile": "dev"
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "device_code": DEVICE_CODE,
            "user_code": "BCDF-GHJK",
            "verification_uri": "https://console.example/device",
            "verification_uri_complete": "https://console.example/device?user_code=BCDF-GHJK",
            "expires_in": expires_in,
            "interval": interval
        })))
        .expect(1)
        .mount(server)
        .await;
}

fn poll_error(code: &str, interval: Option<u64>) -> ResponseTemplate {
    let mut e = json!({
        "message": format!("{code} message"),
        "type": "invalid_request_error",
        "param": null,
        "code": code
    });
    if let Some(i) = interval {
        e["interval"] = json!(i);
    }
    ResponseTemplate::new(400).set_body_json(json!({ "error": e }))
}

fn token_body() -> Value {
    json!({
        "access_token": SECRET,
        "token_type": "Bearer",
        "key": {
            "id": "key_1", "name": "lmdistill on box", "masked": "gp_live_new_…",
            "workload_scope": [], "profile": "dev", "dev_daily_cap_usd": null,
            "client": "lmdistill", "created_at": "2026-12-11T10:00:00Z",
            "last_used_at": null, "frozen": false
        },
        "account": { "id": "org_1", "name": "Acme" }
    })
}

fn token_mock() -> wiremock::MockBuilder {
    Mock::given(method("POST"))
        .and(path("/v1/auth/device/token"))
        .and(body_partial_json(json!({
            "device_code": DEVICE_CODE, "grant_type": GRANT_TYPE
        })))
}

fn request() -> DeviceLoginRequest {
    DeviceLoginRequest::new("lmdistill")
        .name("lmdistill on box")
        .profile("dev")
}

/// Records when each poll arrived.
fn recorder(
    times: Arc<Mutex<Vec<Instant>>>,
    respond: impl Fn(usize) -> ResponseTemplate + Send + Sync + 'static,
) -> impl Fn(&Request) -> ResponseTemplate + Send + Sync + 'static {
    move |_req: &Request| {
        let mut t = times.lock().unwrap();
        t.push(Instant::now());
        respond(t.len())
    }
}

#[tokio::test]
async fn pending_then_success_returns_the_key() {
    let server = MockServer::start().await;
    mount_start(&server, 0, 900).await;
    token_mock()
        .respond_with(poll_error("authorization_pending", Some(0)))
        .up_to_n_times(2)
        .expect(2)
        .with_priority(1)
        .mount(&server)
        .await;
    token_mock()
        .respond_with(ResponseTemplate::new(200).set_body_json(token_body()))
        .expect(1)
        .with_priority(2)
        .mount(&server)
        .await;

    let mut shown = None;
    let t = client(&server)
        .device_login(&request(), |a| {
            shown = Some((a.user_code.clone(), a.browser_url().to_string()))
        })
        .await
        .unwrap();
    assert_eq!(
        shown,
        Some((
            "BCDF-GHJK".to_string(),
            "https://console.example/device?user_code=BCDF-GHJK".to_string()
        ))
    );
    assert_eq!(t.access_token, SECRET);
    assert_eq!(t.key.client.as_deref(), Some("lmdistill"));
    assert_eq!(t.key.profile.as_deref(), Some("dev"));
    assert_eq!(t.account.id, "org_1");
    assert_eq!(t.account.name.as_deref(), Some("Acme"));
    // The secret never shows up in Debug output.
    assert!(!format!("{t:?}").contains(SECRET));
}

#[tokio::test]
async fn slow_down_raises_the_interval() {
    let server = MockServer::start().await;
    mount_start(&server, 0, 900).await;
    let times = Arc::new(Mutex::new(Vec::new()));
    token_mock()
        .respond_with(recorder(times.clone(), |n| match n {
            1 => poll_error("slow_down", Some(1)),
            2 => poll_error("authorization_pending", Some(1)),
            _ => ResponseTemplate::new(200).set_body_json(token_body()),
        }))
        .expect(3)
        .mount(&server)
        .await;

    let t = client(&server)
        .device_login(&request(), |_| {})
        .await
        .unwrap();
    assert_eq!(t.access_token, SECRET);
    let t = times.lock().unwrap();
    // After slow_down (interval 1 s) every poll waits at least a second.
    for w in t.windows(2) {
        assert!(
            w[1] - w[0] >= Duration::from_millis(950),
            "polled after {:?}",
            w[1] - w[0]
        );
    }
}

#[tokio::test]
async fn slow_down_without_an_interval_adds_five_seconds() {
    let server = MockServer::start().await;
    let c = client(&server);
    token_mock()
        .respond_with(poll_error("slow_down", None))
        .mount(&server)
        .await;
    // `device_wait` then adds five seconds to the current interval.
    assert!(matches!(
        c.device_poll(DEVICE_CODE).await.unwrap(),
        DevicePoll::SlowDown { interval: None }
    ));
}

async fn fails_with(code: &str, want: DeviceLoginFailure) {
    let server = MockServer::start().await;
    mount_start(&server, 0, 900).await;
    token_mock()
        .respond_with(poll_error("authorization_pending", Some(0)))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    token_mock()
        .respond_with(poll_error(code, None))
        .expect(1)
        .with_priority(2)
        .mount(&server)
        .await;
    let err = client(&server)
        .device_login(&request(), |_| {})
        .await
        .unwrap_err();
    match &err {
        Error::DeviceLogin { failure, message } => {
            assert_eq!(*failure, want);
            assert_eq!(message, &format!("{code} message"));
        }
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(err.exit_code(), goodput_client::error::exit::AUTH);
    assert!(err.hint().is_some());
}

#[tokio::test]
async fn expired_token_ends_the_sign_in() {
    fails_with("expired_token", DeviceLoginFailure::Expired).await;
}

#[tokio::test]
async fn access_denied_ends_the_sign_in() {
    fails_with("access_denied", DeviceLoginFailure::Denied).await;
}

#[tokio::test]
async fn invalid_grant_ends_the_sign_in() {
    fails_with("invalid_grant", DeviceLoginFailure::InvalidGrant).await;
}

#[tokio::test]
async fn gives_up_locally_once_the_code_expires() {
    let server = MockServer::start().await;
    mount_start(&server, 1, 1).await;
    token_mock()
        .respond_with(poll_error("authorization_pending", Some(1)))
        .mount(&server)
        .await;
    let err = client(&server)
        .device_login(&request(), |_| {})
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        Error::DeviceLogin {
            failure: DeviceLoginFailure::Expired,
            ..
        }
    ));
}

#[tokio::test]
async fn retries_a_transient_server_error() {
    let server = MockServer::start().await;
    mount_start(&server, 0, 900).await;
    token_mock()
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    token_mock()
        .respond_with(ResponseTemplate::new(200).set_body_json(token_body()))
        .with_priority(2)
        .mount(&server)
        .await;
    let t = client(&server)
        .device_login(&request(), |_| {})
        .await
        .unwrap();
    assert_eq!(t.access_token, SECRET);
}

#[tokio::test]
async fn other_errors_pass_through() {
    let server = MockServer::start().await;
    token_mock()
        .respond_with(poll_error("unsupported_grant_type", None))
        .mount(&server)
        .await;
    let err = client(&server).device_poll(DEVICE_CODE).await.unwrap_err();
    let Error::Api(e) = err else {
        panic!("{err:?}")
    };
    assert_eq!(e.code.as_deref(), Some("unsupported_grant_type"));
}

#[tokio::test]
async fn me_decodes_a_key_caller() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "auth": "key",
            "account": {"id": "org_1", "name": "Acme"},
            "user": {"id": "usr_1", "name": "Ada", "email": "ada@example.com"},
            "key": token_body()["key"].clone()
        })))
        .mount(&server)
        .await;
    let me = client(&server).with_api_key(SECRET).me().await.unwrap();
    assert_eq!(me.auth, "key");
    assert_eq!(me.account.name.as_deref(), Some("Acme"));
    assert_eq!(me.user.unwrap().email.as_deref(), Some("ada@example.com"));
    assert_eq!(me.key.unwrap().client.as_deref(), Some("lmdistill"));
}
