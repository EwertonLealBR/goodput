use super::read_stdin;
use crate::Exit;
use crate::cli::ChatArgs;
use crate::context::Ctx;
use crate::output::{print_json, usd};
use anyhow::Result;
use goodput_client::error::exit;
use goodput_client::types::{ChatMessage, ChatRequest, ReceiptHeaders};
use serde_json::json;
use std::io::Write;

pub async fn run(ctx: &Ctx, a: ChatArgs) -> Result<()> {
    let prompt = match a.prompt.as_deref() {
        None | Some("-") => read_stdin()?,
        Some(p) => p.to_string(),
    };
    if prompt.trim().is_empty() {
        return Err(Exit::new(exit::USAGE, "empty prompt").into());
    }
    let mut messages = Vec::new();
    if let Some(sys) = &a.system {
        messages.push(ChatMessage::new("system", sys));
    }
    messages.push(ChatMessage::new("user", prompt));
    let mut req = ChatRequest::new(&a.model, messages);
    req.max_tokens = a.max_tokens;
    req.temperature = a.temperature;
    if let Some(w) = &a.workload {
        req.extra
            .insert("goodput".into(), json!({ "workload_id": w }));
    }

    // --json prints the whole completion object, so it doesn't stream.
    if ctx.json || a.no_stream {
        let (raw, headers) = ctx.client.chat_completion_raw(&req).await?;
        if ctx.json {
            print_json(&raw);
            return Ok(());
        }
        let c: goodput_client::types::ChatCompletion = serde_json::from_value(raw)?;
        println!("{}", c.text());
        let rid = c.goodput.and_then(|g| g.receipt_id);
        footer(&headers, rid);
        return Ok(());
    }

    let mut stream = ctx.client.chat_completion_stream(&req).await?;
    let mut out = std::io::stdout().lock();
    let mut receipt_id = None;
    let mut ended_with_newline = true;
    while let Some(chunk) = stream.next_chunk().await {
        let chunk = match chunk {
            Ok(c) => c,
            Err(e) => {
                let _ = writeln!(out);
                return Err(e.into());
            }
        };
        let text = chunk.delta_text();
        if !text.is_empty() {
            write!(out, "{text}")?;
            out.flush()?;
            ended_with_newline = text.ends_with('\n');
        }
        if let Some(g) = chunk.goodput
            && g.receipt_id.is_some()
        {
            receipt_id = g.receipt_id;
        }
    }
    if !ended_with_newline {
        writeln!(out)?;
    }
    drop(out);
    footer(&stream.headers, receipt_id);
    Ok(())
}

/// One line on stderr: the model, cost and receipt id.
fn footer(h: &ReceiptHeaders, body_receipt: Option<String>) {
    let mut parts = Vec::new();
    if let Some(m) = &h.model {
        parts.push(match &h.provider {
            Some(p) => format!("{m} via {p}"),
            None => m.clone(),
        });
    }
    if h.cost_usd.is_some() {
        let mut c = usd(h.cost_usd);
        if h.baseline_usd.is_some() {
            c.push_str(&format!(" (baseline {})", usd(h.baseline_usd)));
        }
        parts.push(c);
    }
    let rid = h.receipt_id.clone().or(body_receipt);
    if let Some(r) = &rid {
        parts.push(format!("receipt {r}"));
    }
    if !h.warnings.is_empty() {
        parts.push(format!("warnings: {}", h.warnings.join(", ")));
    }
    if !parts.is_empty() {
        eprintln!("\n[{}]", parts.join(" · "));
    }
    if let Some(r) = rid {
        eprintln!("Details: goodput receipts show {r}");
    }
}
