use crate::cli::{OutcomeFilter, RunSort, RunsCmd};
use crate::context::Ctx;
use crate::output::*;
use anyhow::Result;
use goodput_client::types::{Run, RunOutcome, RunPage, RunsQuery};

pub async fn run(ctx: &Ctx, cmd: RunsCmd) -> Result<()> {
    let c = &ctx.client;
    match cmd {
        RunsCmd::List {
            workload,
            outcome,
            sort,
            query,
            limit,
            cursor,
            traffic,
        } => {
            let q = RunsQuery {
                profile: traffic.map(|t| t.as_str().to_string()),
                q: query,
                workload_id: workload,
                outcome: outcome.map(|o| {
                    match o {
                        OutcomeFilter::Success => "success",
                        OutcomeFilter::Failure => "failure",
                        OutcomeFilter::Unknown => "unknown",
                    }
                    .to_string()
                }),
                sort: sort.map(|s| {
                    match s {
                        RunSort::Recent => "recent",
                        RunSort::Cost => "cost",
                        RunSort::FailedFirst => "failed_first",
                    }
                    .to_string()
                }),
                cursor,
                limit,
            };
            let raw = c.list_runs_raw(&q).await?;
            if ctx.json {
                print_json(&raw);
                return Ok(());
            }
            let page: RunPage = serde_json::from_value(raw)?;
            if page.runs.is_empty() {
                println!("No runs match. Group requests into runs with `goodput.run_id`.");
                return Ok(());
            }
            let mut t = table(&[
                "run", "workload", "started", "steps", "outcome", "cost", "baseline", "saved",
            ]);
            for r in &page.runs {
                t.add_row(vec![
                    r.run_id.clone(),
                    s(&r.workload_id),
                    time(&r.started_at),
                    int(r.steps),
                    outcome_text(&r.outcome),
                    usd(r.cost_usd),
                    usd(r.baseline_usd),
                    pct(r.saving_vs_baseline_pct),
                ]);
            }
            align_right(&mut t, &[3, 5, 6, 7]);
            println!("{}", show(&t));
            if let Some(next) = page.next_cursor {
                let total = page
                    .total_estimate
                    .map(|n| format!(" of ~{}", thousands(n)))
                    .unwrap_or_default();
                eprintln!(
                    "\nShowing {}{total}. Next page: --cursor {next}",
                    page.runs.len()
                );
            }
        }
        RunsCmd::Show { run_id } => {
            let raw = c.get_run_raw(&run_id).await?;
            if ctx.json {
                print_json(&raw);
                return Ok(());
            }
            print_run(&serde_json::from_value(raw)?);
        }
    }
    Ok(())
}

fn outcome_text(o: &Option<RunOutcome>) -> String {
    match o {
        None => NONE.into(),
        Some(o) => {
            let status = o.status.clone().unwrap_or_else(|| "unknown".into());
            match &o.source {
                Some(src) if status != "unknown" => format!("{status} ({src})"),
                _ => status,
            }
        }
    }
}

fn print_run(r: &Run) {
    let h = &r.summary;
    let rows = vec![
        ("Run", h.run_id.clone()),
        ("Workload", s(&h.workload_id)),
        ("Started", time(&h.started_at)),
        ("User", s(&h.user)),
        ("Outcome", outcome_text(&h.outcome)),
        (
            "Steps",
            format!(
                "{} · {} models · {} switches · {} escalations",
                int(h.steps),
                int(h.models_used),
                int(h.switches),
                int(h.escalations)
            ),
        ),
        ("Cost", usd(h.cost_usd)),
        ("Baseline", usd(h.baseline_usd)),
        ("openrouter/auto (est)", usd(h.openrouter_auto_usd_est)),
        ("Saved vs baseline", pct(h.saving_vs_baseline_pct)),
        ("Guard events", int(h.guard_events)),
    ];
    println!("{}", show(&kv(&rows)));
    if r.timeline.is_empty() {
        return;
    }
    let mut t = table(&[
        "#", "type", "model", "latency", "cost", "baseline", "notes", "receipt",
    ]);
    for st in &r.timeline {
        let mut notes = Vec::new();
        if let Some(f) = &st.switched_from {
            notes.push(format!("switched from {f}"));
        }
        if st.escalated == Some(true) {
            notes.push("escalated".into());
        }
        if st.failover == Some(true) {
            notes.push("failover".into());
        }
        if !st.guards_triggered.is_empty() {
            notes.push(format!(
                "guards: {}",
                compact(&st.guards_triggered.clone().into())
            ));
        }
        t.add_row(vec![
            int(st.index),
            s(&st.kind),
            s(&st.model),
            ms(st.latency_ms),
            usd(st.cost_usd),
            usd(st.baseline_usd),
            if notes.is_empty() {
                NONE.into()
            } else {
                notes.join("; ")
            },
            s(&st.receipt_id),
        ]);
    }
    align_right(&mut t, &[0, 3, 4, 5]);
    println!();
    section("Timeline", &t);
}
