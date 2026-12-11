use crate::Exit;
use crate::cli::{FreezeScope, GuardsCmd};
use crate::context::Ctx;
use crate::output::*;
use anyhow::Result;
use goodput_client::error::exit;
use goodput_client::types::{FreezeRequest, GuardsOverview};
use serde_json::{Value, json};

fn request(
    scope: FreezeScope,
    target: Option<String>,
    reason: Option<String>,
) -> Result<FreezeRequest> {
    match (scope, &target) {
        (FreezeScope::Account, Some(_)) => {
            return Err(Exit::new(exit::USAGE, "`account` takes no target").into());
        }
        (FreezeScope::Account, None) => {}
        (_, None) => {
            return Err(Exit::new(
                exit::USAGE,
                format!("give the {} to freeze or unfreeze", scope.as_str()),
            )
            .into());
        }
        _ => {}
    }
    Ok(FreezeRequest {
        scope: scope.as_str().into(),
        target,
        reason,
    })
}

pub async fn run(ctx: &Ctx, cmd: GuardsCmd) -> Result<()> {
    let c = &ctx.client;
    match cmd {
        GuardsCmd::List => {
            let raw = c.guards_raw().await?;
            if ctx.json {
                print_json(&raw);
                return Ok(());
            }
            print_guards(&serde_json::from_value(raw)?);
        }
        GuardsCmd::Freeze {
            scope,
            target,
            reason,
        } => {
            let req = request(scope, target, reason)?;
            let raw = c.freeze_raw(&req).await?;
            if ctx.json {
                print_json(&raw);
                return Ok(());
            }
            println!(
                "Frozen: {}{}. Its requests now get 403 frozen.",
                req.scope,
                req.target.map(|t| format!(" {t}")).unwrap_or_default()
            );
        }
        GuardsCmd::Unfreeze { scope, target } => {
            let req = request(scope, target, None)?;
            c.unfreeze(&req).await?;
            if ctx.json {
                print_json(&json!({ "scope": req.scope, "target": req.target, "frozen": false }));
                return Ok(());
            }
            println!(
                "Unfrozen: {}{}. Traffic resumes.",
                req.scope,
                req.target.map(|t| format!(" {t}")).unwrap_or_default()
            );
        }
    }
    Ok(())
}

fn print_guards(g: &GuardsOverview) {
    let st = g.settings.clone().unwrap_or(Value::Null);
    let num = |p: &str| st.pointer(p).and_then(Value::as_f64);
    let val = |p: &str| st.pointer(p).map(compact).unwrap_or_else(|| NONE.into());
    let spend = g.spend.clone().unwrap_or_default();
    let monthly = num("/budgets/monthly_usd");
    let rows = vec![
        (
            "Monthly budget",
            match monthly {
                Some(m) => format!(
                    "{} ({} used)",
                    usd(Some(m)),
                    pct(spend.month_to_date_usd.map(|s| s / m))
                ),
                None => "not set".into(),
            },
        ),
        ("Daily budget", usd(num("/budgets/daily_usd"))),
        ("Spend this month", usd(spend.month_to_date_usd)),
        ("Spend today", usd(spend.today_usd)),
        ("Per user / day", usd(num("/per_user_daily_usd"))),
        ("Max output tokens", val("/max_output_tokens")),
        ("Max steps / run", val("/max_steps_per_run")),
        ("Runaway", val("/runaway")),
        ("Safety", val("/safety")),
    ];
    println!("{}", show(&kv(&rows)));

    println!();
    if g.freezes.is_empty() {
        println!("No active freezes.");
    } else {
        let mut t = table(&["scope", "target", "reason", "since"]);
        for f in &g.freezes {
            t.add_row(vec![
                f.scope.clone(),
                s(&f.target),
                s(&f.reason),
                time(&f.created_at),
            ]);
        }
        section("Freezes", &t);
    }

    if !g.events.is_empty() {
        let mut t = table(&[
            "when", "guard", "action", "workload", "user", "avoided", "reason",
        ]);
        for e in g.events.iter().take(20) {
            let f = |k: &str| e.get(k).map(compact).unwrap_or_else(|| NONE.into());
            t.add_row(vec![
                time(&e.get("at").and_then(Value::as_str).map(str::to_string)),
                f("kind"),
                f("action"),
                f("workload_id"),
                f("user"),
                usd(e.get("cost_avoided_usd").and_then(Value::as_f64)),
                f("reason"),
            ]);
        }
        align_right(&mut t, &[5]);
        println!();
        section(
            &format!("Guard events, last 30 days ({} total)", g.events.len()),
            &t,
        );
    }
}
