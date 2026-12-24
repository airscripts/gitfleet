# Troubleshooting

## Command Not Found

The installer puts Gitfleet into `~/.local/bin`, or into
`%LOCALAPPDATA%\Programs\Gitfleet\bin` on Windows, and Cargo puts it into
`~/.cargo/bin`. Make sure that the one you use is on `PATH`:

```bash
export PATH="$HOME/.local/bin:$PATH"
```

When both have a copy, the folder that comes first on `PATH` wins. Remove the
other copy, for example with `cargo uninstall gitfleet`.

Refresh a local install after pulling source changes:

```bash
cargo install --path gitfleet --force
```

## The Installer Says That Gitfleet Does Not Start

Releases up to 0.2.0 need glibc 2.39 or newer on Linux, which Debian 12 and
Ubuntu 22.04 do not have. Later releases need glibc 2.28. Install a newer release
when there is one, or build Gitfleet with Cargo:

```bash
cargo install --locked --git https://github.com/airscripts/gitfleet gitfleet
```

## Wrong Provider or Account

Check the active profile:

```bash
gitfleet auth status
gitfleet auth list
```

Switch profiles explicitly:

```bash
gitfleet auth switch work
```

For repository-local detection, run:

```bash
gitfleet auth detect
```

## Unsupported Capability

The selected provider does not support the requested command family or nested
operation. Confirm provider support with `gitfleet auth status` and see
[Providers](./providers.md).

Common examples are GitHub wiki operations, GitLab discussions, GitLab
repository secrets, GitHub protected-tag operations, Forgejo code search, and
deployments on Forgejo and Gitea. Those are provider capability differences, not local
installation problems.

## Authentication Fails

Confirm the token has the required provider permissions, the selected host is
correct, and automation has exported the expected `GITFLEET_*_TOKEN` variable.
Use `--debug` for redacted diagnostics.

## Unsupported Git Provider Host

Gitfleet has no profile for the server of the current folder. Add one, and name
what runs there:

```bash
gitfleet auth login --provider forgejo --host git.example.com --profile home
```

Include the port and the path when the server has them, such as
`git.example.com:8443` or `example.com/git`.

## The Repository Is on Another Server

The current folder belongs to another server than the selected profile. The message
says whether to add a profile or to switch with `gitfleet auth detect`. Set
`GITFLEET_PROFILE` for one command, or pass `--repo` when you mean a repository on
the server of the selected profile. With only a token variable, see
[Automation](./authentication.md#automation).

## A Forgejo or Gitea Server Redirects Elsewhere

Gitfleet does not send a token to another address. Log in again with the address
that the message names. This also happens when a server moved from HTTP to HTTPS,
or from one hostname to another.

## JSON Automation Fails on Destructive Commands

Add `--yes` to destructive operations when running with `--json`, in CI, or in a
non-interactive shell.

## Repository Could Not Be Resolved

Pass `--repo owner/repository` explicitly, or run the command from a Git clone
whose remote points at the intended provider. In scripts, prefer explicit
`--repo` values because they do not depend on the current working directory.
