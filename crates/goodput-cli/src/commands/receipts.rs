use crate::Exit;
use crate::cli::{ExportProfile, ReceiptsCmd};
use crate::context::Ctx;
use crate::output::*;
use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, SecondsFormat, Utc};
use goodput_client::error::exit;
use goodput_client::types::{ExportQuery, Receipt};
use serde_json::{Value, json};

pub async fn run(ctx: &Ctx, cmd: ReceiptsCmd) -> Result<()> {
    let c = &ctx.client;
    match cmd {
        ReceiptsCmd::Show { id } => {
            let raw = c.get_receipt_raw(&id).await?;
            if ctx.json {
                print_json(&raw);
                return Ok(());
            }
            print_receipt(&serde_json::from_value(raw)?);
        }
        ReceiptsCmd::Export {
            from,
            to,
            workload,
            traffic,
            output,
        } => {
            let now = Utc::now();
            let to = match to {
                Some(t) => parse_time(&t, now)?,
                None => now,
            };
            let from = match from {
                Some(f) => parse_time(&f, now)?,
                None => to - Duration::hours(24),
            };
            let q = ExportQuery {
                from: from.to_rfc3339_opts(SecondsFormat::Secs, true),
                to: to.to_rfc3339_opts(SecondsFormat::Secs, true),
                workload,
                profile: traffic.map(|t| {
                    match t {
                        ExportProfile::Prod => "prod",
                        ExportProfile::Dev => "dev",
                    }
                    .to_string()
                }),
            };
            let export = c.export_receipts(&q).await?;
            let lines = export.ndjson.lines().filter(|l| !l.is_empty()).count();
            match &output {
                Some(path) => std::fs::write(path, &export.ndjson)?,
                None => print!("{}", export.ndjson),
            }
            if ctx.json && output.is_some() {
                print_json(&json!({
                    "receipts": lines,
                    "truncated": export.truncated,
                    "next_from": export.next_from,
                }));
            } else if let Some(path) = &output {
                eprintln!("Wrote {lines} receipts to {}", path.display());
            }
            if export.truncated {
                eprintln!(
                    "warning: more receipts match than one export returns. Continue with --from {}",
                    export.next_from.as_deref().unwrap_or("<last timestamp>")
                );
            }
        }
    }
    Ok(())
}

/// RFC 3339, `YYYY-MM-DD` (UTC midnight), or a duration ago: `30m`, `24h`, `7d`, `2w`.
pub fn parse_time(s: &str, now: DateTime<Utc>) -> Result<DateTime<Utc>> {
    let s = s.trim();
    if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        return Ok(t.with_timezone(&Utc));
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Ok(d.and_hms_opt(0, 0, 0).expect("midnight").and_utc());
    }
    if let Some(unit) = s.chars().last()
        && let Ok(n) = s[..s.len() - unit.len_utf8()].parse::<i64>()
    {
        let d = match unit {
            'm' => Some(Duration::minutes(n)),
            'h' => Some(Duration::hours(n)),
            'd' => Some(Duration::days(n)),
            'w' => Some(Duration::weeks(n)),
            _ => None,
        };
        if let Some(d) = d {
            return Ok(now - d);
        }
    }
    Err(Exit::new(
        exit::USAGE,
        format!("can't read the time {s:?}: use RFC 3339, YYYY-MM-DD, or 24h / 7d"),
    )
    .into())
}

fn print_receipt(r: &Receipt) {
    let chosen = r.chosen.clone().unwrap_or_default();
    let cost = r.cost.clone().unwrap_or_default();
    let cf = r.counterfactual.clone().unwrap_or_default();
    let created = r
        .created
        .and_then(|t| DateTime::<Utc>::from_timestamp(t, 0))
        .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|| NONE.into());
    let get = |v: &Option<Value>, k: &str| {
        v.as_ref()
            .and_then(|v| v.get(k))
            .map(compact)
            .unwrap_or_else(|| NONE.into())
    };
    let mut rows = vec![
        ("Receipt", r.id.clone()),
        ("Created", created),
        ("Workload", s(&r.workload_id)),
        ("Run", s(&r.run_id)),
        ("Profile", s(&r.profile)),
        (
            "Step",
            r.step.as_ref().map(compact).unwrap_or_else(|| NONE.into()),
        ),
        (
            "Model",
            format!(
                "{}{}",
                s(&chosen.model),
                chosen
                    .provider
                    .as_ref()
                    .map(|p| format!(" via {p}"))
                    .unwrap_or_default()
            ),
        ),
        ("Selection", s(&chosen.selection)),
        ("Cost", format!("{} ({})", usd(cost.usd), s(&cost.source))),
        (
            "Tokens",
            cost.tokens
                .as_ref()
                .map(compact)
                .unwrap_or_else(|| NONE.into()),
        ),
        (
            "Baseline",
            format!("{} on {}", usd(cf.baseline_usd), s(&cf.baseline_model)),
        ),
        (
            "openrouter/auto",
            format!(
                "{} ({})",
                usd(cf.openrouter_auto_usd_est),
                s(&cf.openrouter_auto_basis)
            ),
        ),
        ("Latency", get(&r.latency, "total_ms") + " ms total"),
        ("Outcome", get(&r.outcome, "status")),
    ];
    if let Some(why) = &r.why {
        if let Some(reasons) = why.get("reasons").and_then(Value::as_array) {
            rows.push(("Why", sentences(reasons.iter().map(compact))));
        }
        if let Some(p) = why.get("predicted_success").and_then(Value::as_f64) {
            rows.push(("Predicted success", pct(Some(p))));
        }
    }
    if !r.warnings.is_empty() {
        rows.push(("Warnings", compact(&Value::Array(r.warnings.clone()))));
    }
    println!("{}", show(&kv(&rows)));
}

/// Join reason fragments as sentences: each ends with a full stop, so
/// "a" and "b." read as "a. b." rather than running together.
fn sentences(parts: impl Iterator<Item = String>) -> String {
    parts
        .map(|p| p.trim().trim_end_matches('.').to_string())
        .filter(|p| !p.is_empty())
        .map(|p| p + ".")
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_forms() {
        let now = DateTime::parse_from_rfc3339("2026-12-11T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(
            parse_time("2026-12-01", now).unwrap().to_rfc3339(),
            "2026-12-01T00:00:00+00:00"
        );
        assert_eq!(
            parse_time("24h", now).unwrap().to_rfc3339(),
            "2026-12-10T12:00:00+00:00"
        );
        assert_eq!(
            parse_time("2026-12-05T10:00:00+01:00", now)
                .unwrap()
                .to_rfc3339(),
            "2026-12-05T09:00:00+00:00"
        );
        assert!(parse_time("yesterday", now).is_err());
        assert!(parse_time("5y", now).is_err());
    }

    #[test]
    fn reasons_read_as_sentences() {
        let parts = [
            "Read as a final step",
            "5 models fit",
            "Baseline. Cheaper later.",
            " ",
        ];
        assert_eq!(
            sentences(parts.iter().map(|s| s.to_string())),
            "Read as a final step. 5 models fit. Baseline. Cheaper later."
        );
    }
}
