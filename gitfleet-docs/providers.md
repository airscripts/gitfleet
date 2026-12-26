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
| Pipeline runs, webhooks, teams, notifications | Yes | Yes | Yes | Yes |
| Pipeline definitions | Yes | Yes | No | Yes |
| Invitations to an organization | Yes | Yes | No | No |
| Issue templates, runners, variables, licenses | Yes | Yes | Yes | Yes |
| Repository policies and package registry | Yes | Yes | Yes | Yes |
| Environments, deployments, snippets | Yes | Yes | No | No |
| Projects, Pages, discussions, security alerts, dev environments | Yes | No | No | No |
| Analytics, rulesets, merge automation, dependency and advisory APIs | Yes | No | No | No |
| Repository secrets | Yes | No | Yes | Yes |
| Attestations | Yes | No | No | No |
| Wikis and protected tags | No | Yes | Yes | Yes |

"No" for Forgejo and Gitea means that the server has no API for it, and Gitfleet
says so without asking the server.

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

Its API has no list of workflows, so `pipeline list-def` and `pipeline view-def`
are unsupported. `pipeline trigger ci.yml` works with the name of the file.

## Gitea

```bash
gitfleet auth login --provider gitea --profile gitea
gitfleet auth login --provider gitea --host git.example.com --profile home
```

Code search needs Gitea 29 or newer. Older servers answer that it was not found.
`search issues` has no sorting.

Workflows have the name of their file as an ID, such as `ci.yml`. Secrets and
variables can have a description, and `set` keeps it.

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
- `pipeline list-runs --filter status=...` takes the words of the server. A run that
  waits is `waiting` on Forgejo and `queued` on Gitea.
- Secrets reach the server through the connection and are encrypted there, so there is
  no `secret public-key`. The server writes the names of secrets and variables in
  capitals.
- `variable list` hides the values. `gitfleet api` shows them.
- A webhook event that the server does not know is an error, and no webhook is created.
- `policy branch-protection set` creates a rule that also holds for administrators and
  allows changes only through a merge. A branch has to exist, and one that a rule covers
  already, also through a pattern such as `release/*`, is left as it is. The answer then
  shows that rule, and has `"changed": false` in JSON. Protect a branch that does not
  exist yet with a pattern such as `main*`. An older rule stays in effect for the
  branches that a new pattern covers too.
  `get` also finds the rule whose pattern covers the branch, and `delete` wants the
  exact name of the rule.
- `policy tag-protection create` lets only you create such tags, because the server
  asks for at least one person. Add others in the settings of the repository. `delete`
  takes the number that `list` shows.
- People join an organization through its teams, so `access org invite` is unsupported.
  `access team create` makes a team that can read, and that has no members and no
  repositories yet.
- `wiki edit` never creates a page. `wiki view` takes the exact title or the path from
  `wiki list`. `wiki edit` and `wiki delete` take the title, and a path only when several
  pages share a title.
- `registry list` has one entry for each version of a package, and `registry view` shows
  the newest one with the names of the others.
- Notifications have no reason, and `inbox list --participating` is unsupported.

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
