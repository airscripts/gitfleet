# Workspace Fleets

Use `workspace` for bounded multi-repository execution.

Workspaces are for repeated operations across a named set of repositories. They
make the target list explicit, preserve result ordering, and let Gitfleet report
skipped repositories when no profile fits a target.

```bash
gitfleet workspace define \
  --name platform \
  --repos owner/api \
  --repos owner/web

gitfleet workspace list
gitfleet workspace archive platform --dry-run
gitfleet workspace archive platform --yes
```

Workspace targets may include provider and host:

```text
github@github.com:owner/repository
github@github.example.com:platform/repository
gitlab@gitlab.com:group/project
forgejo@codeberg.org:owner/repository
gitea@git.example.com:8443:owner/repository
```

For Forgejo and Gitea, the host is written as in the profile, with the port and the
path of the server.

Repositories on the server of the active profile are archived through that profile.
Others are archived through the profile for their server when there is exactly one
and it has a token. The rest are reported as skipped. With `GITFLEET_PROFILE`, only
the named profile is used.

Use `--dry-run` before any fleet mutation. A workspace command can affect many
repositories, so review the target list, skipped list, and planned action before
adding `--yes`.
