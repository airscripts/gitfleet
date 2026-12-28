# Output

Gitfleet defaults to human-readable output:

```bash
gitfleet issue list --repo owner/repository
```

Use `--json` for scripts and automation:

```bash
gitfleet issue list --repo owner/repository --json
```

Structured command output writes to stdout. Status, diagnostics, tracing,
and warnings about a [deprecated](../DEPRECATIONS.md) form write to stderr.

## Global Options

| Option | Use |
| ------ | --- |
| `--json` | Return machine-readable output. |
| `--debug` | Enable redacted diagnostic logs. |
| `--theme dark\|light\|auto` | Select terminal colors. |
| `--yes` | Confirm destructive operations in automation or JSON mode. |
| `--dry-run` | Show what would change, and change nothing. See [Safety](./safety.md#dry-runs). |

Human output is for reading. JSON output is the contract to parse.

## Exit Codes

| Code | Meaning |
| ---- | ------- |
| `0` | The command worked, or its preview was shown. |
| `1` | The command failed. |
| `2` | The arguments are wrong. |
| `3` | The command has no preview and was stopped by `--dry-run`. Nothing was changed. |

## Previews In JSON

A preview has `"dry_run": true`, and most have these fields too:

```json
{
  "action": "create",
  "change": "POST /repos/owner/repository/issues",
  "dry_run": true,
  "host": "github.com",
  "options": { "body": "Steps", "title": "Broken Build" },
  "profile": "work",
  "provider": "github",
  "target": "owner/repository issue Broken Build"
}
```

`change` is the first request, file, or Git command that was held back. `options` are the
arguments, with `[hidden]` in place of values that can be a secret. See
[Safety](./safety.md#dry-runs) for what is hidden. Commands that only change this computer have no profile. Deletions,
raw requests, label synchronization, bulk clones, and workspaces have fields of their own.

## Practical Guidance

Use human output while exploring commands because tables and success boxes are
optimized for scanning. Switch to `--json` when storing results, passing data to
another command, or making assertions in CI.

Do not parse progress text, debug logs, or human tables. They may change as the
user experience improves. JSON fields are the intended automation surface for
scripts.
