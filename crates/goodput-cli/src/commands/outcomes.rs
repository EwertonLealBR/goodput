use crate::Exit;
use crate::cli::{OutcomeStatus, OutcomesArgs};
use crate::context::Ctx;
use crate::output::*;
use anyhow::Result;
use goodput_client::error::exit;
use goodput_client::types::{Outcome, OutcomeReport};

pub async fn run(ctx: &Ctx, a: OutcomesArgs) -> Result<()> {
    let status = if a.success {
        "success"
    } else if a.failure {
        "failure"
    } else {
        match a.status {
            Some(OutcomeStatus::Success) => "success",
            Some(OutcomeStatus::Failure) => "failure",
            Some(OutcomeStatus::Unknown) | None => "unknown",
        }
    };
    if let Some(sc) = a.score
        && !(0.0..=1.0).contains(&sc)
    {
        return Err(Exit::new(exit::USAGE, "--score must be between 0 and 1").into());
    }
    let report = OutcomeReport {
        run_id: a.run,
        receipt_id: a.receipt,
        status: Some(status.into()),
        score: a.score,
        label: a.label,
    };
    let raw = ctx.client.report_outcome_raw(&report).await?;
    if ctx.json {
        print_json(&raw);
        return Ok(());
    }
    let o: Outcome = serde_json::from_value(raw)?;
    let target = o
        .run_id
        .as_ref()
        .map(|r| format!("run {r}"))
        .or_else(|| o.receipt_id.as_ref().map(|r| format!("receipt {r}")))
        .unwrap_or_else(|| "request".into());
    println!(
        "Recorded {} for {target} (workload {}, {}).",
        s(&o.status),
        s(&o.workload_id),
        s(&o.profile)
    );
    Ok(())
}
