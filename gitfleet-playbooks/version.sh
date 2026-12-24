#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/env.sh"

# The repository states its version once, so a release bump needs no change here.
DECLARED_VERSION="$(tr -d '[:space:]' < "$(dirname "$0")/../VERSION")"

setup() { :; }
teardown() { print_summary; }
trap teardown EXIT
setup

step "Version"
expect_exit_0 "version succeeds" gitfleet version

step "Version JSON"
expect_json_field "version JSON has version" "version" "$DECLARED_VERSION" gitfleet version
