use crate::Exit;
use crate::cli::{SuggestionsCmd, WindowArgs, WorkloadsCmd};
use crate::context::Ctx;
use crate::output::*;
use anyhow::Result;
use goodput_client::error::exit;
use goodput_client::types::*;
use serde_json::Value;

fn query(w: &WindowArgs) -> WorkloadsQuery {
    WorkloadsQuery {
        window: w.window.map(|w| w.as_str().to_string()),
        profile: w.traffic.map(|t| t.as_str().to_string()),
    }
}

pub async fn run(ctx: &Ctx, cmd: WorkloadsCmd) -> Result<()> {
    let c = &ctx.client;
    match cmd {
        WorkloadsCmd::List(w) => {
            let raw = c.list_workloads_raw(&query(&w)).await?;
            if ctx.json {
                print_json(&raw);
                return Ok(());
            }
            let list: WorkloadList = serde_json::from_value(raw)?;
            print_list(&list);
        }
        WorkloadsCmd::Show { id, w } => {
            let raw = c.get_workload_raw(&id, &query(&w)).await?;
            if ctx.json {
                print_json(&raw);
                return Ok(());
            }
            print_workload(&serde_json::from_value(raw)?);
        }
        WorkloadsCmd::Estimate { id, window } => {
            let raw = c
                .workload_estimate_raw(&id, window.map(|w| w.as_str()))
                .await?;
            if ctx.json {
                print_json(&raw);
                return Ok(());
            }
            print_live_estimate(&serde_json::from_value(raw)?);
        }
        WorkloadsCmd::Performance { id, hours } => {
            let raw = c.workload_performance_raw(&id, Some(hours)).await?;
            if ctx.json {
                print_json(&raw);
                return Ok(());
            }
            print_performance(&id, &serde_json::from_value(raw)?);
        }
    }
    Ok(())
}

fn print_list(list: &WorkloadList) {
    if list.workloads.is_empty() {
        println!("No workloads yet. Tag requests with `goodput/auto|id:<name>` to create one.");
    } else {
        let mut t = table(&[
            "id",
            "name",
            "runs",
            "success",
            "cost",
            "baseline",
            "per success",
            "last seen",
            "",
        ]);
        for w in &list.workloads {
            let st = w.stats.clone().unwrap_or_default();
            t.add_row(vec![
                w.id.clone(),
                s(&w.display_name),
                int(st.runs),
                pct(st.success_rate),
                usd(st.cost_usd),
                usd(st.baseline_usd),
                usd(st.cost_per_successful_outcome_usd),
                time(&w.last_seen_at),
                if w.frozen == Some(true) {
                    "frozen".into()
                } else {
                    String::new()
                },
            ]);
        }
        align_right(&mut t, &[2, 3, 4, 5, 6]);
        println!("{}", show(&t));
    }
    if let Some(u) = &list.unassigned {
        let reqs = u.requests.unwrap_or(0);
        if reqs > 0 || !u.suggestions.is_empty() {
            println!();
            println!(
                "Unassigned ({}): {} requests, {}/month untagged.",
                u.window.as_deref().unwrap_or("30d"),
                thousands(reqs),
                usd(u.cost_usd_month)
            );
            if !u.suggestions.is_empty() {
                println!(
                    "{} suggested workload(s): run `goodput suggestions list`.",
                    u.suggestions.len()
                );
            }
        }
    }
}

fn print_workload(w: &Workload) {
    let st = w.stats.clone().unwrap_or_default();
    let cov = st.coverage.clone().unwrap_or_default();
    let opt_json = |v: &Option<Value>| v.as_ref().map(compact).unwrap_or_else(|| NONE.into());
    let rows = vec![
        ("ID", w.id.clone()),
        ("Name", s(&w.display_name)),
        ("Default hints", s(&w.default_hints)),
        ("Baseline model", s(&w.baseline_model)),
        ("Policy", opt_json(&w.policy)),
        ("Budget", opt_json(&w.budget)),
        ("Guards", opt_json(&w.guards)),
        ("Outcome signals", opt_json(&w.outcome)),
        ("Capture", s(&w.capture)),
        ("Explore", s(&w.explore)),
        ("Pin fallback", s(&w.pin_fallback)),
        ("Frozen", yes(w.frozen)),
        ("Created", time(&w.created_at)),
        ("Last seen", time(&w.last_seen_at)),
    ];
    println!("{}", show(&kv(&rows)));
    println!();
    let stats = vec![
        ("Window", s(&st.window)),
        ("Runs", int(st.runs)),
        ("Success rate", pct(st.success_rate)),
        (
            "Outcome coverage",
            format!(
                "reported {} · inferred {} · unknown {}",
                pct(cov.reported),
                pct(cov.inferred),
                pct(cov.unknown)
            ),
        ),
        ("Cost", usd(st.cost_usd)),
        ("Baseline cost", usd(st.baseline_usd)),
        ("openrouter/auto (est)", usd(st.openrouter_auto_usd_est)),
        ("Cost per success", usd(st.cost_per_successful_outcome_usd)),
        ("Cache hit rate", pct(st.cache_hit_rate)),
    ];
    section("Stats", &kv(&stats));
}

fn print_live_estimate(e: &LiveEstimate) {
    let a = e.activity.clone().unwrap_or_default();
    let c = e.cost.clone().unwrap_or_default();
    let rows = vec![
        ("Workload", s(&e.workload_id)),
        ("Window", s(&e.window)),
        ("Requests", int(a.requests)),
        ("Runs", int(a.runs)),
        (
            "Switches / run",
            a.switches_per_run
                .map(|x| format!("{x:.2}"))
                .unwrap_or_else(|| NONE.into()),
        ),
        ("Actual cost", usd(c.actual_usd)),
        ("Baseline cost", usd(c.baseline_usd)),
        ("openrouter/auto (est)", usd(c.openrouter_auto_est_usd)),
        ("Cost per success", usd(c.cost_per_successful_outcome_usd)),
        (
            "Baseline per success",
            usd(c.baseline_cost_per_successful_outcome_usd),
        ),
        ("Projected / month", usd(c.projected_monthly_usd)),
        ("Confidence", s(&c.confidence)),
    ];
    println!("{}", show(&kv(&rows)));
    print_model_mix(&a.model_mix);
    print_opportunities(&e.opportunities);
}

pub fn print_model_mix(mix: &[ModelShare]) {
    if mix.is_empty() {
        return;
    }
    let mut t = table(&["model", "requests", "cost"]);
    for m in mix {
        t.add_row(vec![
            m.model.clone(),
            pct(m.share_requests),
            pct(m.share_cost),
        ]);
    }
    align_right(&mut t, &[1, 2]);
    println!();
    section("Model mix", &t);
}

pub fn print_opportunities(ops: &[Opportunity]) {
    if ops.is_empty() {
        return;
    }
    let mut t = table(&["opportunity", "saving", "per month", "reason"]);
    for o in ops {
        t.add_row(vec![
            s(&o.kind),
            pct(o.est_saving_pct),
            usd(o.est_saving_usd_month),
            s(&o.reason),
        ]);
    }
    align_right(&mut t, &[1, 2]);
    println!();
    section("Opportunities", &t);
}

fn print_performance(id: &str, p: &Performance) {
    let hours = p
        .window
        .as_ref()
        .and_then(|w| w.hours)
        .map(|h| format!("last {h}h"))
        .unwrap_or_default();
    println!("Performance for {id} ({hours})");
    if p.by.is_empty() {
        println!("No requests in this window.");
        return;
    }
    let mut t = table(&[
        "model", "requests", "errors", "p50", "p95", "ttft p50", "ttft p95",
    ]);
    let mut rows: Vec<&PerformanceStats> = p.by.iter().collect();
    if let Some(total) = &p.total {
        rows.push(total);
    }
    for (i, r) in rows.iter().enumerate() {
        let lat = r.latency_ms.clone().unwrap_or_default();
        let ttft = r.ttft_ms.clone().unwrap_or_default();
        let name = if i == p.by.len() {
            "TOTAL".to_string()
        } else {
            r.model.clone().unwrap_or_else(|| NONE.into())
        };
        t.add_row(vec![
            name,
            int(r.requests),
            pct(r.error_rate),
            ms(lat.p50),
            ms(lat.p95),
            ms(ttft.p50),
            ms(ttft.p95),
        ]);
    }
    align_right(&mut t, &[1, 2, 3, 4, 5, 6]);
    println!("{}", show(&t));
}

// ---------------------------------------------------------------- suggestions

pub async fn suggestions(ctx: &Ctx, cmd: SuggestionsCmd) -> Result<()> {
    let c = &ctx.client;
    match cmd {
        SuggestionsCmd::List => {
            let raw = c.list_workloads_raw(&WorkloadsQuery::default()).await?;
            let list: WorkloadList = serde_json::from_value(raw.clone())?;
            let sugg = list.unassigned.map(|u| u.suggestions).unwrap_or_default();
            if ctx.json {
                print_json(&serde_json::to_value(&sugg)?);
                return Ok(());
            }
            if sugg.is_empty() {
                println!(
                    "No suggestions. Untagged traffic is grouped into suggestions once there's enough of it."
                );
                return Ok(());
            }
            let mut t = table(&["id", "suggested workload", "domain", "requests", "tag with"]);
            for g in &sugg {
                t.add_row(vec![
                    g.id.clone(),
                    s(&g.suggested_workload_id),
                    s(&g.domain),
                    int(g.requests),
                    s(&g.how_to_tag),
                ]);
            }
            align_right(&mut t, &[3]);
            println!("{}", show(&t));
        }
        SuggestionsCmd::Accept { id, workload } => {
            let workload = match workload {
                Some(w) => w,
                None => {
                    let list = c.list_workloads(&WorkloadsQuery::default()).await?;
                    list.unassigned
                        .and_then(|u| u.suggestions.into_iter().find(|g| g.id == id))
                        .and_then(|g| g.suggested_workload_id)
                        .ok_or_else(|| {
                            Exit::new(exit::NOT_FOUND, format!("no suggestion with id {id:?}"))
                                .hint("See `goodput suggestions list`, or pass --workload <id>")
                        })?
                }
            };
            let raw = c.accept_suggestion_raw(&id, &workload).await?;
            if ctx.json {
                print_json(&raw);
                return Ok(());
            }
            let r: SuggestionAccepted = serde_json::from_value(raw)?;
            println!("Created workload {}.", r.workload_id);
            if let Some(n) = r.next_step {
                println!("{n}");
            }
        }
    }
    Ok(())
}
