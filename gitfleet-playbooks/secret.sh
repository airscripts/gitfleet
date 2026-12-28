#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/env.sh"

SECRET_KEY="GITFLEET_TEST_${GITFLEET_PLAYBOOK_RESOURCE_SUFFIX//-/_}"
SECRET_VALUE="gitfleet-playbook-test-value"
SECRET_SET=false

setup() { :; }

teardown() {
  if [ "$SECRET_SET" = true ]; then
    step "Deleting Test Secret"
    gitfleet secret delete "$SECRET_KEY" --repo "$GITFLEET_PLAYBOOK_REPO" --yes >/dev/null 2>&1 && \
      pass "test secret deleted" || skip "test secret deletion (may already be gone)"
  fi

  print_summary
}

trap teardown EXIT
setup

if ! has_capability "secrets"; then
  step "Secret Capability"
  expect_exit_non0 "secrets are explicitly unsupported" gitfleet secret list --repo "$GITFLEET_PLAYBOOK_REPO"
  exit 0
fi

step "List Secrets"
if gitfleet secret list --repo "$GITFLEET_PLAYBOOK_REPO" >/dev/null 2>&1; then
  pass "secret list succeeds"
else
  skip "secret operations are not supported by the active provider"
  exit 0
fi

step "Set A Secret"
if printf '%s' "$SECRET_VALUE" | gitfleet secret set "$SECRET_KEY" --stdin --repo "$GITFLEET_PLAYBOOK_REPO" >/dev/null 2>&1; then
  pass "secret set succeeded"
  SECRET_SET=true
else
  fail "secret set failed"
fi

if [ "$SECRET_SET" = true ]; then
  step "List Secrets After Set"
  expect_output "list shows new key" "$SECRET_KEY" gitfleet secret list --repo "$GITFLEET_PLAYBOOK_REPO"
else
  skip "secret list after set (secret was not set)"
fi

if [ "$SECRET_SET" = true ]; then
  step "Delete The Secret"
  expect_exit_0 "secret delete succeeds" gitfleet secret delete "$SECRET_KEY" --repo "$GITFLEET_PLAYBOOK_REPO" --yes
  SECRET_SET=false
else
  skip "secret delete (secret was not set)"
fi

step "Secret Public-Key"
expect_exit_0 "secret public-key succeeds" gitfleet secret public-key --repo "$GITFLEET_PLAYBOOK_REPO"

step "Delete Secret Without Name"
expect_exit_non0 "secret delete without name fails" gitfleet secret delete --repo "$GITFLEET_PLAYBOOK_REPO"
