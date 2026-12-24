#!/usr/bin/env bash
set -euo pipefail

usage() {
    echo "usage: $0 [--yes]" >&2
    echo "Removes the Gitfleet configuration folder, with every profile, alias, and workspace in it." >&2
}

assume_yes=false

for argument in "$@"; do
    case "$argument" in
        --yes)
            assume_yes=true
            ;;
        *)
            usage
            exit 2
            ;;
    esac
done

# Gitfleet itself reads GITFLEET_HOME before the home folder, so the same order is kept here.
home="${GITFLEET_HOME:-${HOME:-}}"
home="${home%/}"

if [ -z "$home" ]; then
    echo "refusing to clean: the home folder is empty or the root folder" >&2
    exit 1
fi

case "$home" in
    /*) ;;
    *)
        echo "refusing to clean: the home folder is not an absolute path: $home" >&2
        exit 1
        ;;
esac

folder="$home/.config/gitfleet"

if [ -L "$folder" ]; then
    echo "refusing to clean: $folder is a symbolic link" >&2
    exit 1
fi

if [ ! -d "$folder" ]; then
    echo "Nothing to clean: $folder does not exist."
    exit 0
fi

echo "Gitfleet configuration folder: $folder"

if [ "$assume_yes" != true ]; then
    if [ ! -t 0 ]; then
        echo "refusing to clean without --yes when no terminal is attached" >&2
        exit 1
    fi

    read -r -p "Remove this folder and everything in it? [y/N] " answer

    if [ "$answer" != "y" ] && [ "$answer" != "Y" ]; then
        echo "Nothing was removed."
        exit 1
    fi
fi

rm -rf -- "$folder"

echo "Removed $folder"
