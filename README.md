<div align="center">

# goodput

**See what each workload costs per successful outcome, and the receipt behind every routing decision, from your terminal.**

[![CI](https://github.com/goodput-dev/goodput/actions/workflows/ci.yml/badge.svg)](https://github.com/goodput-dev/goodput/actions/workflows/ci.yml)
[![Licence: Apache-2.0](https://img.shields.io/badge/licence-Apache--2.0-blue.svg)](LICENSE)
[![Docs](https://img.shields.io/badge/docs-docs.goodput.dev-c6ef3a.svg)](https://docs.goodput.dev)

[Website](https://goodput.dev) · [Docs](https://docs.goodput.dev) · [Quickstart](#quickstart-in-60-seconds) · [Part of Goodput OSS](https://github.com/goodput-dev)

</div>

`goodput` is the command line for [Goodput](https://goodput.dev), the outcome router that sits upstream of OpenRouter. It lists your workloads with cost per successful outcome, shows the receipt for any request, sets guards and the kill switch, and sends chat through `goodput/auto`. It is a single Rust binary built on the `goodput-client` crate in this repo.

<p align="center">
  <img src="docs/assets/quickstart.png" alt="Terminal: goodput chat sends a prompt to the support-bot workload and prints the streamed reply and its receipt id; goodput receipts show then prints that receipt: workload, step type, chosen model, cost against the baseline, latency, outcome and why the model was chosen; the outcome is success" width="860">
</p>

<sub>A real capture against a local build of the Goodput API, with [simllm](https://github.com/goodput-dev/simllm) standing in for OpenRouter, so the reply is synthetic text. The workload has no history yet, so it is served by the baseline; the reply finished within `--max-tokens`, so the outcome is a success. Regenerate with [`scripts/screenshots/run.sh`](scripts/screenshots/run.sh).</sub>

## Why goodput

- **Know what success costs, not just what tokens cost.** `goodput workloads list` puts runs, success rate, spend, baseline spend and cost per successful outcome side by side for every workload.
- **Audit any routing decision in one command.** `goodput receipts show` gives the model chosen, why, what it cost, what your baseline would have cost and the outcome.
- **Stop runaway spend from the terminal.** `goodput guards freeze` stops a user, key, workload or the whole account at once; `guards list` shows budgets, spend and recent guard events.
- **Price a workload before you move it.** `goodput estimate` projects monthly cost and model mix from a description or a sample of your requests.
- **Script it.** Every command takes `--json` and prints the API's response unchanged, and exit codes tell auth, permission, budget and network failures apart.

## Quickstart in 60 seconds

Install from source (needs Rust 1.88 or newer):

```sh
git clone https://github.com/goodput-dev/goodput
cd goodput
cargo install --locked --path crates/goodput-cli
goodput --version     # goodput 0.1.0
```

Sign in with your browser. `goodput auth login` prints a short code, opens the console, and saves a new API key to your profile once you approve it there:

```sh
goodput auth login              # --no-browser on a remote machine, --dev for a dev key
goodput auth status             # which account and key you're using
```

<p align="center">
  <img src="docs/assets/login.png" alt="Terminal: goodput auth login prints a console URL and the code to check, waits for approval, then prints the account it signed in to and the new key's name, profile and config path; goodput auth status then shows the account, the key with client goodput-cli and who approved it" width="860">
</p>

<sub>A real capture against a local build of the Goodput API, with the sign-in approved through the console's approval endpoint while the CLI waited. Regenerate with [`scripts/screenshots/run.sh --login`](scripts/screenshots/run.sh).</sub>

Only approve a sign-in you just started yourself: the console page shows which tool is asking and the key it will create. Already have a key? Save it instead; it is checked against the API before it is stored:

```sh
goodput auth use-key gp_live_…
# or keep it out of your shell history:
pbpaste | goodput auth use-key
```

Send a request and look at its receipt:

```sh
goodput chat "Classify this ticket: refund not received" --workload support-bot
goodput receipts show rcpt_…          # the id printed under the reply
goodput workloads list
goodput guards list
```

In CI, skip the config file and set `GOODPUT_API_KEY` instead.

<p align="center">
  <img src="docs/assets/estimate.png" alt="Terminal: goodput estimate projects monthly cost, baseline, cost per success and model mix for 200,000 support-ticket requests a month; goodput guards list shows the monthly and daily budgets, spend, limits, safety settings and a runaway-guard event that throttled a repeated request" width="860">
</p>

<sub>Same local setup. The guard event is real: sending the same prompt several times within a few minutes while preparing these captures tripped the runaway guard.</sub>

## Features

| Area | Commands | What you get |
|---|---|---|
| Auth | `auth login`, `auth use-key`, `auth status`, `auth logout` | Browser sign-in that saves a new key per profile, or a pasted key; `status` shows the account, key and API, and whether it works |
| Workloads | `workloads list`, `show`, `estimate`, `performance` | Runs, success rate, cost against baseline, cost per success; live model mix and savings; latency, TTFT and error rate per model |
| Suggestions | `suggestions list`, `suggestions accept` | Workloads suggested for untagged traffic, created in one command |
| Runs and receipts | `runs list`, `runs show`, `receipts show`, `receipts export` | Search runs by workload and outcome; step timelines; per-request receipts; receipts as JSON Lines |
| Outcomes | `outcomes` | Report success, failure, a score or a label for a run or a request |
| Estimates | `estimate` | Pre-flight cost and model mix from a description or a `--sample` JSONL file |
| Guards | `guards list`, `guards freeze`, `guards unfreeze` | Budgets, spend, active freezes, recent guard events; a kill switch per user, key, workload or account |
| Billing | `billing` | Outcomes and savings this period, plan, usage and the estimated invoice |
| Chat | `chat` | Streamed completions through `goodput/auto` (or any model string), with the receipt id |
| Shell | `completions` | Completions for bash, zsh, fish, PowerShell and elvish |

Every command has `--help`. Global flags (`--json`, `--profile`, `--base-url`), exit codes, profiles and the full command-to-endpoint map are in [docs/reference.md](docs/reference.md).

<details>
<summary><code>goodput --help</code></summary>

<img src="docs/assets/help.png" alt="Terminal: goodput --help listing the commands auth, workloads, suggestions, runs, receipts, outcomes, estimate, guards, keys, billing, chat and completions, and the global options --json, --profile and --base-url" width="860">

</details>

### Known limits in v0.1

- `goodput keys list` needs a console session, which API keys (including the one `auth login` saves) can't provide. It exits with code 4 and points you to <https://console.goodput.dev/keys>.
- Keys are stored in the config file (mode `0600`), not in the OS keychain.

## Roadmap

- Key management from the CLI.
- Storing keys in the OS keychain.
- Prebuilt binaries on GitHub releases. The release workflow (`.github/workflows/release.yml`) already builds Linux, macOS and Windows archives with checksums when a `v*` tag is pushed; no release has been cut yet.
- Homebrew, npm and Scoop packages.
- Client models generated from the OpenAPI spec instead of written by hand.

## How it fits

`goodput` talks to the hosted Goodput API. The open-source tools below run on your own infrastructure; each stands on its own.

| tool | what it does | site |
|---|---|---|
| **[ultrallm](https://github.com/goodput-dev/ultrallm)** | Run every LLM provider behind one gateway your security team will approve: OpenAI-compatible, virtual keys, budgets, caching, guardrails, tamper-evident audit and signed builds. | [ultrallm.goodput.dev](https://ultrallm.goodput.dev) |
| **[LMStore](https://github.com/goodput-dev/lmstore)** | See what your models actually did: store every trace over OTLP and query it with **LMQL**, a query language built for LLM traces. | [lmstore.goodput.dev](https://lmstore.goodput.dev) |
| **[simllm](https://github.com/goodput-dev/simllm)** | Test your LLM stack without paying for tokens: a synthetic provider with realistic streaming, latency, refusals and errors, fully offline. | [simllm.goodput.dev](https://simllm.goodput.dev) |
| **[lmdistill](https://github.com/goodput-dev/lmdistill)** | Research automated distillation end to end: find the workloads worth distilling, generate data from a teacher, train a student and check it before it ships. | [lmdistill.goodput.dev](https://lmdistill.goodput.dev) |
| **[route-switch](https://github.com/goodput-dev/route-switch)** | Route across providers and let prompts improve themselves: an OpenAI-compatible router with MIPROv2 prompt optimisation and per-route analytics. | [route-switch.goodput.dev](https://route-switch.goodput.dev) |
| **goodput** (this repo) | Drive Goodput from your terminal or scripts: workloads, receipts, guards, estimates and chat. | [docs.goodput.dev](https://docs.goodput.dev) |

ultrallm can send traffic to Goodput's outcome router; `goodput` is how you then inspect and control that traffic. simllm is what this repo's screenshots use as the upstream.

## Using the library

The API client is a separate crate, [`goodput-client`](crates/goodput-client), for other tools that talk to Goodput. It provides profile resolution, typed models for the main endpoints, `*_raw` variants that return the exact JSON, SSE streaming for chat, and errors with readable messages and exit codes.

```rust
use goodput_client::{Client, config::{Config, Overrides}};

let settings = Config::load_default()?.resolve(&Overrides::from_env());
let client = Client::from_settings(&settings)?;
for w in client.list_workloads(&Default::default()).await?.workloads {
    println!("{}: {:?}", w.id, w.stats.and_then(|s| s.cost_per_successful_outcome_usd));
}
```

### Browser sign-in for your own tool

`goodput-client` also runs the sign-in `goodput auth login` uses (the OAuth 2.0 device authorization grant), so other tools can sign in to Goodput under their own name. ultrallm and lmdistill are meant to use it this way:

```rust
use goodput_client::{Client, device::DeviceLoginRequest};

let client = Client::builder().build()?;
let req = DeviceLoginRequest::new("ultrallm").name("ultrallm on build-01");
let token = client
    .device_login(&req, |auth| {
        eprintln!("Open {} and check the code {}", auth.browser_url(), auth.user_code);
    })
    .await?;
// token.access_token is the new gp_… key, returned once: store it.
// token.key.client == Some("ultrallm"), token.account is who approved it.
```

`device_login` waits the server's `interval` between polls and backs off on `slow_down`. It ends with `Error::DeviceLogin` when the code expires, the user denies it, or the device code is unknown. For your own UI, use `device_start`, `device_poll` and `device_wait`.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Integration tests run the real binary against a [`wiremock`](https://crates.io/crates/wiremock) server, so they need no network or API key. CI runs them on Linux, macOS and Windows, plus an MSRV (1.88) build.

Screenshots: `scripts/screenshots/run.sh` regenerates `docs/assets/help.png`; `run.sh --live` also captures the quickstart and estimate images against whatever API your active profile points at, and `run.sh --login` captures `login.png` (see the comments in the script).

### Releasing

1. Move the `[Unreleased]` entries in [CHANGELOG.md](CHANGELOG.md) under a new `## [X.Y.Z] - YYYY-MM-DD` heading and bump the crate versions.
2. Tag `vX.Y.Z` on main and push the tag (`git tag vX.Y.Z && git push origin vX.Y.Z`).
3. The release workflow builds the archives and publishes the GitHub Release with that CHANGELOG.md section as its notes. If the section is missing, the release job fails.

## Contributing, security, licence

Issues and pull requests are welcome; run the three commands above before opening one. Report security problems privately, not in a public issue: see [SECURITY.md](SECURITY.md).

Apache-2.0, see [LICENSE](LICENSE). © Goodput
