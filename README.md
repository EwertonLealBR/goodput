# goodput

**Pay for outcomes, not tokens.** `goodput` is the command line for [Goodput](https://goodput.dev), the outcome router that sits upstream of OpenRouter: see what each workload costs per *successful* outcome, inspect the receipt behind every routing decision, set guards, and chat through `goodput/auto` from your terminal.

```console
$ goodput workloads list
ID               NAME             RUNS  SUCCESS     COST   BASELINE  PER SUCCESS  LAST SEEN
contract-review  Contract review  9,210   93.0%  $812.40  $3,120.00      $0.0950  2026-12-05 10:00
support-bot      Support bot      4,118   88.2%  $164.10    $702.55      $0.0452  2026-12-05 09:58

$ goodput chat "Summarise RFC 9110 in one sentence"
HTTP semantics, defined independently of any one wire protocol version...

[qwen/qwen3-235b-a22b-2507 · $0.0004 (baseline $0.0091) · receipt rcpt_01JEX…]
```

## Install

```sh
cargo install --git https://github.com/goodput-dev/goodput goodput-cli
```

This installs the `goodput` binary. Prebuilt binaries for Linux, macOS and Windows are attached to each [GitHub release](https://github.com/goodput-dev/goodput/releases).

Coming soon: `brew install goodput-dev/tap/goodput`, `npm i -g @goodput/cli`, `scoop install goodput`.

## Quickstart

1. Create an API key in the console: <https://console.goodput.dev/keys>
2. Save it (the key is checked against the API before it's stored):

   ```sh
   goodput auth use-key gp_live_…
   # or keep it out of your shell history:
   pbpaste | goodput auth use-key
   ```

3. Look around:

   ```sh
   goodput auth status
   goodput workloads list
   goodput runs list --workload contract-review --outcome failure
   goodput receipts show rcpt_01JEXAMPLE0000000000000001
   ```

4. Send traffic and report how it went:

   ```sh
   goodput chat "Classify this ticket: refund not received" --model "goodput/auto|id:support-bot"
   goodput outcomes --receipt rcpt_… --success --label ticket_resolved
   ```

In CI, skip the config file and set `GOODPUT_API_KEY` instead.

## Commands

| Command | What it does | API |
|---|---|---|
| `goodput auth login` | Browser sign-in (coming soon; points you to `use-key`) | – |
| `goodput auth use-key [KEY]` | Verify a key and save it to the profile (`-`/stdin supported, `--no-verify`) | `GET /v1/onboarding` |
| `goodput auth status` | Active profile, base URL, masked key, and whether it works | `GET /v1/onboarding` |
| `goodput auth logout` | Remove the key from the profile | – |
| `goodput workloads list` | Workloads with runs, success rate, cost vs baseline, cost per success | `GET /v1/workloads` |
| `goodput workloads show <id>` | Configuration and stats for one workload | `GET /v1/workloads/{id}` |
| `goodput workloads estimate <id>` | Live estimate: model mix, projected cost, savings opportunities | `GET /v1/workloads/{id}/estimate` |
| `goodput workloads performance <id>` | Latency, TTFT and error rate per model (`--hours 1..168`) | `GET /v1/workloads/{id}/performance` |
| `goodput suggestions list` | Suggested workloads for untagged traffic | `GET /v1/workloads` |
| `goodput suggestions accept <id>` | Create the suggested workload (`--workload` to rename) | `POST /v1/workloads/suggestions/{id}/accept` |
| `goodput runs list` | Search runs (`--workload --outcome --sort --query --limit --cursor`) | `GET /v1/runs` |
| `goodput runs show <run_id>` | Run receipt with the step timeline: model per step, switches, escalations | `GET /v1/runs/{run_id}` |
| `goodput receipts show <id>` | One request's receipt: chosen model, why, cost, counterfactuals | `GET /v1/receipts/{id}` |
| `goodput receipts export` | Receipts as JSON Lines (`--from 7d --to now --workload -o file.jsonl`) | `GET /v1/export/receipts` |
| `goodput outcomes` | Report a run or request outcome (`--run/--receipt`, `--success/--failure/--status`, `--score`, `--label`) | `POST /v1/outcomes` |
| `goodput estimate` | Pre-flight estimate (`--current-model --requests-per-month`, `--sample file.jsonl` or `--description`) | `POST /v1/estimate` |
| `goodput guards list` | Budgets, spend, active freezes, recent guard events | `GET /v1/guards` |
| `goodput guards freeze <scope> [target]` | Kill switch for a `user`, `key`, `workload` or the `account` | `POST /v1/guards/freeze` |
| `goodput guards unfreeze <scope> [target]` | Lift a freeze | `POST /v1/guards/unfreeze` |
| `goodput keys list` | API keys (needs a console session today, see below) | `GET /v1/keys` |
| `goodput billing` | Outcomes and savings this period, plan, usage, estimated invoice | `GET /v1/billing` |
| `goodput chat "<prompt>"` | Chat completion, streamed (`--model`, `--system`, `--workload`, `--no-stream`) | `POST /v1/chat/completions` |
| `goodput completions <shell>` | Shell completions for bash, zsh, fish, PowerShell, elvish | – |

Run `goodput <command> --help` for every flag.

### Global flags

| Flag | Env | Meaning |
|---|---|---|
| `--json` | | Print the API's JSON response unchanged (pipe it to `jq`) |
| `--profile <name>` | `GOODPUT_PROFILE` | Config profile to use |
| `--base-url <url>` | `GOODPUT_BASE_URL` | API origin, default `https://api.goodput.dev` |

### Exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | Request rejected (400/409/422) or other failure |
| 2 | Bad command-line usage |
| 3 | Not authenticated (no key, or 401) |
| 4 | Not allowed (403), including console-only endpoints |
| 5 | Not found (404) |
| 6 | Budget, plan or rate limit (402/429) |
| 7 | API unavailable (5xx) or network error |

### Key management

`GET /v1/keys` (and creating or revoking keys) currently requires a console session; API keys get `403`. `goodput keys list` says so plainly and points to <https://console.goodput.dev/keys>. It will work from the CLI once browser sign-in (`goodput auth login`) lands.

## Configuration

Profiles live in `~/.config/goodput/config.toml` (`$XDG_CONFIG_HOME/goodput/config.toml` if set; `%APPDATA%\goodput\config.toml` on Windows; `GOODPUT_CONFIG` points elsewhere). The file is written with mode `0600`.

```toml
default_profile = "default"

[profiles.default]
api_key = "gp_live_…"

[profiles.staging]
api_key = "gp_test_…"
base_url = "https://api.staging.goodput.dev"
```

Precedence, strongest first:

- **API key:** `GOODPUT_API_KEY`, then the profile's `api_key`.
- **Base URL:** `--base-url`, then `GOODPUT_BASE_URL`, then the profile's `base_url`, then `https://api.goodput.dev`.
- **Profile:** `--profile`, then `GOODPUT_PROFILE`, then `default_profile`, then `default`.

`goodput --profile staging --base-url https://api.staging.goodput.dev auth use-key gp_test_…` saves both the key and the base URL to the `staging` profile.

## Using the library

The API client is a separate crate, [`goodput-client`](crates/goodput-client), for other tools that talk to Goodput (it's what the CLI is built on). It gives you the config/profile resolution, typed models for the main endpoints, `*_raw` variants that return the exact JSON, SSE streaming for chat, and errors with readable messages and exit codes.

```rust
use goodput_client::{Client, config::{Config, Overrides}};

let settings = Config::load_default()?.resolve(&Overrides::from_env());
let client = Client::from_settings(&settings)?;
for w in client.list_workloads(&Default::default()).await?.workloads {
    println!("{}: {:?}", w.id, w.stats.and_then(|s| s.cost_per_successful_outcome_usd));
}
```

## Development

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Integration tests run the real binary against a [`wiremock`](https://crates.io/crates/wiremock) server, so no network or API key is needed.

The client is hand-written from the [OpenAPI spec](https://docs.goodput.dev) for v0.1. Generating the models from `openapi/goodput.yaml` is a planned follow-up.

Releases: push a `vX.Y.Z` tag. The release workflow builds Linux (gnu, musl; x86_64, aarch64), macOS (x86_64, arm64) and Windows (x86_64, arm64) archives with SHA-256 checksums.

## License

Apache-2.0. See [LICENSE](LICENSE).
