#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 1 ]; then
    echo "usage: $0 <gitfleet>" >&2
    exit 2
fi

home="$(mktemp -d)"
trap 'rm -rf "$home"' EXIT

# The token is none, so GitHub refuses it, or answers with a limit or a fault of its own. Each of these
# proves that TLS works, and Gitfleet itself tries again when the connection fails.
answers='Unauthorized|Rate limit reached|Unexpected status code'

answer="$(env -u GITFLEET_PROFILE GITFLEET_HOME="$home" GITFLEET_CREDENTIAL_STORE=file \
    GITFLEET_GITHUB_TOKEN=invalid "$1" repo list 2>&1 < /dev/null || true)"

if ! grep -Eq "$answers" <<< "$answer"; then
    echo "$1 got no answer over HTTPS: $answer" >&2
    exit 1
fi

echo "$1 got an answer over HTTPS: $answer"
