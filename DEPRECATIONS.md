# Deprecations

How Gitfleet retires old behavior, and what is pending removal.

## Policy

The policy covers what people and scripts depend on: commands, options, arguments, fields of
the JSON output, configuration keys, and environment variables.

**A replaced form keeps working through the next minor release:**

1. **Release N** introduces the replacement. The old form keeps working, warns once on
   standard error, and names its replacement and the release that removes it.
2. **Release N+1** still keeps the old form working.
3. **Release N+2** removes it.

For example, a form replaced in 0.3.0 still works in 0.4.0 and goes in 0.5.0. A security fix
may remove a form at once, and its release notes say so.

A warning never holds a secret. With `--json`, it is a JSON object with the field `warning`,
and standard output stays as it is without the warning.

## Bridges

The code of an old form is in `gitfleet/src/deprecation.rs`, marked `#[deprecated]`, with the
release that removes it. A test fails when the version of Gitfleet reaches that release and the
code is still there, or when the form is missing from the list below. So a form is removed in
the pull request that raises the version, together with its row.

## Pending

| Old Form | Use Instead | Deprecated In | Removed In |
| --- | --- | --- | --- |
| The value of `secret set` as an argument | Leave it out to type it, or use `--stdin` | 0.3.0 | 0.5.0 |
| The option `--secret` of `webhook create` | `--secret-stdin` | 0.3.0 | 0.5.0 |
| The value of a secret key of `config set` as an argument | Leave it out to type it, or use `--stdin` | 0.3.0 | 0.5.0 |

Other users of a machine can see arguments, and shells remember them. A key of `config set`
is a secret one when its name says so, such as `token`, `api-key`, or `passphrase`. In doubt,
Gitfleet treats it as one.

These take their value as an argument and stay as they are:

- **`variable set`**: variables are for values that are no secret, and `variable list` shows them.
  For one that you want to keep out of the arguments, leave the value out or use `--stdin`.
- **`identity ssh-key add` and `identity gpg-key add`**: they take public keys.

Two more arguments can hold a secret, and Gitfleet cannot tell:

- **`--body` of `api`**: use the command for the job where there is one, such as `secret set` or
  `webhook create --secret-stdin`. A raw request has no other way to pass its body yet.
- **What an alias stands for**: it is stored as plain text, and `alias list` shows it. Leave the
  secret out of it, as in `gitfleet alias set deploy-key "secret set DEPLOY_KEY"`, which then
  asks for the value.
