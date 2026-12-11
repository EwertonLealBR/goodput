//! Client tests against a mock Goodput API.

use goodput_client::types::{ChatMessage, ChatRequest, WorkloadsQuery};
use goodput_client::{Client, Error};
use serde_json::json;
use wiremock::matchers::{body_partial_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "gp_test_0123456789abcdef";

fn client(server: &MockServer) -> Client {
    Client::builder()
        .base_url(format!("{}/v1", server.uri()))
        .api_key(Some(KEY.into()))
        .build()
        .unwrap()
}

#[tokio::test]
async fn list_workloads_sends_key_and_query() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/workloads"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .and(query_param("window", "7d"))
        .and(query_param("profile", "all"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "workloads": [{
                "id": "contract-review",
                "display_name": "Contract review",
                "frozen": false,
                "brand_new_field": 1,
                "stats": {"window": "7d", "runs": 12, "success_rate": 0.9, "cost_usd": 1.5,
                          "trend": [null, 0.1]}
            }],
            "unassigned": {"requests": 10, "suggestions": [
                {"id": "sg_1", "suggested_workload_id": "billing-bot", "requests": 10}
            ]}
        })))
        .expect(1)
        .mount(&server)
        .await;

    let list = client(&server)
        .list_workloads(&WorkloadsQuery {
            window: Some("7d".into()),
            profile: Some("all".into()),
        })
        .await
        .unwrap();
    assert_eq!(list.workloads.len(), 1);
    let w = &list.workloads[0];
    assert_eq!(w.id, "contract-review");
    assert_eq!(w.stats.as_ref().unwrap().runs, Some(12));
    assert_eq!(w.extra["brand_new_field"], 1);
    assert_eq!(
        list.unassigned.unwrap().suggestions[0]
            .suggested_workload_id
            .as_deref(),
        Some("billing-bot")
    );
}

#[tokio::test]
async fn unauthorized_maps_to_api_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/billing"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "error": {"message": "We couldn't recognise that API key", "type": "authentication_error",
                      "param": null, "code": "invalid_api_key"}
        })))
        .mount(&server)
        .await;
    let err = client(&server).billing().await.unwrap_err();
    assert_eq!(err.status(), Some(401));
    assert_eq!(err.exit_code(), goodput_client::error::exit::AUTH);
    let Error::Api(a) = &err else {
        panic!("{err:?}")
    };
    assert_eq!(a.code.as_deref(), Some("invalid_api_key"));
    assert!(err.to_string().starts_with("Authentication failed"));
}

#[tokio::test]
async fn keys_list_with_api_key_is_session_only() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/keys"))
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({
            "error": {"message": "This is managed from the Goodput console. Sign in there to change it",
                      "type": "permission_error", "code": "forbidden"}
        })))
        .mount(&server)
        .await;
    let err = client(&server).list_keys().await.unwrap_err();
    let Error::Api(a) = &err else {
        panic!("{err:?}")
    };
    assert!(a.is_session_only());
}

#[tokio::test]
async fn ids_are_path_encoded() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/runs/run%2F1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "run_id": "run/1", "timeline": []
        })))
        .expect(1)
        .mount(&server)
        .await;
    let run = client(&server).get_run("run/1").await.unwrap();
    assert_eq!(run.summary.run_id, "run/1");
}

#[tokio::test]
async fn unfreeze_accepts_204() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/guards/unfreeze"))
        .and(body_partial_json(json!({"scope": "account"})))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    client(&server)
        .unfreeze(&goodput_client::types::FreezeRequest {
            scope: "account".into(),
            ..Default::default()
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn chat_completion_reads_receipt_headers() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(body_partial_json(json!({"model": "goodput/auto"})))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-goodput-receipt-id", "rcpt_1")
                .insert_header("x-goodput-model", "qwen/qwen3")
                .insert_header("x-goodput-cost-usd", "0.000120")
                .insert_header("x-goodput-warnings", "a,b")
                .set_body_json(json!({
                    "id": "c1", "model": "qwen/qwen3",
                    "choices": [{"index": 0, "message": {"role": "assistant", "content": "Hello"},
                                 "finish_reason": "stop"}],
                    "goodput": {"receipt_id": "rcpt_1"}
                })),
        )
        .mount(&server)
        .await;
    let req = ChatRequest::new("goodput/auto", vec![ChatMessage::new("user", "hi")]);
    let (c, h) = client(&server).chat_completion(&req).await.unwrap();
    assert_eq!(c.text(), "Hello");
    assert_eq!(h.receipt_id.as_deref(), Some("rcpt_1"));
    assert_eq!(h.cost_usd, Some(0.00012));
    assert_eq!(h.warnings, vec!["a", "b"]);
}

#[tokio::test]
async fn chat_stream_yields_chunks_and_receipt_tail() {
    let server = MockServer::start().await;
    let sse = concat!(
        "data: {\"id\":\"c\",\"object\":\"chat.completion.chunk\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"Hel\"}}]}\n\n",
        "data: {\"id\":\"c\",\"object\":\"chat.completion.chunk\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"lo\"},\"finish_reason\":\"stop\"}]}\n\n",
        "data: {\"id\":\"c\",\"object\":\"chat.completion.chunk\",\"choices\":[],\"goodput\":{\"receipt_id\":\"rcpt_9\"}}\n\n",
        "data: [DONE]\n\n",
    );
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(body_partial_json(json!({"stream": true})))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-goodput-receipt-id", "rcpt_9")
                .set_body_raw(sse, "text/event-stream"),
        )
        .mount(&server)
        .await;
    let req = ChatRequest::new("goodput/auto", vec![ChatMessage::new("user", "hi")]);
    let mut s = client(&server).chat_completion_stream(&req).await.unwrap();
    assert_eq!(s.headers.receipt_id.as_deref(), Some("rcpt_9"));
    let mut text = String::new();
    let mut tail = None;
    while let Some(c) = s.next_chunk().await {
        let c = c.unwrap();
        text.push_str(&c.delta_text());
        if let Some(g) = c.goodput {
            tail = g.receipt_id;
        }
    }
    assert_eq!(text, "Hello");
    assert_eq!(tail.as_deref(), Some("rcpt_9"));
}

#[tokio::test]
async fn unreachable_server_is_transport_error() {
    let c = Client::builder()
        .base_url("http://127.0.0.1:1")
        .api_key(Some(KEY.into()))
        .build()
        .unwrap();
    let err = c.guards().await.unwrap_err();
    assert!(matches!(err, Error::Transport { .. }), "{err:?}");
    assert_eq!(err.exit_code(), goodput_client::error::exit::UNAVAILABLE);
}
