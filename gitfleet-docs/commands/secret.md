# secret

## Purpose

`secret` manages repository secrets.

## Why This Exists

Automation secrets configure CI/CD and deployment workflows and require careful
handling.

## When To Use It

Use `secret` to list, set, delete, or fetch the public key used for encrypted
secret submission.

## Before You Run

Use a profile with permission to manage repository automation secrets. Leave the
value out of `secret set`: at a terminal, Gitfleet then asks for it without showing it.
In a script, `--stdin` reads it from standard input and drops one line break at its end.
An empty value is refused. A value in the arguments still works until 0.5.0, but other users
of the machine can see it and shells remember it, so it is
[deprecated](../../DEPRECATIONS.md). Prefer short-lived tokens and rotate values after testing.

## Common Commands

- `gitfleet secret list --repo owner/repository`
- `gitfleet secret public-key --repo owner/repository`
- `gitfleet secret set API_TOKEN --repo owner/repository`
- `gitfleet secret set API_TOKEN --stdin --repo owner/repository < token.txt`
- `gitfleet secret delete API_TOKEN --repo owner/repository --yes`

## Provider Support

GitHub, Forgejo, and Gitea support repository secrets. Forgejo and Gitea encrypt them on
the server, so `secret public-key` is unsupported there. GitLab currently reports this capability as
unsupported; use [variable](./variable.md) for GitLab CI/CD variables.

## Safety Notes

Setting and deleting secrets mutates sensitive automation configuration. Delete
requires confirmation or `--yes`.

Setting and deleting a secret have a preview with `--dry-run`, which never shows the value.

## JSON/Automation Notes

Avoid printing secret values in logs. Use `--json` for metadata, not secret
disclosure.

## Related Commands

See [variable](./variable.md), [pipeline](./pipeline.md), and
[environment](./environment.md).
