use crate::Exit;
use crate::cli::KeysCmd;
use crate::context::Ctx;
use crate::output::*;
use anyhow::Result;
use goodput_client::error::exit;
use goodput_client::types::KeyList;
use goodput_client::{CONSOLE_KEYS_URL, Error};

pub async fn run(ctx: &Ctx, cmd: KeysCmd) -> Result<()> {
    match cmd {
        KeysCmd::List => list(ctx).await,
    }
}

async fn list(ctx: &Ctx) -> Result<()> {
    let raw = match ctx.client.list_keys_raw().await {
        Ok(v) => v,
        // `GET /v1/keys` needs a console session; API keys get 403.
        Err(Error::Api(e)) if e.status == 403 => {
            return Err(Exit::new(
                exit::FORBIDDEN,
                "key management isn't available with API-key auth yet",
            )
            .hint(format!(
                "Listing, creating and revoking keys needs a console session for now. Manage keys at {CONSOLE_KEYS_URL}"
            ))
            .into());
        }
        Err(e) => return Err(e.into()),
    };
    if ctx.json {
        print_json(&raw);
        return Ok(());
    }
    let keys: KeyList = serde_json::from_value(raw)?;
    if keys.keys.is_empty() {
        println!("No API keys. Create one at {CONSOLE_KEYS_URL}");
        return Ok(());
    }
    let mut t = table(&[
        "id",
        "name",
        "key",
        "profile",
        "client",
        "workloads",
        "last used",
        "",
    ]);
    for k in &keys.keys {
        t.add_row(vec![
            k.id.clone(),
            s(&k.name),
            s(&k.masked),
            s(&k.profile),
            s(&k.client),
            if k.workload_scope.is_empty() {
                "all".into()
            } else {
                k.workload_scope.join(", ")
            },
            time(&k.last_used_at),
            if k.frozen == Some(true) {
                "frozen".into()
            } else {
                String::new()
            },
        ]);
    }
    println!("{}", show(&t));
    Ok(())
}
