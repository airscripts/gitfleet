# Providers

Gitfleet includes GitHub, GitLab, Forgejo, and Gitea providers.

| Provider | Default host | Typical profile |
| -------- | ------------ | --------------- |
| GitHub   | `github.com` | `gitfleet auth login --provider github` |
| GitLab   | `gitlab.com` | `gitfleet auth login --provider gitlab` |
| Forgejo  | `codeberg.org` | `gitfleet auth login --provider forgejo` |
| Gitea    | `gitea.com` | `gitfleet auth login --provider gitea` |

Use `--host` for GitHub Enterprise or self-managed GitLab hosts:

```bash
gitfleet auth login --provider github --host github.example.com --profile work
gitfleet auth login --provider gitlab --host git.example.com --profile work-gitlab
```

Forgejo and Gitea servers have an address of their own. See
[Forgejo](#forgejo), [Gitea](#gitea), and
[Self-hosted Servers](#self-hosted-servers).

## Capability Summary

| Command capabilities | GitHub | GitLab | Forgejo | Gitea |
| -------------------- | ------ | ------ | ------- | ----- |
| Repositories, labels, identity, browse, raw API | Yes | Yes | Yes | Yes |
| Repository and issue search, file contents | Yes | Yes | Yes | Yes |
| Code search | Yes | Yes | No | Gitea 29 or newer |
| Changes, reviews, issues, milestones, releases | Yes | Yes | Yes | Yes |
| Pipelines, webhooks, access, notifications | Yes | Yes | Not yet | Not yet |
| Templates, environments, runners, variables | Yes | Yes | Not yet | Not yet |
| Deployments, licenses, snippets | Yes | Yes | Not yet | Not yet |
| Repository policies and package registry | Yes | Yes | Not yet | Not yet |
| Projects, Pages, discussions, security alerts, dev environments | Yes | No | No | No |
| Analytics, rulesets, merge automation, dependency and advisory APIs | Yes | No | No | No |
| Attestations and repository secrets | Yes | No | No | No |
| Wikis and protected tags | No | Yes | Not yet | Not yet |

"Not yet" means that Gitfleet reports the capability as unsupported today,
although the server may offer it. `gitfleet api` reaches those parts of a server
in the meantime.

Provider APIs can still differ inside a supported command family. Check
`gitfleet auth status` to inspect the active provider and declared
capabilities.

All providers support label templates, in-place label renaming, and
`label sync`. They preserve issue/change references when a label is
renamed through their label-update APIs. A template rename is refused when the
destination already exists, rather than deleting either label or attempting an
implicit merge.

## Forgejo

```bash
gitfleet auth login --provider forgejo --profile codeberg
gitfleet auth login --provider forgejo --host git.example.com --profile home
```

Forgejo has no API for code search, so `code search` and `search code` report it
as unsupported. `search issues --sort` accepts the orders of Forgejo, such as
`latest`, `oldest`, or `mostcomment`, and there is no separate `--order`.

## Gitea

```bash
gitfleet auth login --provider gitea --profile gitea
gitfleet auth login --provider gitea --host git.example.com --profile home
```

Code search needs Gitea 29 or newer. Older servers answer that it was not found.
`search issues` has no sorting.

## What Forgejo and Gitea Share

- A repository is public or private. `internal` follows from the visibility of
  its owner, so Gitfleet refuses to set it.
- `pushed_at` is empty in repository output, because these servers only record
  the last change of any kind.
- A draft change is one whose title starts with `WIP:`, and Gitfleet adds that for
  `--draft`. A server can use other words, and then the change is not a draft.
- Reactions have no ID, so they are listed with `0` and cannot be deleted.
- The number of a milestone is its ID, which counts for the whole server.
- `release delete` looks for the tag first, and takes a number as an ID when there
  is no such tag.
- Issues show up in `issue list` without pull requests. `search issues` uses an
  index that the server fills in the background, so a new issue can be missing for a
  moment.
- Labels can differ only in case. Gitfleet prefers the exact name.
- When a repository was renamed, commands that read follow its old name.
  Commands that change something ask for the new one.
- `repo create --owner` needs `--owner-type org` for an organization.

## Self-hosted Servers

`--host` accepts a hostname, a port, and the path that the server is under:

```bash
gitfleet auth login --provider forgejo --host git.example.com:8443 --profile home
gitfleet auth login --provider gitea --host example.com/git --profile office
gitfleet auth login --provider gitea --host http://127.0.0.1:3000 --profile local
```

Gitfleet uses HTTPS. Plain HTTP has to be written out, as in the last example. The
token then crosses the network unencrypted, so keep that to a server on the same
machine or on a network you trust.

Forgejo and Gitea accept the same commands, but name the one that really runs:
where they differ, Gitfleet does what the named one supports. Always pass
`--provider` for a server of your own, because Gitfleet does not guess it from the
hostname.

SSH clone addresses use only the hostname. When SSH listens on another port, set
that in `~/.ssh/config`:

```text
Host git.example.com
    Port 2222
```

## Where a Token Goes

For Forgejo and Gitea, Gitfleet sends a token only to the scheme, host, and port of
its profile. It does not follow a redirect or a link to another page of results
that leads to another server.

## How To Choose a Profile

Use one profile per account and host. A personal GitHub account, a work GitHub
Enterprise account, and a self-managed GitLab account should be separate
profiles. That separation keeps repository targeting predictable and avoids
accidentally sending a command to the wrong provider host.

```bash
gitfleet auth login --provider github --profile personal
gitfleet auth login --provider github --host github.example.com --profile work
gitfleet auth login --provider gitlab --host git.example.com --profile work-gitlab
```

Use `gitfleet auth detect` inside a clone when you want Gitfleet to match the
current remote to a configured profile.

## Unsupported Behavior

Unsupported commands are part of normal provider-neutral use. They usually mean
the selected provider does not expose the feature through the capability Gitfleet
requires. Switch to a profile for a provider that supports the capability, or
choose the closest supported Gitfleet command family for the actual job.
