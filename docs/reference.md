# goodput CLI reference

Reference for `goodput` v0.1. The [README](../README.md) covers install and the quickstart; `goodput <command> --help` lists every flag.

## Commands and the endpoints they call

| Command | What it does | API |
|---|---|---|
| `goodput auth login` | Browser sign-in: prints a code and URL, opens the browser (`--no-browser` to skip), waits for approval in the console, saves the new key to the profile (`--name`, `--dev`) | `POST /v1/auth/device`, `POST /v1/auth/device/token` |
| `goodput auth use-key [KEY]` | Verify a key and save it to the profile (`-`/stdin supported, `--no-verify`) | `GET /v1/onboarding` |
| `goodput auth status` | Active profile, base URL, masked key, whether it works, and the account, key and user behind it | `GET /v1/me` (falls back to `GET /v1/onboarding` on servers without it) |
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
| `goodput keys list` | API keys with the tool (`client`) each was made for (needs a console session today, see below) | `GET /v1/keys` |
| `goodput billing` | Outcomes and savings this period, plan, usage, estimated invoice | `GET /v1/billing` |
| `goodput chat "<prompt>"` | Chat completion, streamed (`--model`, `--system`, `--workload`, `--max-tokens`, `--no-stream`) | `POST /v1/chat/completions` |
| `goodput completions <shell>` | Shell completions for bash, zsh, fish, PowerShell, elvish | – |

## Global flags

| Flag | Env | Meaning |
|---|---|---|
| `--json` | | Print the API's JSON response unchanged (pipe it to `jq`) |
| `--profile <name>` | `GOODPUT_PROFILE` | Config profile to use |
| `--base-url <url>` | `GOODPUT_BASE_URL` | API origin, default `https://api.goodput.dev` |

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | Request rejected (400/409/422) or other failure |
| 2 | Bad command-line usage |
| 3 | Not authenticated (no key, or 401), or browser sign-in expired or was denied |
| 4 | Not allowed (403), including console-only endpoints |
| 5 | Not found (404) |
| 6 | Budget, plan or rate limit (402/429) |
| 7 | API unavailable (5xx) or network error |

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

## Browser sign-in

`goodput auth login` uses the OAuth 2.0 device authorization grant (RFC 8628):

1. It asks the API for a code (`POST /v1/auth/device` with `client: "goodput-cli"`, the key name, default `goodput-cli on <hostname>`, and the key profile, `prod` or `dev` with `--dev`).
2. It prints the console URL and the code, and opens the URL in your browser unless you pass `--no-browser` (or set `GOODPUT_NO_BROWSER`, or there is no display). The code and instructions go to stderr, so `--json` output stays clean.
3. You check the tool, key name and code in the console at `/device`, and approve or deny. Only approve a sign-in you just started yourself.
4. Meanwhile the CLI polls `POST /v1/auth/device/token` every `interval` seconds, waiting longer when the API answers `slow_down`. Once approved it saves the new key to the selected profile, like `auth use-key` does (with `--base-url` recorded if you gave one), and prints the account. It exits with code 3 if the code expires (15 minutes) or the sign-in is denied.

The key is a normal API key for the account, tagged `client: goodput-cli`; it shows in the console's key list and can be revoked there. Signing in again makes another key; the previous one keeps working until you revoke it.

## Key management

`GET /v1/keys` (and creating or revoking keys) currently requires a console session; API keys get `403`, including the key `auth login` saves. `goodput keys list` says so and points to <https://console.goodput.dev/keys>.
