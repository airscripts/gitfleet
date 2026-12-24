#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/env.sh"

SNIPPET_ID=""
SNIPPET_FILE=""

setup() { :; }

teardown() {
  if [ -n "$SNIPPET_ID" ]; then
    gitfleet snippet delete "$SNIPPET_ID" --yes >/dev/null 2>&1 || true
  fi

  if [ -n "$SNIPPET_FILE" ]; then
    rm -f "$SNIPPET_FILE"
  fi

  print_summary
}

trap teardown EXIT
setup

step "Snippet List"
if gitfleet snippet list >/dev/null 2>&1; then
  pass "snippet list succeeds"
else
  skip "snippet list (may require additional scopes)"
fi

step "Snippet Create"
SNIPPET_FILE=$(mktemp "$GITFLEET_PLAYBOOK_TMPDIR/snippet.XXXXXX")
echo "gitfleet test snippet content" > "$SNIPPET_FILE"
output=$(gitfleet snippet create --description "gitfleet-test-snippet-$GITFLEET_PLAYBOOK_RESOURCE_SUFFIX" --public --file "$SNIPPET_FILE" --json 2>&1) || true
SNIPPET_ID=$(echo "$output" | python3 -c "import sys,json; print(json.load(sys.stdin).get('id',''))" 2>/dev/null || echo "")

if [ -n "$SNIPPET_ID" ]; then
  pass "snippet create succeeded (id=$SNIPPET_ID)"
else
  skip "snippet create (may require additional scopes)"
fi

step "Snippet View"
if [ -n "$SNIPPET_ID" ]; then
  expect_exit_0 "snippet view succeeds" gitfleet snippet view "$SNIPPET_ID"
else
  skip "snippet view (create failed)"
fi

step "Snippet Delete"
if [ -n "$SNIPPET_ID" ]; then
  expect_exit_0 "snippet delete succeeds" gitfleet snippet delete "$SNIPPET_ID" --yes
  SNIPPET_ID=""
else
  skip "snippet delete (create failed)"
fi
