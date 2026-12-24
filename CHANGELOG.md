# Changelog

All notable Gitfleet changes are documented here using Keep a Changelog and
Semantic Versioning.

## [Unreleased]

### Added

- Added `install.sh` and `install.ps1`, which install or update Gitfleet on
  Linux, macOS, and Windows after checking the checksum.
- Added Forgejo and Gitea as providers, with `codeberg.org` and `gitea.com` as
  their default hosts and any other server through `--host`, including a port, a
  path, and plain HTTP when it is written out. They support repositories, labels,
  search, code, browsing, identity, raw API requests, changes, reviews, issues,
  milestones, releases, pipelines, runners, secrets, variables, webhooks, teams,
  protected branches and tags, wikis, packages, notifications, issue templates, and
  licenses.
- `secret set`, `variable set`, and `config set` ask for the value at a terminal when it is
  left out, and `--stdin` reads it from standard input. `webhook create --secret-stdin` does
  both for its secret. That keeps secrets out of the arguments, which other users of a machine
  can see.

### Changed

- An empty secret is an error for all providers, so `secret set NAME ''` and
  `webhook create --secret ''` fail now.
- `workspace archive` also archives repositories on the servers of other profiles,
  when exactly one profile fits a server, instead of skipping them. The question
  before it names the servers and the number of repositories, each result names its
  profile, and `GITFLEET_PROFILE` limits it to one profile.
- `gitfleet config set provider` chooses the provider of a profile without a token
  or a host, so that a token variable is enough for GitLab, Forgejo, and Gitea.
- The provider of the current folder is looked up in the profiles before the public
  hosts, and an unknown host says how to add a profile.
- The Linux binaries run on glibc 2.28 and newer, such as Debian 10 and Ubuntu
  20.04, instead of needing glibc 2.39.

### Deprecated

- Secrets as arguments, which other users of a machine can see: the value of `secret set`, the
  option `--secret` of `webhook create`, and the value of a secret key of `config set`, such as
  `token`. They still work, warn on standard error, and go in 0.5.0. Leave the value out to
  type it, or use `--stdin`, or `--secret-stdin` for a webhook. `DEPRECATIONS.md` has the
  policy and the list.

### Fixed

- `policy branch-protection set` keeps a protection that is there already. On GitHub it
  dropped the required reviews, the required checks, and the restrictions. It now shows
  what is there and says that nothing changed, as on GitLab, where it failed before.
  On GitLab, a pattern that would weaken a stricter rule is an error, because the weakest rule
  wins there.
- `--dry-run` no longer lets a command make its change. Commands such as `issue create`,
  `secret set`, and `repo rename` ignored it, and now show what they would do. `auth login`
  and `change merge` stop with exit code 3, because a preview of them would be a guess.
  Previews fail where the command would fail before its change, such as for a missing
  target. Those of raw requests no longer show the values in the body and the query.
- Raw API requests refuse a path with backslashes, which could leave the API of the
  provider.
- The repository of an SSH remote with a port, such as
  `ssh://git@git.example.com:2222/owner/repository.git`, no longer includes the
  port.

### Security

- `config set` and `config get` hide the value of every key whose name says that it holds a
  secret, such as `github_token`, `api-key`, and `passphrase`. They showed some of them.
- The error for an invalid credentials file names the line instead of quoting it, because the
  line can hold a token.
- `gitfleet git-credential` compares the scheme that Git asks for, so an
  unencrypted remote no longer receives the token of an HTTPS server.
- Updated dependencies to clear known security advisories in TLS, QUIC, JSON
  parsing, URL handling, and the library that seals repository secrets.

## [0.2.0] - 2026-09-13

### Added

- Added declarative label templates, safe in-place label renaming, additive or
  replacement synchronization for GitHub and GitLab, and a root Makefile for
  the standard development workflow.
- Added a `gitfleet-docs/` documentation set with command, workflow,
  provider, configuration, testing, release, and troubleshooting pages so users
  can understand each command family by purpose, timing, examples, provider
  behavior, safety notes, and automation usage.
- Added bulk repository cloning with `gitfleet repo clone --all`, scoped by
  exactly one of `--org` or `--user`, including dry-run reports, JSON output,
  HTTPS or SSH clone URLs, depth control, configurable concurrency, existing
  directory skips, and per-repository failure reporting.
- Added bulk clone filters for forks and archived repositories through
  `--include-forks` and `--include-archived`; both are excluded by default for
  safer fleet bootstrapping.
- Added unit, CLI integration, snapshot-help, and live-playbook coverage for
  bulk repository clone behavior.
- Added explicit `--page` support to paginated list and search commands so
  users can request a concrete 1-based provider page alongside `--limit`.
- Added `gitfleet-site/`, a static Astro homepage with light and dark themes
  for discovering Gitfleet, downloading releases, starring the project, and
  reaching the GitHub-hosted docs.
- Added Gitfleet site jobs to the existing verify, build, and test workflows
  with pnpm install, Prettier format checks, ESLint source linting, Astro
  lint/type checks, Vitest unit tests, static build, build-output integration
  tests, and Playwright end-to-end tests against a mocked GitHub stars API.
- Added typed site content fixtures and tests for homepage links, terminal tips,
  metadata, footer theme toggle placement, skip-link landmarks, and static
  output behavior.
- Added nested Agentskill guidance for `gitfleet-core/`,
  `gitfleet-providers/`, `gitfleet/`, and `gitfleet-site/`, with the root
  documents remaining the nearest parent.

### Changed

- Expanded repository documentation and workflow guides with more descriptive
  product and usage context for single clone, bulk clone, dry-run, and JSON
  automation scenarios.
- Updated maintainer guidance to keep `gitfleet-docs/` synchronized with
  command, flag, output, safety, provider-support, and workflow changes.
- Refreshed README repository metrics for the current source and test suite.
- Changed `auth login` to validate tokens with the selected provider before
  saving them, and changed the password prompt to show masked input feedback.
- Expanded `auth status` so it reports the active profile, token source,
  whether a token is configured, and live validation details for the active
  credential.
- Reduced bulk operation memory use by sharing the prepared work list across
  concurrent workers instead of cloning it once per worker.
- Restyled the Gitfleet homepage around the existing header, ASCII hero,
  terminal, and footer skeleton with layered sonar atmosphere, Plus Jakarta Sans
  and IBM Plex Mono, refined light and dark surfaces, and glass terminal chrome.
- Polished Gitfleet homepage viewports so phone, tablet, and desktop layouts
  feel native, with a compact mobile nav, a later two-column split, and
  touch-safe controls.
- Replaced the homepage radar glyph with the Gitfleet hexagon ship mark as
  resized PNG assets for the header and favicon.
- Added a 1280x640 cyan Open Graph cover with the white GF mark, and gathered
  cover, logo, and favicon files under `gitfleet-assets/`.
- Rounded the README cover image corners enough to read as a card without
  changing the 1280x640 layout.
- Structured the Astro homepage with dedicated layout, component, data, and
  browser-script modules so the site can scale beyond a single page without
  concentrating markup, content, and behavior in one file.
- Updated Gitfleet site CI jobs to run on Node.js 24 with Node 24-compatible
  `actions/setup-node@v7` and `pnpm/action-setup@v6` actions.
- Loaded the GitHub star count on the homepage Star On GitHub button in the
  browser after page load, keeping the count empty in static HTML.
- Hardened homepage landmarks, skip-link keyboard access, tap targets, and
  assistive names so the production build can meet a 95 Lighthouse floor.
- Added a system color theme to the homepage footer control, cycling light,
  dark, and operating-system preference.
- Drew the homepage GITFLEET banner as font-independent SVG geometry so
  box-drawing columns stay aligned on mobile browsers that substitute fonts or
  inflate small text.
- Removed the glow from the cyan FLEET letters in the homepage ASCII banner.
- Pointed gitfleet-site source imports at `src/` through the `@/` alias.
- Installed Agentskill in CI from the GitHub release action instead of
  crates.io, where the CLI is not published.

## [0.1.0] - 2026-07-17

### Added

- Domain model, capability contracts, and provider registry built around
  provider-neutral abstractions, with GitHub and GitLab as built-in
  providers.
- Shared command families that the CLI uses through a single
  operation catalog.
- Workspace execution that runs in-process with bounded concurrency and
  produces stable, per-repository results.
- The `gitfleet` and `gf` executable names, which expose the same command
  surface.
- Manage pull requests, reviews, issues, discussions, and notifications with
  the `change`, `review`, `issue`, `discussion`, and `inbox` commands.
- Set up repositories, governance, policies, project planning, wikis, sites,
  labels, templates, and licenses with the `repo`, `govern`, `policy`,
  `planning`, `wiki`, `site`, `label`, `template`, and `license` commands.
- Handle CI/CD pipelines, releases, package registries, dev environments,
  deployments, environments, runners, and webhooks with the `pipeline`,
  `release`, `registry`, `dev`, `deploy`, `environment`, `runner`, and
  `webhook` commands.
- Audit dependencies, advisories, attestations, security policies, secrets,
  and variables with the `deps`, `advisory`, `attestation`, `security`,
  `secret`, and `variable` commands.
- Search code, manage access and identity, view analytics, create snippets,
  browse resources, and call the API directly with the `search`, `code`,
  `access`, `identity`, `analytics`, `snippet`, `browse`, and `api` commands.
- Authenticate, manage workspaces, set up aliases, generate shell completions,
  configure Gitfleet, and show help or version information
  with the `auth`, `workspace`, `alias`, `completion`, `config`,
  `help`, and `version` commands.
- GitLab provider capabilities including reviews, milestones, snippets,
  protected branches and tags, environments, and package registry operations.
- Insta snapshot tests for CLI help text and provider wire payload
  normalization.
- Lefthook pre-commit checks for formatting, clippy, workspace compilation, and
  the coverage gate.
- Reversible GitHub and GitLab live API playbooks covering every retained
  command family, including positive, negative, and cleanup paths.
- Raw API support for GET, POST, PUT, PATCH, and DELETE requests.
- A documented `.env.example` covering supported Gitfleet and live-playbook
  environment variables.
- Transparent provider pagination, retry handling, and rate-limit reporting
  for read operations.
- Provider capability introspection and contract validation for reliable
  cross-provider command discovery.
- Workspace archive operations and idempotent repository state changes.
- Executable command aliases with argument forwarding, quoting, cycle
  detection, and canonical-command protection.
- Change-request merging with merge, squash, and rebase methods.

### Changed

- Replaced the old GitHub-only identity with Gitfleet's own product name,
  configuration paths, environment variables, and release line.
- Moved all provider HTTP and REST integrations behind the provider clients so
  no provider details leak into shared code.
- Renamed provider-specific command names to portable Gitfleet terms,
  including `change` for pull requests, `pipeline` for CI, `planning` for
  projects, `site` for pages, `snippet` for gists, and `dev` for codespaces.
- Defaulted provider tokens to operating-system credential storage, with an
  explicit `GITFLEET_CREDENTIAL_STORE=file` compatibility option for
  permission-protected plaintext storage.
- Standardized every Gitfleet environment variable on the `GITFLEET_` prefix.
- Routed provider clients through the resolved profile host and credentials,
  including GitHub public API routing and GitLab filter handling.
- Made unsupported provider behavior explicit through capability errors,
  including GitHub wikis and protected tags; protected-tag operations remain
  available on GitLab.
- Hardened credential, configuration, provider-client, repository, prompt,
  output, and workspace behavior for interactive and automated use.
- Added MSRV, macOS, Windows, dependency-policy, and vulnerability validation
  to continuous integration.

### Fixed

- Corrected GitHub and GitLab repository creation, initialization, forking,
  editing, archival, and deletion behavior.
- Corrected issue and change comment routing, provider project identifiers,
  raw API mutation methods, and structured mutation output.
- Corrected GitHub package enumeration, project operations, repository
  rulesets, Pages lifecycle handling, and capability reporting.
- Corrected GitLab code browsing and search, including defaulting file reads to
  `HEAD`, plus label, variable, pipeline, release, environment, package, and
  repository policy operations.
- Corrected confirmation and non-interactive safeguards for destructive
  commands, including JSON and dry-run workflows.
- Corrected profile resolution, repository detection, credential handling,
  workspace partial-failure reporting, and provider-specific remote parsing.
- Corrected provider URL and path encoding, enterprise wiki safeguards,
  response cleanup, credential persistence, workspace routing, and provider
  contract handling.
- Expanded provider integration coverage and normalization checks for both
  providers; the workspace now exceeds the required 80 percent line-coverage
  gate.

### Removed

- Removed Copilot, agent tasks, agent skills, prompt preview, and
  GitHub-compatible extension commands.
- Removed automatic `gh` proxying and parity-only compatibility behavior.
- Removed legacy executable aliases and configuration migration from the
  previous CLI.
- Removed the `gitfleet-tui` crate and the `gitfleet tui` command. Gitfleet
  is now a CLI-only product.
- Removed unreachable GitHub wiki endpoint code because GitHub does not expose
  a supported wiki API.
