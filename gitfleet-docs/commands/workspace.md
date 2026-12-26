# workspace

## Purpose

`workspace` manages named fleets and bounded multi-repository operations.

## Why This Exists

Fleet work needs an explicit repository set, predictable ordering, and safe
preview behavior.

## When To Use It

Use `workspace` when repeatedly operating on a group of repositories or when
archiving multiple compatible repositories.

## Before You Run

Define a small workspace first and inspect it with `workspace list`. Use
provider-qualified targets when a fleet spans hosts or providers, and add one
profile for each server.

## Common Commands

- `gitfleet workspace define --name platform --repos owner/api --repos owner/web`
- `gitfleet workspace list`
- `gitfleet workspace remove platform`
- `gitfleet workspace archive platform --dry-run`
- `gitfleet workspace archive platform --yes`

## Provider Support

Workspace definitions are local, and can span all providers.

Repositories on the server of the active profile are archived through that profile.
Others are archived through the profile for their server when there is exactly one
and it has a token. The rest are reported as skipped. With `GITFLEET_PROFILE`, only
the named profile is used.

## Safety Notes

Use `--dry-run` before fleet mutations. `workspace archive` mutates repository
state and requires confirmation or `--yes`. The question names the number of
repositories and their servers.

Defining, removing, and archiving a workspace have a preview with `--dry-run`.

## JSON/Automation Notes

Use `--json` for fleet reports and automation results. Each result names the
`profile` that is used for the repository, or `null` when it is skipped.

## Related Commands

See [repo](./repo.md), [auth](./auth.md), and
[../workflows/workspace-fleets.md](../workflows/workspace-fleets.md).
