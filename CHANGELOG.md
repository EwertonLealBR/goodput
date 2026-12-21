# Changelog

All notable changes to the `goodput` CLI and the `goodput-client` crate are
recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

No release has been tagged yet. The first one will contain:

### Added

- `goodput` CLI and the `goodput-client` crate.
- `auth login` (browser device-flow sign-in that saves a key per profile), `auth use-key`, `auth status` and `auth logout`.
- Workloads (`list`, `show`, `estimate`, `performance`) with cost per successful outcome, model mix and per-model latency.
- Suggestions, runs, receipts (including JSON Lines export), outcome reporting and pre-flight cost estimates.
- Guards with budgets and a kill switch, billing summary, streamed `chat` through `goodput/auto`, and shell completions.
- Global `--json`, `--profile` and `--base-url` flags.
- Release archives with SHA-256 checksums for Linux, macOS and Windows.

[Unreleased]: https://github.com/goodput-dev/goodput/commits/main
