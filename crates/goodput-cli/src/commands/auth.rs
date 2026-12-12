use super::read_stdin;
use crate::Exit;
use crate::cli::{AuthCmd, LoginArgs};
use crate::context::Ctx;
use crate::output::{self as out, kv, print_json, s, show};
use anyhow::Result;
use goodput_client::config::{ENV_API_KEY, Source, mask_key};
use goodput_client::device::{DeviceAuthorization, DeviceLoginRequest};
use goodput_client::error::exit;
use goodput_client::types::Me;
use goodput_client::{CONSOLE_KEYS_URL, DEFAULT_BASE_URL, Error};
use serde_json::{Value, json};
use std::io::IsTerminal;

/// The `client` this CLI signs in as; shown in the console and on the key.
pub const CLIENT: &str = "goodput-cli";

pub async fn run(ctx: &mut Ctx, cmd: AuthCmd) -> Result<()> {
    match cmd {
        AuthCmd::Login(a) => login(ctx, a).await,
        AuthCmd::UseKey { key, no_verify } => use_key(ctx, key, no_verify).await,
        AuthCmd::Status => status(ctx).await,
        AuthCmd::Logout => logout(ctx),
    }
}

async fn login(ctx: &mut Ctx, a: LoginArgs) -> Result<()> {
    let name = a
        .name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .or_else(|| hostname().map(|h| format!("{CLIENT} on {h}")));
    let mut req = DeviceLoginRequest::new(CLIENT);
    req.name = name;
    if a.dev {
        req.profile = Some("dev".into());
    }

    let open_browser = !a.no_browser;
    let token = ctx
        .client
        .device_login(&req, |auth| show_code(auth, open_browser))
        .await?;

    let profile = ctx.settings.profile.clone();
    let record_base = ctx.settings.base_url_source == Source::Override
        && ctx.settings.base_url != DEFAULT_BASE_URL;
    let p = ctx.config.profile_mut(&profile);
    let replaced = p
        .api_key
        .as_deref()
        .is_some_and(|k| !k.trim().is_empty() && k != token.access_token);
    p.api_key = Some(token.access_token.clone());
    if record_base {
        p.base_url = Some(ctx.settings.base_url.clone());
    }
    ctx.config.save()?;
    let path = ctx
        .config
        .path()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let key = &token.key;
    let masked = key
        .masked
        .clone()
        .unwrap_or_else(|| mask_key(&token.access_token));

    if ctx.json {
        print_json(&json!({
            "profile": profile,
            "config_path": path,
            "account": token.account,
            "key": key,
        }));
    } else {
        let account = match &token.account.name {
            Some(n) if !n.is_empty() => format!("{n} ({})", token.account.id),
            _ => token.account.id.clone(),
        };
        eprintln!();
        println!("Signed in to {account}.");
        let mut rows = vec![
            ("Account", account),
            ("Key", format!("{masked} \"{}\" ({})", s(&key.name), key.id)),
            ("Key profile", s(&key.profile)),
            ("Profile", profile.clone()),
            ("Config", out::tilde(&path)),
        ];
        if record_base {
            rows.push(("Base URL", ctx.settings.base_url.clone()));
        }
        println!("{}", show(&kv(&rows)));
        if replaced {
            eprintln!(
                "note: this replaced the key previously saved in profile \"{profile}\"; that key still works until you revoke it at {CONSOLE_KEYS_URL}"
            );
        }
    }
    if ctx.settings.api_key_source == Source::Override {
        eprintln!("note: {ENV_API_KEY} is set and takes precedence over the saved key");
    }
    Ok(())
}

/// Print the code and URL (to stderr, so `--json` output stays clean) and
/// try to open the browser.
fn show_code(auth: &DeviceAuthorization, open_browser: bool) {
    let tty = std::io::stderr().is_terminal();
    let bold = |t: &str| {
        if tty {
            format!("\x1b[1m{t}\x1b[0m")
        } else {
            t.to_string()
        }
    };
    eprintln!("To sign in, open this page and check the code matches:");
    eprintln!();
    eprintln!("  {}", auth.browser_url());
    eprintln!();
    eprintln!("  Code: {}", bold(&auth.user_code));
    eprintln!();
    if open_browser && open_url(auth.browser_url()) {
        eprintln!("Opened your browser. If it didn't open, use the link above.");
    } else if auth.verification_uri_complete.is_some() {
        eprintln!("Or go to {} and enter the code.", auth.verification_uri);
    }
    let mins = auth.expires_in.div_ceil(60);
    eprintln!("Waiting for approval (the code expires in {mins} minutes; Ctrl-C to cancel)...");
}

/// Best effort: open `url` in the default browser. Never blocks.
fn open_url(url: &str) -> bool {
    use std::process::{Command, Stdio};
    if std::env::var_os("GOODPUT_NO_BROWSER").is_some() {
        return false;
    }
    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.arg(url);
        c
    } else if cfg!(windows) {
        let mut c = Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    } else {
        // Without a display there's no browser to open.
        if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
            return false;
        }
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

/// This machine's name, for the default key name.
fn hostname() -> Option<String> {
    let from_env = ["HOSTNAME", "COMPUTERNAME"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .map(|h| h.trim().to_string())
        .find(|h| !h.is_empty());
    let name = from_env.or_else(|| {
        let out = std::process::Command::new("hostname")
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        let h = String::from_utf8(out.stdout).ok()?.trim().to_string();
        (!h.is_empty()).then_some(h)
    })?;
    // Keep the key name within the API's 100 characters.
    let short: String = name
        .split('.')
        .next()
        .unwrap_or(&name)
        .chars()
        .take(60)
        .collect();
    Some(short)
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
    println!("Config: {}", out::tilde(&path));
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

    // `GET /v1/me`; servers without it (404) fall back to a plain key check.
    let check: Result<Option<Value>, Error> = match &s.api_key {
        None => Err(Error::MissingApiKey),
        Some(_) => match ctx.client.me_raw().await {
            Ok(v) => Ok(Some(v)),
            Err(Error::Api(e)) if e.status == 404 => ctx.client.verify_key().await.map(|_| None),
            Err(e) => Err(e),
        },
    };
    let me: Option<Me> = match &check {
        Ok(Some(v)) => serde_json::from_value(v.clone()).ok(),
        _ => None,
    };

    if ctx.json {
        let (ok, detail) = match &check {
            Ok(v) => (true, v.clone().unwrap_or(Value::Null)),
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
            "me": detail,
        }));
    } else {
        let auth = match &check {
            Ok(_) => "yes".to_string(),
            Err(Error::MissingApiKey) => "no (no API key)".to_string(),
            Err(e) => format!("no ({e})"),
        };
        let mut rows = vec![
            ("Profile", s.profile.clone()),
            ("Config", out::tilde(&path)),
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
        if let Some(me) = &me {
            rows.push((
                "Account",
                match &me.account.name {
                    Some(n) if !n.is_empty() => format!("{n} ({})", me.account.id),
                    _ => me.account.id.clone(),
                },
            ));
            if let Some(k) = &me.key {
                let mut d = format!("{} ({})", out::s(&k.name), k.id);
                let tags: Vec<String> = [
                    k.client.as_ref().map(|c| format!("client {c}")),
                    k.profile.as_ref().map(|p| format!("profile {p}")),
                    (!k.workload_scope.is_empty())
                        .then(|| format!("workloads {}", k.workload_scope.join(", "))),
                    (k.frozen == Some(true)).then(|| "frozen".to_string()),
                ]
                .into_iter()
                .flatten()
                .collect();
                if !tags.is_empty() {
                    d.push_str(&format!("; {}", tags.join(", ")));
                }
                rows.push(("Key", d));
            }
            if let Some(u) = &me.user {
                let who = match (&u.name, &u.email) {
                    (Some(n), Some(e)) if !n.is_empty() => format!("{n} <{e}>"),
                    (_, Some(e)) => e.clone(),
                    (Some(n), None) => n.clone(),
                    (None, None) => u.id.clone(),
                };
                rows.push(("Created by", who));
            }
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
