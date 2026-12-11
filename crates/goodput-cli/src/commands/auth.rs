use super::read_stdin;
use crate::Exit;
use crate::cli::AuthCmd;
use crate::context::Ctx;
use crate::output::{kv, print_json, show};
use anyhow::Result;
use goodput_client::config::{ENV_API_KEY, Source, mask_key};
use goodput_client::error::exit;
use goodput_client::{CONSOLE_KEYS_URL, DEFAULT_BASE_URL, Error};
use serde_json::{Value, json};

pub async fn run(ctx: &mut Ctx, cmd: AuthCmd) -> Result<()> {
    match cmd {
        AuthCmd::Login => login(),
        AuthCmd::UseKey { key, no_verify } => use_key(ctx, key, no_verify).await,
        AuthCmd::Status => status(ctx).await,
        AuthCmd::Logout => logout(ctx),
    }
}

fn login() -> Result<()> {
    eprintln!("Browser sign-in for the CLI is coming soon.");
    eprintln!();
    eprintln!("For now, create an API key in the console and save it:");
    eprintln!("  1. Open {CONSOLE_KEYS_URL}");
    eprintln!("  2. goodput auth use-key <gp_…key>");
    eprintln!();
    eprintln!("Or set GOODPUT_API_KEY in your environment (CI, scripts).");
    Err(Exit::new(exit::FAILURE, "`goodput auth login` isn't available yet").into())
}

async fn use_key(ctx: &mut Ctx, key: Option<String>, no_verify: bool) -> Result<()> {
    let key = match key.as_deref() {
        None | Some("-") => read_stdin()?,
        Some(k) => k.trim().to_string(),
    };
    if key.is_empty() {
        return Err(Exit::new(exit::USAGE, "no API key given").into());
    }
    if !key.starts_with("gp_") {
        eprintln!("warning: Goodput API keys start with `gp_`; saving anyway");
    }

    let mut onboarding = Value::Null;
    if !no_verify {
        match ctx.client.with_api_key(&key).verify_key().await {
            Ok(v) => onboarding = v,
            Err(Error::Api(e)) if e.status == 401 => {
                return Err(Exit::new(
                    exit::AUTH,
                    format!("the API rejected that key: {}", e.message),
                )
                .hint(format!(
                    "Copy the full key from {CONSOLE_KEYS_URL}. Nothing was saved"
                ))
                .into());
            }
            Err(e) => {
                let code = e.exit_code();
                return Err(Exit::new(code, format!("could not check the key: {e}"))
                    .hint("Nothing was saved. Use --no-verify to save it without checking")
                    .into());
            }
        }
    }

    let profile = ctx.settings.profile.clone();
    let record_base = ctx.settings.base_url_source == Source::Override
        && ctx.settings.base_url != DEFAULT_BASE_URL;
    let p = ctx.config.profile_mut(&profile);
    p.api_key = Some(key.clone());
    if record_base {
        p.base_url = Some(ctx.settings.base_url.clone());
    }
    ctx.config.save()?;
    let path = ctx
        .config
        .path()
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    if ctx.json {
        print_json(&json!({
            "profile": profile,
            "api_key": mask_key(&key),
            "verified": !no_verify,
            "config_path": path,
            "onboarding": onboarding,
        }));
        return Ok(());
    }
    let verified = if no_verify {
        "saved (not verified)"
    } else {
        "verified and saved"
    };
    println!(
        "Key {} {verified} to profile \"{profile}\".",
        mask_key(&key)
    );
    println!("Config: {path}");
    if record_base {
        println!(
            "Base URL {} recorded for this profile.",
            ctx.settings.base_url
        );
    }
    if ctx.settings.api_key_source == Source::Override {
        eprintln!("note: {ENV_API_KEY} is set and takes precedence over the saved key");
    }
    Ok(())
}

async fn status(ctx: &Ctx) -> Result<()> {
    let s = &ctx.settings;
    let path = ctx
        .config
        .path()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "-".into());
    let key_src = match &s.api_key_source {
        Source::Override => ENV_API_KEY.to_string(),
        other => other.to_string(),
    };

    let check = match &s.api_key {
        None => Err(Error::MissingApiKey),
        Some(_) => ctx.client.verify_key().await,
    };

    if ctx.json {
        let (ok, detail) = match &check {
            Ok(v) => (true, v.clone()),
            Err(e) => (false, json!({ "error": e.to_string() })),
        };
        print_json(&json!({
            "profile": s.profile,
            "config_path": path,
            "base_url": s.base_url,
            "base_url_source": s.base_url_source.to_string(),
            "api_key": s.api_key.as_deref().map(mask_key),
            "api_key_source": key_src,
            "authenticated": ok,
            "onboarding": detail,
        }));
    } else {
        let auth = match &check {
            Ok(_) => "yes".to_string(),
            Err(Error::MissingApiKey) => "no (no API key)".to_string(),
            Err(e) => format!("no ({e})"),
        };
        let mut rows = vec![
            ("Profile", s.profile.clone()),
            ("Config", path),
            (
                "Base URL",
                format!("{} ({})", s.base_url, s.base_url_source),
            ),
            (
                "API key",
                match &s.api_key {
                    Some(k) => format!("{} ({key_src})", mask_key(k)),
                    None => "not set".into(),
                },
            ),
            ("Authenticated", auth),
        ];
        if let Ok(v) = &check
            && let Some(steps) = v.get("steps").and_then(Value::as_array)
        {
            let reached: Vec<&str> = steps
                .iter()
                .filter(|st| !st.get("at").is_none_or(Value::is_null))
                .filter_map(|st| st.get("step").and_then(Value::as_str))
                .collect();
            rows.push((
                "Onboarding",
                format!(
                    "{}/{} steps{}",
                    reached.len(),
                    steps.len(),
                    if reached.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", reached.join(", "))
                    }
                ),
            ));
        }
        println!("{}", show(&kv(&rows)));
    }
    match check {
        Ok(_) => Ok(()),
        Err(e) => Err(Exit::new(e.exit_code(), "not authenticated")
            .hint(e.hint().unwrap_or_else(|| e.to_string()))
            .into()),
    }
}

fn logout(ctx: &mut Ctx) -> Result<()> {
    let profile = ctx.settings.profile.clone();
    let had = ctx
        .config
        .profiles
        .get_mut(&profile)
        .and_then(|p| p.api_key.take())
        .is_some();
    if had {
        if ctx
            .config
            .profiles
            .get(&profile)
            .is_some_and(|p| p.base_url.is_none())
        {
            ctx.config.profiles.remove(&profile);
        }
        ctx.config.save()?;
    }
    if ctx.json {
        print_json(&json!({ "profile": profile, "removed": had }));
    } else if had {
        println!("Removed the API key from profile \"{profile}\".");
    } else {
        println!("No API key saved in profile \"{profile}\".");
    }
    if ctx.settings.api_key_source == Source::Override {
        eprintln!("note: {ENV_API_KEY} is still set in your environment");
    }
    Ok(())
}
