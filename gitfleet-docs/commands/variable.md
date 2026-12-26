# variable

## Purpose

`variable` manages repository variables.

## Why This Exists

Variables configure CI/CD and deployment workflows without being secret values.

## When To Use It

Use `variable` to list, set, or delete repository automation variables.

## Before You Run

Use variables for non-secret configuration. Values can still affect builds and
deployments, so review dependent pipelines before deleting or changing them. Use
`secret` for sensitive values when the provider supports repository secrets.

Without a value, `variable set` asks for it at a terminal. In a script, `--stdin` reads it
from standard input.

## Common Commands

- `gitfleet variable list --repo owner/repository`
- `gitfleet variable set ENVIRONMENT production --repo owner/repository`
- `gitfleet variable delete ENVIRONMENT --repo owner/repository --yes`

## Provider Support

All providers support variables. For Forgejo and Gitea, `variable list` hides the
values. The value of a GitLab variable that is masked or hidden is left out of `list`.

## Safety Notes

Setting and deleting variables mutates automation configuration. Delete requires
confirmation or `--yes`.

Setting and deleting a variable have a preview with `--dry-run`, which never shows the value.

## JSON/Automation Notes

Use `--json` for configuration audits.

## Related Commands

See [secret](./secret.md), [pipeline](./pipeline.md), and
[environment](./environment.md).
