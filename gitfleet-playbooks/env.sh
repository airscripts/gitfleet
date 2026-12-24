#!/usr/bin/env bash
# env.sh: Centralized configuration and helpers for gitfleet playbooks.
#
# Override defaults with environment variables:
#   GITFLEET_PLAYBOOK_REPO=owner/repo: Disposable repository for repo-scoped commands (required)
#   GITFLEET_PLAYBOOK_ORG=orgname: Organization for org-scoped commands (derived from GITFLEET_PLAYBOOK_REPO)
#   GITFLEET_PLAYBOOK_TEST_REPO_OWNER=owner: Account that owns disposable test repositories
#   GITFLEET_PLAYBOOK_TEST_REPO_OWNER_TYPE=org: Disposable repository owner type: org or user
#   GITFLEET_PLAYBOOK_TMPDIR=/path: Scratch directory, which must belong to you (default: a private
#     folder from mktemp that is removed when the playbook ends)
#   GITFLEET_PLAYBOOK_WEBHOOK_URL: Owner-controlled receiver for live webhook delivery tests
#
# Every playbook sources this file. Change pointings here or via env vars.
set -euo pipefail

# Git tells a hook, and a command of a rebase, where its repository is. The playbooks make their
# own, and must not change that one.
# shellcheck disable=SC2046
unset $(git rev-parse --local-env-vars)

if [ -z "${GITFLEET_PLAYBOOK_REPO:-}" ]; then
  echo "[ERROR] GITFLEET_PLAYBOOK_REPO is not set. Use a disposable test repository."
  echo "        GITFLEET_PLAYBOOK_REPO=owner/gitfleet-test bash gitfleet-playbooks/all.sh"
  exit 1
fi

export GITFLEET_PLAYBOOK_REPO
export GITFLEET_PLAYBOOK_ORG="${GITFLEET_PLAYBOOK_ORG:-${GITFLEET_PLAYBOOK_REPO%%/*}}"
export GITFLEET_PLAYBOOK_TEST_REPO_OWNER="${GITFLEET_PLAYBOOK_TEST_REPO_OWNER:-$GITFLEET_PLAYBOOK_ORG}"
export GITFLEET_PLAYBOOK_TEST_REPO_OWNER_TYPE="${GITFLEET_PLAYBOOK_TEST_REPO_OWNER_TYPE:-org}"

if [ "$GITFLEET_PLAYBOOK_TEST_REPO_OWNER_TYPE" != "org" ] && [ "$GITFLEET_PLAYBOOK_TEST_REPO_OWNER_TYPE" != "user" ]; then
  echo "[ERROR] GITFLEET_PLAYBOOK_TEST_REPO_OWNER_TYPE must be 'org' or 'user'."
  exit 1
fi

PB_SCRATCH_CREATED=false
PB_CONFIG_HOME=""

# A fixed name in a shared folder lets another local user prepare it, or links inside it, before
# a playbook writes there.
prepare_scratch() {
  if [ -z "${GITFLEET_PLAYBOOK_TMPDIR:-}" ]; then
    GITFLEET_PLAYBOOK_TMPDIR=$(mktemp -d "${TMPDIR:-/tmp}/gitfleet-playbooks.XXXXXX")
    PB_SCRATCH_CREATED=true

    return
  fi

  if [ -L "$GITFLEET_PLAYBOOK_TMPDIR" ]; then
    echo "[ERROR] GITFLEET_PLAYBOOK_TMPDIR must not be a symbolic link: $GITFLEET_PLAYBOOK_TMPDIR"
    exit 1
  fi

  if [ ! -e "$GITFLEET_PLAYBOOK_TMPDIR" ]; then
    (umask 077 && mkdir -p "$GITFLEET_PLAYBOOK_TMPDIR")

    return
  fi

  if [ ! -d "$GITFLEET_PLAYBOOK_TMPDIR" ] || [ ! -O "$GITFLEET_PLAYBOOK_TMPDIR" ]; then
    echo "[ERROR] GITFLEET_PLAYBOOK_TMPDIR must be a folder that you own: $GITFLEET_PLAYBOOK_TMPDIR"
    exit 1
  fi
}

# A folder that the user named is theirs to keep, and one inherited from all.sh belongs to all.sh.
cleanup_scratch() {
  if [ -n "$PB_CONFIG_HOME" ]; then
    rm -rf "$PB_CONFIG_HOME"
    PB_CONFIG_HOME=""
  fi

  if [ "$PB_SCRATCH_CREATED" = true ]; then
    rm -rf "$GITFLEET_PLAYBOOK_TMPDIR"
    PB_SCRATCH_CREATED=false
  fi
}

prepare_scratch
export GITFLEET_PLAYBOOK_TMPDIR

# A playbook replaces this trap with its own teardown, which ends in print_summary and cleans up
# there. The trap covers all.sh and any exit before a playbook registers its teardown.
trap cleanup_scratch EXIT

export GITFLEET_PLAYBOOK_RUN_ID="${GITFLEET_PLAYBOOK_RUN_ID:-$(date +%s)-$$}"
export GITFLEET_PLAYBOOK_RESOURCE_SUFFIX="${GITFLEET_PLAYBOOK_RUN_ID//[^a-zA-Z0-9]/-}"

export GITFLEET_PLAYBOOK_OWNER="${GITFLEET_PLAYBOOK_REPO%%/*}"
export GITFLEET_PLAYBOOK_REPO_NAME="${GITFLEET_PLAYBOOK_REPO#*/}"

PROVIDER_STATUS=$(gitfleet auth status --capabilities --json 2>/dev/null || true)
GITFLEET_PLAYBOOK_PROVIDER=$(printf '%s' "$PROVIDER_STATUS" | python3 -c \
  'import json,sys; print(json.load(sys.stdin).get("provider", ""))' 2>/dev/null || true)
GITFLEET_PLAYBOOK_HOST=$(printf '%s' "$PROVIDER_STATUS" | python3 -c \
  'import json,sys; print(json.load(sys.stdin).get("host") or "")' 2>/dev/null || true)
GITFLEET_PLAYBOOK_CAPABILITIES=$(printf '%s' "$PROVIDER_STATUS" | python3 -c \
  'import json,sys; print(",".join(json.load(sys.stdin).get("capabilities", [])))' 2>/dev/null || true)

case "$GITFLEET_PLAYBOOK_PROVIDER" in
  github)
    if [ -z "${GITFLEET_GITHUB_TOKEN:-}" ]; then
      GITFLEET_GITHUB_TOKEN=$(gitfleet auth token --raw 2>/dev/null || true)
      export GITFLEET_GITHUB_TOKEN
    fi
    GITFLEET_PLAYBOOK_TOKEN="${GITFLEET_GITHUB_TOKEN:-}"
    ;;
  gitlab)
    if [ -z "${GITFLEET_GITLAB_TOKEN:-}" ]; then
      GITFLEET_GITLAB_TOKEN=$(gitfleet auth token --raw 2>/dev/null || true)
      export GITFLEET_GITLAB_TOKEN
    fi
    GITFLEET_PLAYBOOK_TOKEN="${GITFLEET_GITLAB_TOKEN:-}"
    ;;
  *)
    echo "[ERROR] Could not determine the active Gitfleet provider."
    echo "        Select a GitHub or GitLab profile before running playbooks."
    exit 1
    ;;
esac

if [ -z "$GITFLEET_PLAYBOOK_TOKEN" ]; then
  echo "[ERROR] No token is available for the active $GITFLEET_PLAYBOOK_PROVIDER profile."
  echo "        Export the matching GITFLEET_GITHUB_TOKEN or GITFLEET_GITLAB_TOKEN."
  exit 1
fi

case "$GITFLEET_PLAYBOOK_PROVIDER" in
  github) GITFLEET_PLAYBOOK_DEFAULT_HOST="github.com" ;;
  gitlab) GITFLEET_PLAYBOOK_DEFAULT_HOST="gitlab.com" ;;
esac

GITFLEET_PLAYBOOK_HOST="${GITFLEET_PLAYBOOK_HOST:-$GITFLEET_PLAYBOOK_DEFAULT_HOST}"

export GITFLEET_PLAYBOOK_PROVIDER GITFLEET_PLAYBOOK_HOST GITFLEET_PLAYBOOK_CAPABILITIES GITFLEET_PLAYBOOK_TOKEN

GITFLEET_PLAYBOOK_ENCODED_REPO=$(python3 -c 'import sys,urllib.parse; print(urllib.parse.quote(sys.argv[1], safe=""))' "$GITFLEET_PLAYBOOK_REPO")

if [ "$GITFLEET_PLAYBOOK_PROVIDER" = "github" ]; then
  export GITFLEET_PLAYBOOK_API_REPO_ENDPOINT="/repos/$GITFLEET_PLAYBOOK_REPO"
  export GITFLEET_PLAYBOOK_API_LABELS_ENDPOINT="/repos/$GITFLEET_PLAYBOOK_REPO/labels"
else
  export GITFLEET_PLAYBOOK_API_REPO_ENDPOINT="/projects/$GITFLEET_PLAYBOOK_ENCODED_REPO"
  export GITFLEET_PLAYBOOK_API_LABELS_ENDPOINT="/projects/$GITFLEET_PLAYBOOK_ENCODED_REPO/labels"
fi

# Playbooks that write profiles, aliases, settings, or workspaces call this first, so the real
# configuration of whoever runs them is never changed. The provider and host were read from the
# real configuration above; from here on the CLI sees only a throwaway copy of them.
use_isolated_config_home() {
  local profile="gitfleet-playbook-$GITFLEET_PLAYBOOK_RESOURCE_SUFFIX"
  local folder

  PB_CONFIG_HOME=$(mktemp -d "$GITFLEET_PLAYBOOK_TMPDIR/home.XXXXXX")
  folder="$PB_CONFIG_HOME/.config/gitfleet"

  (
    umask 077
    mkdir -p "$folder"

    {
      printf 'active_profile = "%s"\n\n' "$profile"
      printf '[profiles.%s]\n' "$profile"
      printf 'host = "%s"\n' "$GITFLEET_PLAYBOOK_HOST"
      printf 'provider = "%s"\n' "$GITFLEET_PLAYBOOK_PROVIDER"

      # The CLI takes a token from the environment only for the default host of a provider, so
      # any other host needs it in the throwaway profile.
      if [ "$GITFLEET_PLAYBOOK_HOST" != "$GITFLEET_PLAYBOOK_DEFAULT_HOST" ]; then
        python3 -c 'import json,sys; print("token = " + json.dumps(sys.argv[1]))' "$GITFLEET_PLAYBOOK_TOKEN"
      fi
    } > "$folder/credentials.toml"
  )

  export GITFLEET_HOME="$PB_CONFIG_HOME"

  # The system keyring is shared by every home folder. Only the file store keeps a login or
  # logout made here away from the real profiles.
  export GITFLEET_CREDENTIAL_STORE=file

  # A profile selected for the real configuration does not exist in the throwaway one.
  unset GITFLEET_PROFILE
}

PB_PASS=0
PB_FAIL=0
PB_SKIP=0
PB_STEP=0

step() {
  PB_STEP=$((PB_STEP + 1))
  echo ""
  echo "[INFO] Step ${PB_STEP}: $1"
}

pass() {
  PB_PASS=$((PB_PASS + 1))
  echo "[OK] $1"
}

fail() {
  PB_FAIL=$((PB_FAIL + 1))
  echo "[ERROR] $1"
}

skip() {
  PB_SKIP=$((PB_SKIP + 1))
  echo "[WARN] $1 (skipped)"
}

expect_exit_0() {
  local label="$1"; shift
  if "$@" >/dev/null 2>&1; then
    pass "$label"
  else
    fail "$label (exited non-zero)"
  fi
}

expect_exit_non0() {
  local label="$1"; shift
  if "$@" >/dev/null 2>&1; then
    fail "$label (expected non-zero exit, got 0)"
  else
    pass "$label"
  fi
}

provider_is() {
  [ "$GITFLEET_PLAYBOOK_PROVIDER" = "$1" ]
}

has_capability() {
  case ",$GITFLEET_PLAYBOOK_CAPABILITIES," in
    *",$1,"*) return 0 ;;
    *) return 1 ;;
  esac
}

expect_capability_or_unsupported() {
  local label="$1"
  local capability="$2"
  shift 2

  if has_capability "$capability"; then
    expect_exit_0 "$label succeeds" "$@"
  else
    expect_exit_non0 "$label is explicitly unsupported" "$@"
  fi
}

expect_rejects_missing_arg() {
  local label="$1"; shift
  local output
  output=$("$@" 2>&1) || true

  if echo "$output" | grep -qi "cancelled\|required\|Error\|must provide\|is required"; then
    pass "$label"
  else
    fail "$label (command did not reject missing argument)"
  fi
}

expect_output() {
  local label="$1"
  local needle="$2"
  shift 2
  local haystack
  haystack=$("$@" 2>&1) || true

  if echo "$haystack" | grep -qi "$needle"; then
    pass "$label"
  else
    fail "$label (output missing '$needle')"
    echo "  actual: $(echo "$haystack" | head -3)"
  fi
}

expect_json_field() {
  local label="$1"
  local field="$2"
  local value="$3"
  shift 3
  local json
  json=$("$@" --json 2>&1) || true

  if echo "$json" | python3 -c "
import sys, json
d = json.load(sys.stdin)
v = d.get('$field')
if v is None:
  sys.exit(1)
target = json.loads('$value') if '$value' in ('true','false','null') else '$value'
sys.exit(0 if v == target else 1)
" 2>/dev/null; then
    pass "$label"
  elif echo "$json" | grep -qi "\"$field\".*$value"; then
    pass "$label"
  else
    fail "$label (json missing $field=$value)"
    echo "  actual: $(echo "$json" | head -3)"
  fi
}

print_summary() {
  cleanup_scratch

  echo ""
  echo "[INFO] Summary"
  printf "  Passed: %d  |  Failed: %d  |  Skipped: %d  |  Steps: %d\n" \
    "$PB_PASS" "$PB_FAIL" "$PB_SKIP" "$PB_STEP"
  echo ""

  if [ "$PB_FAIL" -eq 0 ]; then
    echo "[OK] All checks passed."
  else
    echo "[ERROR] Some checks failed."
    exit 1
  fi
}

# Playbooks should define a teardown() function that ends in print_summary and register:
#   trap teardown EXIT
# That replaces the cleanup trap set above, and print_summary runs the same cleanup.
