#!/usr/bin/env sh
# Installs Gitfleet from a release, after checking what it downloaded against its checksum.
set -eu

usage() {
    printf '%s\n' \
        'Usage: install.sh' \
        'Install Gitfleet from a release, or replace an installed one.' \
        '' \
        'Environment:' \
        '  GITFLEET_VERSION       Another version than the latest, such as 0.2.0' \
        '  GITFLEET_PREFIX        Where its bin folder is, instead of ~/.local' \
        '  GITFLEET_RELEASE_BASE  Another address of the release files, https:// or file://'
}

die() {
    printf '[ERROR] %s\n' "$*" >&2
    exit 2
}

info() {
    printf '[INFO] %s\n' "$*"
}

cargo_way='You can build it with Cargo instead:
cargo install --locked --git https://github.com/airscripts/gitfleet gitfleet'

# What a shell runs while it still downloads could end in the middle, so all of it is a function.
main() {
    case "$#:${1:-}" in
        0:) ;;

        1:--help | 1:-h)
            usage
            exit 0
            ;;

        *)
            usage >&2
            exit 2
            ;;
    esac

    target=$(system_target)

    for command in awk chmod cp curl mkdir mktemp mv rm tar; do
        command -v "$command" >/dev/null 2>&1 || die "The $command command is required."
    done

    if command -v sha256sum >/dev/null 2>&1; then
        sum='sha256sum'
    elif command -v shasum >/dev/null 2>&1; then
        sum='shasum -a 256'
    else
        die 'The sha256sum or shasum command is required.'
    fi

    prefix=$(prefix_path)

    # It goes into PATH, where a path that depends on the folder would find other programs.
    case "$prefix" in
        /*) ;;
        *) die "GITFLEET_PREFIX has to be a full path, and '$prefix' is not." ;;
    esac

    # A slash at the end would hide that the folder is in PATH already.
    while [ "${prefix%/}" != "$prefix" ]; do
        prefix=${prefix%/}
    done

    bin="$prefix/bin"
    releases=https://github.com/airscripts/gitfleet/releases

    version=${GITFLEET_VERSION:-}
    version=${version#v}
    [ -z "$version" ] || check_version "$version"

    if [ -n "${GITFLEET_RELEASE_BASE:-}" ]; then
        base=${GITFLEET_RELEASE_BASE%/}
    elif [ -n "$version" ]; then
        base="$releases/download/v$version"
    else
        base="$releases/latest/download"
    fi

    case "$base" in
        https://* | file://*) ;;
        *) die 'GITFLEET_RELEASE_BASE must begin with https:// or file://.' ;;
    esac

    refuse_other_program gitfleet
    refuse_other_program gf

    temporary=${TMPDIR:-/tmp}

    folder=$(mktemp -d "$temporary/gitfleet.XXXXXX" 2>/dev/null) ||
        die "Cannot create a folder in $temporary. Set TMPDIR to a folder that you can write to, then try again."

    new="$bin/.gitfleet.$$.new"
    new_alias="$bin/.gf.$$.new"
    old_alias="$bin/.gf.$$.old"
    created=''
    replacing=''

    trap clean_up EXIT
    trap 'exit 130' INT TERM HUP

    download SHA256SUMS ||
        die "Cannot download $base/SHA256SUMS. Check the connection, and the version if you chose one."

    # The latest release says itself which version it is.
    if [ -z "$version" ]; then
        version=$(awk -v start='gitfleet-v' -v end="-$target.tar.gz" '
            index($2, start) == 1 && substr($2, length($2) - length(end) + 1) == end {
                print substr($2, length(start) + 1, length($2) - length(start) - length(end))
                exit
            }' "$folder/SHA256SUMS")

        [ -n "$version" ] || die "This release has no Gitfleet for $target."
        check_version "$version"
    fi

    name="gitfleet-v$version-$target"
    archive="$name.tar.gz"
    expected=$(awk -v archive="$archive" '$2 == archive { print $1; exit }' "$folder/SHA256SUMS")
    [ -n "$expected" ] || die "This release has no $archive."

    info "Downloading $archive."
    download "$archive" || die "Cannot download $base/$archive, so nothing was installed. Try again."

    # The command can have an option of its own.
    # shellcheck disable=SC2086
    actual=$($sum "$folder/$archive" | awk '{ print $1 }')

    [ "$actual" = "$expected" ] ||
        die "$archive is not the file that was released, so nothing was installed. Try again."

    tar -xzf "$folder/$archive" -C "$folder" ||
        die "Cannot unpack $archive, so nothing was installed. Check that tar and gzip work and that" \
            "$temporary has space, or set TMPDIR to another folder, then try again."

    stage
    check_start "$new"
    check_start "$new_alias"

    replace_programs

    info "Installed Gitfleet $version in $bin."
    explain_path
}

system_target() {
    kernel=$(uname -s)
    processor=$(uname -m)

    case "$processor" in
        x86_64 | amd64) processor=x86_64 ;;
        aarch64 | arm64) processor=aarch64 ;;
        *) die "Gitfleet has no build for the processor $processor. $cargo_way" ;;
    esac

    case "$kernel" in
        Linux)
            # It is built with the C library that most distributions have, and Alpine has another.
            if ldd --version 2>&1 | grep -qi musl; then
                die "Gitfleet has no build for systems with musl, such as Alpine. $cargo_way"
            fi

            printf '%s\n' "$processor-unknown-linux-gnu"
            ;;

        Darwin)
            # A shell that macOS translates sees the wrong processor.
            if [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
                processor=aarch64
            fi

            printf '%s\n' "$processor-apple-darwin"
            ;;

        *) die 'This installs Gitfleet on Linux and macOS. On Windows, use install.ps1.' ;;
    esac
}

prefix_path() {
    if [ -n "${GITFLEET_PREFIX:-}" ]; then
        printf '%s\n' "$GITFLEET_PREFIX"
    elif [ -n "${HOME:-}" ]; then
        printf '%s\n' "$HOME/.local"
    else
        die 'HOME is not set. Say where Gitfleet goes with GITFLEET_PREFIX.'
    fi
}

check_version() {
    printf '%s\n' "$1" | awk '
        /^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$/ { valid = 1 }
        END { exit !(valid && NR == 1) }' ||
        die "'$1' is no version of Gitfleet. Use one such as 0.2.0."
}

# Nobody loses another program that has the same name.
refuse_other_program() {
    if [ ! -e "$bin/$1" ]; then
        return
    fi

    case "$("$bin/$1" --version 2>/dev/null </dev/null || true)" in
        'gitfleet '[0-9]*) ;;
        *) die "$bin/$1 does not answer as Gitfleet. Remove it, or choose another GITFLEET_PREFIX." ;;
    esac
}

download() {
    curl --fail --silent --show-error --location --retry 3 --connect-timeout 10 --max-time 300 --proto-redir =https \
        "$base/$1" --output "$folder/$1"
}

# Both are complete in their folder before either gets its name, so a full disk leaves what was there.
# They also start from there, because some systems run nothing from the folder for temporary files.
stage() {
    if [ ! -d "$bin" ]; then
        created=1
        mkdir -p "$bin" || cannot_write
    fi

    {
        cp "$folder/$name/gitfleet" "$new" && chmod 755 "$new" &&
            cp "$folder/$name/gf" "$new_alias" && chmod 755 "$new_alias"
    } || cannot_write
}

# A move replaces a program at once, but there are two of them, and they have to be of one version.
replace_programs() {
    if [ -e "$bin/gf" ] || [ -L "$bin/gf" ]; then
        cp -RPp "$bin/gf" "$old_alias" || cannot_write
    fi

    replacing=1

    if mv -f "$new_alias" "$bin/gf" && mv -f "$new" "$bin/gitfleet"; then
        replacing=''
        return
    fi

    put_back || exit 2
    cannot_write
}

# It also runs when somebody interrupts the moves, so the files say how far they came.
put_back() {
    # Another interruption here would leave two versions.
    trap '' INT TERM HUP

    replacing=''

    if [ -e "$new_alias" ] || [ ! -e "$new" ]; then
        return
    fi

    if [ -e "$old_alias" ] || [ -L "$old_alias" ]; then
        if mv -f "$old_alias" "$bin/gf"; then
            return
        fi

        kept=$old_alias
        old_alias=''

        printf '[ERROR] %s\n' "Only one of the two programs in $bin was replaced: gf is Gitfleet $version, and gitfleet is not. The gf from before is $kept. Check who owns the folder, then try again, or move that file back to $bin/gf." >&2
        return 1
    fi

    if ! rm -f "$bin/gf"; then
        printf '[ERROR] %s\n' "Only one of the two programs is in $bin: gf is Gitfleet $version, and gitfleet was not installed. Check who owns the folder, then try again, or remove $bin/gf." >&2
        return 1
    fi
}

cannot_write() {
    die "Cannot write to $bin. Check the space on the disk and who owns the folder, then try again."
}

check_start() {
    if answer=$("$1" --version 2>&1 </dev/null); then
        case "$answer" in
            'gitfleet '[0-9]*) return ;;
        esac
    fi

    # The system names every version of glibc that it lacks, in no order.
    needed=$(printf '%s\n' "$answer" | awk '
        match($0, /GLIBC_[0-9]+\.[0-9]+/) {
            split(substr($0, RSTART + 6, RLENGTH - 6), part, ".")
            number = part[1] * 1000 + part[2]

            if (number > newest) {
                newest = number
                name = part[1] "." part[2]
            }
        }
        END { print name }')

    if [ -n "$needed" ]; then
        here=$(getconf GNU_LIBC_VERSION 2>/dev/null || true)
        advice='No release runs with an older one.'

        if [ "${needed%%.*}" -gt 2 ] || [ "${needed#*.}" -gt 28 ]; then
            advice='Releases after 0.2.0 need only glibc 2.28, so choose one of those when it is out.'
        fi

        die "Gitfleet $version needs glibc $needed or newer, and this system has ${here:-an older one}." \
            "Nothing was installed. $advice $cargo_way"
    fi

    die "The downloaded Gitfleet $version does not start on this system, so nothing was installed." \
        "It said: ${answer:-nothing}
$cargo_way"
}

clean_up() {
    trap '' INT TERM HUP

    [ -z "$replacing" ] || put_back || true

    rm -rf "$folder"
    rm -f "$new" "$new_alias"
    [ -z "$old_alias" ] || rm -f "$old_alias"

    # Only an empty folder goes, so an installed program keeps its own.
    [ -z "$created" ] || rmdir "$bin" 2>/dev/null || true
}

explain_path() {
    found=$(command -v gitfleet 2>/dev/null || true)

    case ":${PATH:-}:" in
        *":$bin:"*)
            if [ -n "$found" ] && [ "$found" != "$bin/gitfleet" ]; then
                info "Your terminal still finds $found first. Remove it to use the new one."
            fi

            return
            ;;
    esac

    line="export PATH=\"$bin:\$PATH\""

    # The files are named for people, who know them by these names.
    # shellcheck disable=SC2088
    case "${SHELL:-}" in
        */zsh) profile='~/.zshrc' ;;
        */fish) profile='~/.config/fish/config.fish' line="fish_add_path \"$bin\"" ;;
        # The terminal of macOS starts bash in a way that reads only this file.
        */bash) [ "$(uname -s)" = Darwin ] && profile='~/.bash_profile' || profile='~/.bashrc' ;;
        *) profile='~/.profile' ;;
    esac

    info "Add this line to $profile, then open a new terminal:"
    printf '%s\n' "$line"
}

main "$@"
