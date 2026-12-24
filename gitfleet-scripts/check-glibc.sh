#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -lt 2 ]; then
    echo "usage: $0 <glibc-version> <program>..." >&2
    exit 2
fi

limit="GLIBC_$1"
shift

for program in "$@"; do
    symbols="$(objdump -T "$program")"
    newest="$(grep -o 'GLIBC_[0-9.]*' <<< "$symbols" | sort -Vu | tail -n 1 || true)"

    if [ -z "$newest" ]; then
        echo "$program does not say which glibc it needs" >&2
        exit 1
    fi

    if [ "$(printf '%s\n' "$newest" "$limit" | sort -V | tail -n 1)" != "$limit" ]; then
        echo "$program needs $newest, and may need at most $limit" >&2
        exit 1
    fi

    echo "$program needs $newest"
done
