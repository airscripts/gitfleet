# Gitfleet

[![Main](https://github.com/airscripts/gitfleet/actions/workflows/main.yml/badge.svg)](https://github.com/airscripts/gitfleet/actions/workflows/main.yml)
[![Coverage](https://img.shields.io/badge/coverage-89.21%25-brightgreen)](https://github.com/airscripts/gitfleet/actions/workflows/test.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![LOC](https://img.shields.io/badge/loc-64957-blue)](gitfleet-scripts/loc.sh)
[![Tests](https://img.shields.io/badge/tests-1954-blue)](gitfleet-scripts/tests.sh)

Command every repository as one fleet.

![Gitfleet](gitfleet-assets/cover.png)

## Overview

Gitfleet is a provider-neutral CLI for managing repositories across GitHub,
GitLab, Forgejo, and Gitea. It keeps one product vocabulary for repository lifecycle, changes,
issues, pipelines, releases, security, access, and fleet workflows while still
respecting real provider capability differences.

Human-readable output is the default. Automation can opt into structured output
with `--json`. The `gitfleet` and `gf` binaries are equivalent.

## Providers

| Provider | Default host | Use with Gitfleet |
| -------- | ------------ | ----------------- |
| GitHub   | `github.com` | GitHub repositories and GitHub Enterprise hosts configured with `--host` |
| GitLab   | `gitlab.com` | GitLab.com and self-managed GitLab hosts configured with `--host` |
| Forgejo  | `codeberg.org` | Codeberg and self-hosted Forgejo servers configured with `--host` |
| Gitea    | `gitea.com` | Gitea.com and self-hosted Gitea servers configured with `--host` |

Gitfleet checks capabilities at runtime. If the active provider cannot perform
an operation, Gitfleet reports that capability as unsupported instead of
pretending every provider has the same behavior.

## Installation

Install or update Gitfleet on Linux and macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/airscripts/gitfleet/main/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/airscripts/gitfleet/main/install.ps1 | iex
```

The installer takes the latest release, checks it against its `SHA256SUMS`, and
starts it once before it replaces anything. It puts `gitfleet` and its short
name `gf` in `~/.local/bin`, or in `%LOCALAPPDATA%\Programs\Gitfleet\bin` on
Windows, and says how to add that folder to your `PATH`. It never overwrites a
program of another project that has the same name.

These environment variables change what it does, for example with
`| GITFLEET_VERSION=0.2.0 sh` at the end of the first command:

| Variable | Purpose |
| --- | --- |
| `GITFLEET_VERSION` | Installs another version than the latest, such as `0.2.0`. |
| `GITFLEET_PREFIX` | Uses the `bin` folder in this folder. |
| `GITFLEET_RELEASE_BASE` | Takes the release files from another address, `https://` or `file://`. |

The Linux programs need glibc: 2.39 or newer up to release 0.2.0, and 2.28 or newer
in later releases. There is no build for musl systems such as Alpine. Where a
release does not run, build Gitfleet with Cargo and Rust 1.89 or newer:

```bash
cargo install --locked --git https://github.com/airscripts/gitfleet gitfleet
```

You can also download an archive from
[GitHub Releases](https://github.com/airscripts/gitfleet/releases) and unpack it
yourself.

From a checkout, Cargo installs what is there:

```bash
cargo install --path gitfleet

gitfleet version
gf version
```

After pulling new source changes, reinstall the local package:

```bash
cargo install --path gitfleet --force
```

From a checkout, the root Makefile provides the same development workflow:

```bash
make install
make verify
```

## Quick Start

```bash
gitfleet auth login
gitfleet auth status
gitfleet repo list
gitfleet issue list --repo owner/repository
```

Use nested help for the current command surface:

```bash
gitfleet help
gitfleet help repo
gitfleet help pipeline list-runs
```

## Documentation

The full Markdown documentation lives in [gitfleet-docs/](./gitfleet-docs/).
The static homepage source lives in [gitfleet-site/](./gitfleet-site/).
Canonical cover, logo, and favicon files live in
[gitfleet-assets/](./gitfleet-assets/).

- [Concepts](./gitfleet-docs/concepts.md)
- [Providers](./gitfleet-docs/providers.md)
- [Authentication](./gitfleet-docs/authentication.md)
- [Configuration](./gitfleet-docs/configuration.md)
- [Command Reference](./gitfleet-docs/commands/README.md)
- [Workflows](./gitfleet-docs/workflows/README.md)
- [Safety](./gitfleet-docs/safety.md)
- [Troubleshooting](./gitfleet-docs/troubleshooting.md)
- [Deprecations](./DEPRECATIONS.md)
- [Architecture Overview](./gitfleet-docs/architecture-overview.md)
- [Documentation Guide](./gitfleet-docs/documentation-guide.md)

## Development

Install Lefthook once after cloning or when recreating local Git metadata:

```bash
lefthook install
```

Required gates from the repository root:

```bash
cargo fmt --check
CARGO_BUILD_JOBS=4 cargo clippy -- -D warnings
CARGO_BUILD_JOBS=4 cargo check --workspace
CARGO_BUILD_JOBS=4 cargo test --workspace
CARGO_BUILD_JOBS=4 cargo llvm-cov --fail-under-lines 80 --workspace
CARGO_BUILD_JOBS=4 cargo build --release
```

Coverage must remain at or above 80 percent. See [AGENTS.md](./AGENTS.md) for
crate boundaries, coding style, testing rules, playbooks, and release rules.

The static homepage has its own Node-based quality gate and is intentionally
kept separate from Rust CLI LOC, test, and coverage metrics:

```bash
cd gitfleet-site
pnpm verify
```

The site gate uses Prettier for formatting, ESLint plus `astro check` for
linting/type diagnostics, Vitest for unit and build-output integration tests,
Playwright for mocked browser coverage, and Astro's static build. Brand
graphics live in [gitfleet-assets/](./gitfleet-assets/).

## Security

Report vulnerabilities using the private process in [SECURITY.md](./SECURITY.md)
and do not open a public issue. Never include tokens or other credentials in
reports; use redacted `--debug` output for ordinary bug reports.

## Support

For usage help, run `gitfleet help [command...]`. For reproducible bugs, open an
issue with the Gitfleet version, operating system, command, expected behavior,
actual behavior, and redacted `--debug` output.

## Contributing

Read [CONTRIBUTING.md](./CONTRIBUTING.md) before proposing a change.

## Sponsorship

Gitfleet is maintained by Airscripts. If it helps your team manage repositories
more effectively, sponsor ongoing maintenance and provider coverage through
[GitHub Sponsors](https://github.com/sponsors/airscripts).

## License

MIT. See [LICENSE](./LICENSE).
