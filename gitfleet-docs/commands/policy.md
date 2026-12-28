# policy

## Purpose

`policy` manages repository protection policies.

## Why This Exists

Branch and tag protection are core repository controls, but providers expose
them differently.

## When To Use It

Use `policy` to inspect, set, or remove branch protection and tag protection.

## Before You Run

Use a profile with repository administration permission. Know the branch name or
tag pattern you are changing. Policy removal can immediately weaken protections
for merges, force pushes, releases, or tag creation.

## Common Commands

- `gitfleet policy branch-protection get main --repo owner/repository`
- `gitfleet policy branch-protection set main --repo owner/repository`
- `gitfleet policy branch-protection delete main --repo owner/repository --yes`
- `gitfleet policy tag-protection list --repo group/project`
- `gitfleet policy tag-protection create "v*" --repo group/project`
- `gitfleet policy tag-protection delete <rule-id> --repo group/project --yes`

## Provider Support

All providers support repository policies. GitLab, Forgejo, and Gitea support protected
tags through `policy tag-protection`; GitHub reports protected tags as
unsupported and should use [govern](./govern.md) rulesets where appropriate.

`branch-protection set` leaves a branch alone that is protected already, shows what
protects it, and returns `"changed": false` in JSON. When the protection cannot be read,
nothing is written.

On GitHub, reading and writing are two requests, and the second replaces the whole
protection. One that somebody adds in the moment between them is lost, so do not run `set`
while others change the rules of that branch.

GitLab follows the weakest of all rules for a branch. A pattern such as `release/*` is an
error there when it would weaken a stricter rule, such as one that lets nobody merge into
`release/1`. Protect the other branches by their names, or change the rules in the
settings of the repository.
On Forgejo and Gitea, the rule that is there already stays in effect.

To change an existing protection, use the settings of the repository on the server, or
send all of it with [api](./api.md). On GitHub:

```bash
gitfleet policy branch-protection get main --repo owner/repository --json
gitfleet api put --endpoint /repos/owner/repository/branches/main/protection --body '...'
```

GitHub removes every rule that the body leaves out, and the body has another form than the
answer of `get`.

`tag-protection create` lets only you create such tags. See
[Providers](../providers.md#what-forgejo-and-gitea-share).

## Safety Notes

Removing protection can expose branches or tags. Delete operations require
confirmation or `--yes`.

Setting and deleting a rule have a preview with `--dry-run`.

## JSON/Automation Notes

Use `--json` for policy inventory and drift detection.

## Related Commands

See [govern](./govern.md), [security](./security.md), and [access](./access.md).
