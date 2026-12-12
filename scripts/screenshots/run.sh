#!/usr/bin/env bash
# Regenerate the README screenshots in docs/assets/.
#
#   scripts/screenshots/run.sh            # help.png only: needs nothing but a build
#   scripts/screenshots/run.sh --live     # also quickstart.png and estimate.png
#   scripts/screenshots/run.sh --login    # help.png and login.png
#
# --live runs real commands against whatever API the active profile points at,
# so point it at a local Goodput API, never at production with a real account.
# The committed captures were made against a local build of the Goodput API
# (goodput-dev/api-goodput-dev, private) with a scratch Postgres and Redis,
# workloads `support-bot` and `contract-review`, and simllm
# (goodput-dev/simllm) as the OpenRouter upstream (OPENROUTER_API_BASE), so
# model replies are simllm's synthetic text. Keep simllm's replies short (an
# output length around 12 tokens): the gateway counts streamed output as at
# least one token per 4 bytes, and simllm's whole-word tokens are longer than
# that, so a long reply is cut at `--max-tokens 40` and the receipt then shows
# a failed outcome. Set GOODPUT_CONFIG to a throwaway
# config file and run `goodput --base-url http://127.0.0.1:<port> auth use-key
# <key>` first.
#
# --login runs `goodput auth login --no-browser` against the active profile's
# API and approves the sign-in itself through the console's approval endpoint,
# as the console page would: set GOODPUT_SESSION_COOKIE to a console session
# cookie (`gp_session=…`) for that API. The committed capture used a local
# build of the API from goodput-dev/api-goodput-dev (scratch Postgres and
# Redis, CONSOLE_URL=https://console.goodput.dev) with a test user's session.
#
# Rendering needs a headless Chromium (Playwright's, or set TERMSHOT_CHROME).
set -euo pipefail

cd "$(dirname "$0")/../.."
cargo build --release --quiet
export PATH="$PWD/target/release:$PATH"
shot="python3 scripts/screenshots/termshot.py"
mkdir -p docs/assets

$shot -o docs/assets/help.png -t "goodput --help" --script scripts/screenshots/help.sh

mode="${1:-}"
[[ "$mode" == "--live" || "$mode" == "--login" ]] || exit 0

# Build a transcript: a prompt line, then the command's output from a real pty
# (the same way termshot's --script mode runs it), for each command.
log=$(mktemp)
trap 'rm -f "$log" "$log.out"' EXIT
run() {
  [[ -s "$log" ]] && echo >>"$log"
  printf '\e[92m$ \e[0m\e[1m%s\e[0m\n' "$*" >>"$log"
  script -qefc "stty cols 100 2>/dev/null; $*" /dev/null | tee "$log.out" >>"$log"
}

if [[ "$mode" == "--login" ]]; then
  : "${GOODPUT_SESSION_COOKIE:?set GOODPUT_SESSION_COOKIE=gp_session=… (see the comments)}"
  base=$( (goodput --json auth status 2>/dev/null || true) | python3 -c 'import json,sys; print(json.load(sys.stdin)["base_url"])')
  : >"$log"
  : >"$log.out"
  # Approve the request as soon as the code is printed.
  (
    for _ in $(seq 100); do
      code=$(grep -oE '[B-Z]{4}-[B-Z]{4}' "$log.out" | head -n 1 || true)
      if [[ -n "$code" ]]; then
        sleep 2
        curl -fsS -X POST "$base/v1/auth/device/approve" -H "cookie: $GOODPUT_SESSION_COOKIE" \
          -H 'content-type: application/json' -d "{\"user_code\":\"$code\"}" >/dev/null
        exit 0
      fi
      sleep 0.2
    done
    echo "no sign-in code seen" >&2
  ) &
  run 'goodput auth login --no-browser --name "goodput-cli on laptop"'
  wait
  run 'goodput auth status'
  $shot -o docs/assets/login.png -t "goodput auth login · auth status" --ansi "$log"
  exit 0
fi

: >"$log"
run 'goodput chat "Classify this ticket: my order arrived damaged" --workload support-bot --max-tokens 40'
receipt=$(grep -o 'rcpt_[A-Z0-9]*' "$log.out" | head -n 1)
run "goodput receipts show $receipt"
$shot -o docs/assets/quickstart.png -t "goodput chat · receipts show" --ansi "$log"

: >"$log"
run 'goodput estimate --current-model anthropic/claude-opus-5.5 --requests-per-month 200000 --description "Classify support tickets into five categories"'
run 'goodput guards list'
$shot -o docs/assets/estimate.png -t "goodput estimate · guards list" --ansi "$log"
