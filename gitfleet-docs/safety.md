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
- **Commands that change something** run until their first change, and show it instead of
  making it. A wrong argument, a missing target that the command looks up, and an operation
  that the provider does not support are errors, as without the option. What the server
  would answer to the change is not known, so it can still refuse it.
- **`auth login` and `change merge` have no preview** and stop with exit code `3`. A login
  has to ask for a token and check it. Only the server can tell whether and how a change
  merges, and `change view` shows what it knows.

A dry run asks nothing: it needs no confirmation, and what is missing is an error. It neither asks for a secret nor reads one from standard
input, so it does not notice an empty one. When a command would change nothing, it says so.
See [Output](./output.md#previews-in-json) for the JSON.

What a preview hides:

- The values of `secret set`, `variable set`, webhook secrets, and SSH and GPG keys.
- The value of `config set`, except for the keys `provider` and `host`.
- What an alias stands for.
- The user and the password in an argument that is an address: a repository, `--repo`,
  `--repos`, `--host`, `--homepage`, and the key `host`. An address with an `@` after its
  server is hidden as a whole.
- All of a webhook address but its server.
- Every value in the body and the query of a raw request. The names of the fields and the
  path are shown.

Everything else is shown as you typed it, such as titles, texts, and names. A secret in one
of those is shown too. This is about previews only: your shell can still keep what you type in
its history.

Below the commands, a safety net stops every request that is not a read, and every change
to files, credentials, and Git. A GraphQL request counts as a read only when it starts with
`query` or `{`, so one that starts with a comment or a fragment is stopped as well.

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
