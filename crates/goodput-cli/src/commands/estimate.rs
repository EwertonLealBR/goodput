use super::read_stdin;
use super::workloads::{print_model_mix, print_opportunities};
use crate::Exit;
use crate::cli::EstimateArgs;
use crate::context::Ctx;
use crate::output::*;
use anyhow::{Context, Result};
use goodput_client::error::exit;
use goodput_client::types::PreflightEstimate;
use serde_json::{Map, Value, json};

pub async fn run(ctx: &Ctx, a: EstimateArgs) -> Result<()> {
    let body = build_body(&a)?;
    let raw = ctx.client.preflight_estimate_raw(&body).await?;
    if ctx.json {
        print_json(&raw);
        return Ok(());
    }
    let e: PreflightEstimate = serde_json::from_value(raw)?;
    let c = e.cost.clone().unwrap_or_default();
    let rows = vec![
        ("Projected / month", usd(c.projected_monthly_usd)),
        (
            "Baseline / month",
            usd(c.projected_baseline_monthly_usd.or(c.baseline_usd)),
        ),
        ("openrouter/auto (est)", usd(c.openrouter_auto_est_usd)),
        ("Cost per success", usd(c.cost_per_successful_outcome_usd)),
        (
            "Baseline per success",
            usd(c.baseline_cost_per_successful_outcome_usd),
        ),
        ("Confidence", s(&c.confidence)),
        (
            "Basis",
            e.basis.as_ref().map(compact).unwrap_or_else(|| NONE.into()),
        ),
    ];
    println!("{}", show(&kv(&rows)));
    print_model_mix(&e.model_mix);
    print_opportunities(&e.opportunities);
    if !e.warnings.is_empty() {
        println!();
        for w in &e.warnings {
            eprintln!("warning: {}", compact(w));
        }
    }
    Ok(())
}

fn build_body(a: &EstimateArgs) -> Result<Value> {
    let mut body: Map<String, Value> = match &a.body {
        None => Map::new(),
        Some(src) => {
            let text = if src == "-" {
                read_stdin()?
            } else {
                std::fs::read_to_string(src).with_context(|| format!("reading {src}"))?
            };
            match serde_json::from_str(&text).with_context(|| format!("parsing {src}"))? {
                Value::Object(m) => m,
                _ => {
                    return Err(Exit::new(exit::USAGE, "--body must be a JSON object").into());
                }
            }
        }
    };
    let mut set = |k: &str, v: Option<Value>| {
        if let Some(v) = v {
            body.insert(k.into(), v);
        }
    };
    set("current_model", a.current_model.clone().map(Value::from));
    set("workload_id", a.workload.clone().map(Value::from));
    set("hints", a.hints.clone().map(Value::from));
    set("description", a.description.clone().map(Value::from));
    set("avg_input_tokens", a.avg_input_tokens.map(Value::from));
    set("avg_output_tokens", a.avg_output_tokens.map(Value::from));
    if let Some(path) = &a.sample {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        set("sample", Some(Value::Array(parse_samples(&text)?)));
    }
    if a.requests_per_month.is_some() || a.steps_per_run.is_some() {
        let vol = body
            .entry("volume")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or_else(|| Exit::new(exit::USAGE, "\"volume\" in --body must be an object"))?;
        if let Some(r) = a.requests_per_month {
            vol.insert("requests_per_month".into(), json!(r));
        }
        if let Some(s) = a.steps_per_run {
            vol.insert("avg_steps_per_run".into(), json!(s));
        }
    }
    Ok(Value::Object(body))
}

/// A JSON array, or JSON Lines, of `{"messages": [...]}`, message arrays or prompts.
fn parse_samples(text: &str) -> Result<Vec<Value>> {
    let items: Vec<Value> = match serde_json::from_str::<Value>(text) {
        Ok(Value::Array(a)) => a,
        Ok(v) => vec![v],
        Err(_) => text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .enumerate()
            .map(|(i, l)| serde_json::from_str(l).with_context(|| format!("sample line {}", i + 1)))
            .collect::<Result<_>>()?,
    };
    items
        .into_iter()
        .map(|v| match v {
            Value::String(p) => Ok(json!({ "messages": [{ "role": "user", "content": p }] })),
            Value::Array(msgs) => Ok(json!({ "messages": msgs })),
            Value::Object(o) if o.contains_key("messages") => Ok(Value::Object(o)),
            _ => Err(Exit::new(
                exit::USAGE,
                "each sample must be {\"messages\": [...]}, a message array or a prompt string",
            )
            .into()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_in_every_shape() {
        let arr = parse_samples(r#"["hi", [{"role":"user","content":"a"}]]"#).unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0]["messages"][0]["content"], "hi");
        let jsonl =
            parse_samples("{\"messages\":[{\"role\":\"user\",\"content\":\"x\"}]}\n\n\"y\"\n")
                .unwrap();
        assert_eq!(jsonl.len(), 2);
        assert!(parse_samples("[1]").is_err());
    }
}
