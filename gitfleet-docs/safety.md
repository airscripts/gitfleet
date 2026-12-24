# Safety

Gitfleet treats destructive operations as explicit actions.

## Confirmation

Destructive operations in human mode prompt for confirmation. In JSON mode,
CI, or other non-interactive contexts, destructive operations require `--yes`.

Examples:

```bash
gitfleet repo delete owner/repository --yes
gitfleet release delete v1.0.0 --repo owner/repository --yes
gitfleet wiki delete usage --repo group/project --yes
```

## Dry Runs

No command changes anything with `--dry-run`, neither on a server nor on this computer:

```bash
gitfleet workspace archive platform --dry-run
gitfleet issue create "Broken Build" --repo owner/repository --dry-run
```

- **Commands that read** work as usual.
- **Commands that change something** check their arguments, read what they need from the
  server, and show the first change instead of making it. What the server would answer to
  that change is not known, so it can still refuse it.
- **`auth login` and `change merge` have no preview** and stop with exit code `3`. A login
  has to ask for a token and check it. Only the server can tell whether and how a change
  merges, and `change view` shows what it knows.

A dry run asks for no confirmation and no secret, and never shows a secret. When a command
would change nothing, it says so. See [Output](./output.md#previews-in-json) for the JSON.

Below the commands, a safety net stops every request that is not a read, and every change
to files, credentials, and Git.

## Review Order

For risky operations, use this order:

1. Run the nearest read-only command to inspect current state.
2. Run the mutating command with `--dry-run`.
3. Run the command interactively and answer the confirmation prompt.
4. Add `--yes` only when the exact command is ready for automation.

This keeps the command history readable and makes reviews easier before
destructive changes.

## Unsupported Capabilities

If a provider does not support an operation, Gitfleet returns an unsupported
capability error. It does not emulate missing provider behavior through hidden
fallbacks.
