# Security

## Reporting a vulnerability

Please report security problems privately, not in a public issue or pull request:

- **Preferred:** GitHub's private vulnerability reporting on this repository: [Security → Report a vulnerability](https://github.com/goodput-dev/goodput/security/advisories/new).
- **Or email** [security@goodput.dev](mailto:security@goodput.dev).

Include what you found, the version (`goodput --version`) and platform, and steps or a proof of concept that reproduce it. We aim to acknowledge a report within 72 hours, keep you updated while we fix it, and credit you in the advisory unless you would rather not be named. Please give us a reasonable chance to ship a fix before disclosing publicly.

## Scope

This repository covers the `goodput` CLI and the `goodput-client` crate. Examples of what we want to hear about:

- API keys or other secrets leaking: written to logs, error messages, `--json` output or shell history by the CLI itself, or stored with permissions wider than the user's own.
- Requests sent somewhere other than the configured `--base-url`, or credentials sent over a connection that should not carry them.
- Anything in a release archive that does not match its published `SHA256SUMS.txt`.

Problems in the hosted Goodput service (`api.goodput.dev`, `console.goodput.dev`) are also welcome through the same channels.

## Supported versions

Fixes go into the latest release. Upgrade to it before reporting, and check that the problem is still there.
