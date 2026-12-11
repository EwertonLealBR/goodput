use crate::context::Ctx;
use crate::output::*;
use anyhow::Result;
use goodput_client::types::Billing;
use serde_json::Value;

pub async fn run(ctx: &Ctx) -> Result<()> {
    let raw = ctx.client.billing_raw().await?;
    if ctx.json {
        print_json(&raw);
        return Ok(());
    }
    let b: Billing = serde_json::from_value(raw)?;
    let period = b.period.clone().unwrap_or_default();
    let o = b.outcomes.clone().unwrap_or_default();
    let plan = b.plan.clone().unwrap_or_default();
    let usage = b.usage.clone().unwrap_or(Value::Null);
    let used = |k: &str| {
        let u = usage.pointer(&format!("/{k}/used")).and_then(Value::as_f64);
        let i = usage
            .pointer(&format!("/{k}/included"))
            .and_then(Value::as_f64);
        match (u, i) {
            (Some(u), Some(i)) => format!("{} of {}", human(u), human(i)),
            (Some(u), None) => human(u),
            _ => NONE.into(),
        }
    };

    let rows = vec![
        (
            "Period",
            format!("{} to {}", time(&period.start), time(&period.end)),
        ),
        ("Outcomes", int(o.outcomes)),
        ("Success rate", pct(o.success_rate)),
        ("Cost per success", usd(o.cost_per_successful_outcome_usd)),
        ("Saved vs baseline", usd(o.saved_vs_baseline_usd)),
        (
            "Saved vs openrouter/auto (est)",
            usd(o.saved_vs_openrouter_auto_usd_est),
        ),
        ("Upstream spend (OpenRouter)", usd(o.upstream_spend_usd)),
    ];
    section("This period", &kv(&rows));
    println!();
    let rows = vec![
        (
            "Plan",
            format!(
                "{} · {}/month · renews {}",
                s(&plan.name),
                usd(plan.price_usd_month),
                time(&plan.renews_at)
            ),
        ),
        ("Subscription", s(&b.subscription_status)),
        ("Routed tokens", used("routed_tokens")),
        ("Recent history (GB)", used("recent_history_gb")),
        (
            "Archive (GB)",
            usage
                .get("archive_gb")
                .and_then(Value::as_f64)
                .map(human)
                .unwrap_or_else(|| NONE.into()),
        ),
    ];
    section("Plan and usage", &kv(&rows));
    if !b.lines.is_empty() {
        let mut t = table(&["line", "quantity", "amount"]);
        for l in &b.lines {
            t.add_row(vec![
                s(&l.label),
                l.quantity
                    .as_ref()
                    .map(compact)
                    .unwrap_or_else(|| NONE.into()),
                usd(l.amount_usd),
            ]);
        }
        t.add_row(vec![
            "Estimated invoice".to_string(),
            String::new(),
            usd(b.estimated_invoice_usd),
        ]);
        align_right(&mut t, &[2]);
        println!();
        println!("{}", show(&t));
    }
    println!();
    println!("Upstream tokens are billed by OpenRouter on your own account.");
    Ok(())
}

fn human(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        thousands(x as i64)
    } else {
        format!("{x:.2}")
    }
}
