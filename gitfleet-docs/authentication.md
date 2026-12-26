# Authentication

Use `auth` to create and manage provider profiles.

```bash
gitfleet auth login
gitfleet auth status
gitfleet auth token
gitfleet auth list
gitfleet auth switch work
gitfleet auth detect
```

`auth login` is an online validation flow. Gitfleet resolves the provider and
host, prompts for the token with masked `*` input feedback, verifies the token
against the provider account endpoint, and only saves the profile after the
provider accepts the token. A failed validation means the profile is left
unchanged.

`auth status` is both inventory and health check. It shows the active profile,
provider, host, token source, whether a token is configured, whether the live
validation succeeded, and the authenticated user when available. It exits
non-zero when the active token is missing or invalid.

Without `--provider`, Gitfleet knows `github.com`, `gitlab.com`, `codeberg.org`, and
`gitea.com`. Name the provider for any other host.

## Git Credentials

`auth setup-git` makes Git ask Gitfleet for the password of the active server.
Gitfleet answers only for the same scheme, host, and port as in a profile, so an
unencrypted remote does not receive the token of an HTTPS server.

A profile without a host is for the public host of its provider. A profile that names
that host goes before it.

## Token Storage

Profile metadata is stored at `~/.config/gitfleet/credentials.toml` with mode
`0600`. Tokens use the operating-system credential store by default. If no
native credential store is available, Gitfleet reports an error rather than
writing plaintext credentials.

Users who explicitly accept plaintext storage can opt in:

```bash
export GITFLEET_CREDENTIAL_STORE=file
gitfleet auth login
```

Plaintext storage is permission-protected but not encrypted. Use it only on a
trusted machine, and prefer the operating-system credential store whenever it is
available.

## Profile Lifecycle

Create profiles for long-lived identities and switch between them explicitly:

```bash
gitfleet auth login --profile personal
gitfleet auth login --profile work
gitfleet auth list
gitfleet auth switch work
```

`auth detect` is useful inside an existing clone because it can select the
profile that matches the current remote. `auth logout --profile NAME` removes
only one profile; omitting `--profile` removes all stored credentials after
confirmation.

## Automation

For headless systems and CI, set a provider token through the environment:

```bash
export GITFLEET_GITHUB_TOKEN=github_pat_...
export GITFLEET_GITLAB_TOKEN=glpat-...
export GITFLEET_FORGEJO_TOKEN=...
export GITFLEET_GITEA_TOKEN=...
```

These tokens are used for the default host of a provider only: `codeberg.org` for
Forgejo and `gitea.com` for Gitea. A server of your own needs a profile with a
stored token.

A token variable does not choose the provider. Without any profile, Gitfleet uses
GitHub, so only `GITFLEET_GITHUB_TOKEN` works on its own. For the others, choose
the provider once. This needs no prompt and stores no token:

```bash
export GITFLEET_FORGEJO_TOKEN=...
gitfleet config set provider forgejo
gitfleet issue list --repo owner/repository --json
```

It makes a profile called `default`. Use `gitlab` with `GITFLEET_GITLAB_TOKEN` and
`gitea` with `GITFLEET_GITEA_TOKEN`. In a home directory that already has profiles,
the command changes the selected one, and refuses when that has a token or a host,
so that a token never moves to another provider.

Use `GITFLEET_PROFILE` when automation needs a named profile. Destructive JSON
or non-interactive operations require `--yes`.

Use `gitfleet auth status --json` in automation when a script needs to confirm
the configured token is usable before running provider-backed work.

Keep CI tokens scoped to the commands the job runs. A read-only inventory job
should not receive delete permissions, and a release job should not receive
organization-admin permissions unless it also manages access.

## Token Scope Guidance

GitHub classic tokens commonly need `repo` for private repositories,
`workflow` for workflow file changes, `notifications` for inbox operations,
`read:org` or `admin:org` for organization access, `gist` for snippets,
package scopes for registry operations, `security_events` for security alerts,
`codespace` for development environments, and `delete_repo` for repository
deletion.

For fine-grained GitHub tokens, label listing requires repository `Issues: read`
or `Pull requests: read`, while creating, updating, renaming, and deleting
labels requires `Issues: write` or `Pull requests: write`.

For GitLab, `api` gives the complete Gitfleet command surface. Narrower tokens
such as `read_api`, `read_user`, `read_repository`, `write_repository`,
`create_runner`, and `manage_runner` can be used for smaller workflows. Label
template synchronization needs API access that can read and write project
labels.

Do not grant GitLab `sudo` or `admin_mode` for normal Gitfleet use.

Forgejo and Gitea create tokens under Settings, Applications. Each permission is
`read` or `write`, and `write` includes `read`:

| Commands | Permissions |
| -------- | ----------- |
| `auth login`, `auth status` | `read:user` |
| `repo list`, `repo view`, `code view`, `search repos` | `read:user`, `read:repository` |
| `repo create`, `repo edit`, `repo delete`, `repo fork create` | `write:user`, `write:repository` |
| The same for an organization | `write:organization` in addition |
| `label` | `write:issue`, `read:repository` |
| `issue`, milestones, comments, and reactions | `write:issue`, `read:repository` |
| `change`, `release` | `write:repository`, and `read:issue` to view |
| `search issues` | `read:issue`, `read:repository` |
| `repo star`, `identity` | `write:user` |
| `pipeline`, `runner`, `secret`, `variable`, `webhook`, `wiki` | `write:repository` |
| `policy` | `write:repository`, and `read:user` to protect a tag |
| `access` | `write:organization` |
| `inbox` | `write:notification` |
| `registry` | `read:package` |
| `template` | `read:repository` |
| `license` | `read:misc` |

A token can also be limited to public repositories. Private ones then look as if
they did not exist.
