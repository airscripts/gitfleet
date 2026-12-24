# label

## Purpose

`label` manages repository labels and synchronizes them from declarative templates.

## Why This Exists

Labels organize issues and changes. Gitfleet gives teams one way to inspect and
maintain them.

## When To Use It

Use `label` when setting up a repository, standardizing taxonomy, or cleaning up
metadata.

## Before You Run

Decide whether the label name already exists and whether the color and
description match your team's taxonomy. Label deletion can affect issue and
change filters, saved searches, automation, and dashboards.

## Common Commands

- `gitfleet label list --repo owner/repository`
- `gitfleet label create bug --repo owner/repository --color d73a4a`
- `gitfleet label delete old-label --repo owner/repository --yes`
- `gitfleet label rename enhancement feature --repo owner/repository --yes`
- `gitfleet label template list`
- `gitfleet label template show gitfleet`
- `gitfleet label sync --template gitfleet --repo owner/repository --yes`
- `gitfleet label sync --file labels.toml --repo owner/repository --dry-run --json`

## Start From Existing Labels

A template can start as a copy of the labels that a repository has. This needs `jq`:

```bash
cat > to-template.jq <<'EOF'
"version = 1", "name = \"team\"",
(.[] | "", "[[labels]]", "name = \(.name | tojson)", "color = \(.color | tojson)",
  "description = \(.description // "" | tojson)",
  (select(.rename_from | length > 0) | "rename_from = \(.rename_from | tojson)"))
EOF

gitfleet label list --repo owner/repository --json | jq -r -f to-template.jq > labels.toml
```

To start from a built-in template instead, read its labels:

```bash
gitfleet label template show github --json | jq '.labels' | jq -r -f to-template.jq > labels.toml
```

A template needs at least one label, so `sync` refuses the copy of a repository without any.

Then edit `labels.toml`. To rename a label, change its `name` and put the old one in
`rename_from`, so that issues and changes keep it. For a clean slate, `--replace` also deletes
every label that is not in the file, so read the plan first:

```bash
gitfleet label sync --file labels.toml --replace --repo owner/repository --dry-run
gitfleet label sync --file labels.toml --replace --repo owner/repository --yes
```

## Provider Support

All providers support label operations.

## Safety Notes

Deleting labels mutates repository metadata and requires confirmation or
`--yes`. Renaming updates the existing label object, preserving its issue and
change references. If a template declares `rename_from`, synchronization uses
that same in-place update. A rename is rejected when both the old and new names
already exist because merging assignments requires separate issue and change
operations.

`--replace` deletes labels that are not in the template. Without `--replace`,
those labels are preserved.

Custom templates use versioned TOML:

```toml
version = 1
name = "team"

[[labels]]
name = "feature"
rename_from = ["enhancement"]
color = "1d7a1d"
description = "New feature or request."
```

The built-in `github` and `gitfleet` templates are maintained as TOML assets in
`gitfleet-core/templates/` and are compiled into the CLI.

All commands that change labels have a preview with `--dry-run`.

## JSON/Automation Notes

Use `--json` for synchronization and audit reports. Real synchronization always
requires confirmation; use `--dry-run` to inspect the complete plan without
mutating provider state. Reports include created, updated, renamed, deleted,
preserved, skipped, and failed counts.

## Related Commands

See [issue](./issue.md), [change](./change.md), and [template](./template.md).
