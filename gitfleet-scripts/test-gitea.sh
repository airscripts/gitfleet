#!/usr/bin/env bash
# Runs Gitfleet against real Forgejo and Gitea servers in Docker, on this machine only.
#
# usage: gitfleet-scripts/test-gitea.sh <gitfleet> [forgejo|gitea]
#
# It needs docker, git, curl, and jq. Everything it creates is called gf-test-... and is removed at
# the end, apart from the images.
set -euo pipefail

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
    echo "usage: $0 <gitfleet> [forgejo|gitea]" >&2
    exit 2
fi

gitfleet="$(realpath "$1")"
flavors="${2:-forgejo gitea}"

forgejo_image="${FORGEJO_IMAGE:-codeberg.org/forgejo/forgejo:17.0.5-rootless}"
gitea_image="${GITEA_IMAGE:-gitea/gitea:28.5.0-rootless}"

# Below 32768, because Linux gives higher ports to outgoing connections.
forgejo_port="${FORGEJO_PORT:-23117}"
gitea_port="${GITEA_PORT:-23118}"

work="$(mktemp -d)"
failures=0
created=()

clean_up() {
    for name in "${created[@]}"; do
        docker rm --force --volumes "$name" > /dev/null 2>&1 || true
        docker volume rm "$name" > /dev/null 2>&1 || true
    done

    rm -rf "$work"
}

trap clean_up EXIT

# The profiles, the tokens, and the Git settings of the person who runs this stay out of it.
unset GITFLEET_PROFILE GITFLEET_GITHUB_TOKEN GITFLEET_GITLAB_TOKEN
unset GITFLEET_FORGEJO_TOKEN GITFLEET_GITEA_TOKEN
export GITFLEET_CREDENTIAL_STORE=file
export GIT_CONFIG_NOSYSTEM=1
export GIT_TERMINAL_PROMPT=0

pass() {
    echo "  ok: $1"
}

fail() {
    echo "  FAILED: $1" >&2
    echo "    $2" >&2
    failures=$((failures + 1))
}

# check <name> <jq condition> <arguments of gitfleet>
check() {
    local name="$1" condition="$2" output
    shift 2

    if ! output="$("$gitfleet" "$@" --json 2> "$work/errors" < /dev/null)"; then
        fail "$name" "$output $(cat "$work/errors")"
    elif ! jq -e "$condition" <<< "$output" > /dev/null 2>&1; then
        fail "$name" "expected $condition in: $output"
    else
        pass "$name"
    fi
}

# refuse <name> <text of the error> <arguments of gitfleet>
refuse() {
    local name="$1" text="$2" output
    shift 2

    if output="$("$gitfleet" "$@" --json 2>&1 < /dev/null)"; then
        fail "$name" "it worked: $output"
    elif ! grep -qF "$text" <<< "$output"; then
        fail "$name" "expected '$text' in: $output"
    else
        pass "$name"
    fi
}

start_server() {
    local flavor="$1" image="$2" port="$3" prefix
    local name="gf-test-$flavor"

    if docker container inspect "$name" > /dev/null 2>&1; then
        echo "A container called $name exists already. Remove it first." >&2
        exit 1
    fi

    prefix="$(tr '[:lower:]' '[:upper:]' <<< "$flavor")"
    created+=("$name")

    docker volume create "$name" > /dev/null

    docker run --detach --name "$name" \
        --publish "127.0.0.1:$port:3000" \
        --volume "$name:/var/lib/gitea" \
        --memory 1g \
        --env "${prefix}__security__INSTALL_LOCK=true" \
        --env "${prefix}__database__DB_TYPE=sqlite3" \
        --env "${prefix}__server__ROOT_URL=http://127.0.0.1:$port$path/" \
        --env "${prefix}__server__USE_SUB_URL_PATH=true" \
        --env "${prefix}__server__DISABLE_SSH=true" \
        --env "${prefix}__log__LEVEL=Warn" \
        "$image" > /dev/null

    for _ in $(seq 60); do
        if curl --fail --silent --output /dev/null "http://127.0.0.1:$port$path/api/healthz"; then
            return
        fi

        sleep 1
    done

    docker logs --tail 30 "$name" >&2
    echo "$name did not start." >&2
    exit 1
}

write_profile() {
    local flavor="$1" host="$2" token="$3"

    mkdir -p "$GITFLEET_HOME/.config/gitfleet"

    cat > "$GITFLEET_HOME/.config/gitfleet/credentials.toml" << PROFILE
active_profile = "local"

[profiles.local]
provider = "$flavor"
host = "$host"
token = "$token"
PROFILE

    chmod 600 "$GITFLEET_HOME/.config/gitfleet/credentials.toml"
}

# use_token <flavor> <host> <name> <permissions>
use_token() {
    local token

    token="$(docker exec "gf-test-$1" gitea admin user generate-access-token \
        --username gf --token-name "$3" --scopes "$4" --raw | tail -n 1)"

    write_profile "$1" "$2" "$token"
}

check_foundation() {
    local flavor="$1" host="$2" clone="$3"

    check "the login is valid" '.active.valid and .active.user.login == "gf"' auth status

    check "a repository is created" '.full_name == "gf/one" and .visibility == "private"' \
        repo create one --private --initialize --description "First"
    check "a repository is viewed" '.description == "First" and .default_branch == "main"' \
        repo view gf/one
    check "a repository is edited" '.homepage == "https://example.com" and .visibility == "public"' \
        repo edit gf/one --homepage https://example.com --visibility public
    refuse "an internal repository is refused" "Visibility 'internal'" repo create other --internal

    # One page holds 50 at most, so a longer list proves that paging works.
    for number in $(seq 60); do
        "$gitfleet" api post --endpoint /user/repos --yes --json \
            --body "{\"name\":\"many-$number\"}" > /dev/null
    done

    check "a long list is complete" 'length == 61' repo list
    check "a search reads several pages" '(.items | length) == 60 and .total_count == 60' \
        search repos many --limit 80
    check "a search has pages" '(.items | length) == 5' search repos many --limit 55 --page 2

    check "a label is created" '.' label create "needs info" --color d4c5f9 --repo gf/one
    check "a label is listed" 'any(.[]; .name == "needs info" and .color == "d4c5f9")' \
        label list --repo gf/one
    check "a label is renamed" '.' label rename "needs info" "needs answer" --repo gf/one --yes
    check "a label is deleted" '.' label delete "needs answer" --repo gf/one --yes
    check "a label is gone" 'all(.[]; .name != "needs answer")' label list --repo gf/one

    check "labels follow a template" '.' label sync --template github --repo gf/one --yes

    check "a file is read" '.content | startswith("# one")' code view README.md --repo gf/one
    refuse "a missing file is not found" "not found" code view missing.md --repo gf/one
    check "a page of the website is named" ".url == \"$host/gf/one/src/branch/main/README.md\"" \
        browse open --repo gf/one --path README.md

    check "keys are listed" 'length == 0' identity ssh-key list
    check "a raw read works" '.version | length > 0' api get --endpoint /version

    check "an organization is created" '.username == "team"' \
        api post --endpoint /orgs --body '{"username":"team"}' --yes
    check "a fork goes to it" '.full_name == "team/one"' repo fork create gf/one --owner team
    check "forks are listed" 'length == 1' repo fork list --repo gf/one
    check "a repository of it is listed" 'length == 1' repo list --owner team --owner-type org

    check "a repository is starred" '.' repo star gf/one
    check "the star counts" '.stargazers_count == 1' repo view gf/one

    refuse "code search says that it is missing" "ode search" search code main

    check "a repository is cloned" '.' repo clone gf/one --directory "$clone"

    (
        cd "$clone"

        check "the folder finds its server" 'length > 0' label create here --color ffffff
        git remote set-url origin https://unknown.example.com/gf/one.git
        refuse "an unknown server is explained" "gitfleet auth login --provider" label list
        git remote set-url origin https://codeberg.org/gf/one.git
        refuse "the server of another profile is refused" "gitfleet auth detect" label list

        exit "$failures"
    ) || failures=$?

    check "a repository is renamed" '.' repo rename gf/one uno
    check "the old name leads to the new one" '.full_name == "gf/uno"' repo view gf/one
    check "the old name reads labels" '. | length > 0' label list --repo gf/one
    refuse "the old name changes nothing" "Use the new name" repo archive gf/one --yes
    check "a repository is archived" '.' repo archive gf/uno --yes
    check "it is archived" '.archived' repo view gf/uno
}

# The permissions that gitfleet-docs/authentication.md names are enough.
check_permissions() {
    local flavor="$1" host="$2"

    use_token "$flavor" "$host" reading read:user,read:repository
    check "reading needs only read:user and read:repository" 'length > 60' repo list
    check "a search needs no more" '.total_count == 60' search repos many
    refuse "reading does not allow a new repository" "403" repo create refused

    use_token "$flavor" "$host" labels write:issue,read:repository
    check "labels need write:issue and read:repository" '.' label create scoped --repo gf/many-1

    use_token "$flavor" "$host" issues read:issue,read:repository
    check "an issue search needs read:issue" '.total_count == 0' search issues nothing

    use_token "$flavor" "$host" creating write:user,write:repository
    check "a new repository needs write:user and write:repository" '.' repo create allowed
    check "deleting it needs no more" '.' repo delete gf/allowed --yes
    check "a star needs no more" '.' repo star gf/many-1

    use_token "$flavor" "$host" organization write:organization,write:user,write:repository
    check "an organization needs write:organization" '.' \
        repo create allowed --owner team --owner-type org
}

check_git() {
    local host="$1" authority="${1#http://}"

    export GIT_CONFIG_GLOBAL="$work/gitconfig"
    touch "$GIT_CONFIG_GLOBAL"

    "$gitfleet" api post --endpoint /user/repos --yes --json \
        --body '{"name":"closed","private":true,"auto_init":true}' > /dev/null

    "$gitfleet" auth setup-git > /dev/null

    if git clone --quiet "$host/gf/closed" "$work/closed" 2> "$work/clone.log"; then
        pass "Git clones a private repository through Gitfleet"
    else
        fail "Git clones a private repository through Gitfleet" "$(cat "$work/clone.log")"
    fi

    local answer
    answer="$(printf 'protocol=https\nhost=%s\n\n' "${authority%%/*}" |
        "$gitfleet" git-credential get)"

    if [ -z "$answer" ]; then
        pass "the token of an HTTP server is not given out for HTTPS"
    else
        fail "the token of an HTTP server is not given out for HTTPS" "it was"
    fi

    rm -rf "$work/closed"
}

for flavor in $flavors; do
    case "$flavor" in
        forgejo) image="$forgejo_image" port="$forgejo_port" path="" ;;
        gitea) image="$gitea_image" port="$gitea_port" path="/git" ;;
        *)
            echo "Unknown server: $flavor" >&2
            exit 2
            ;;
    esac

    host="http://127.0.0.1:$port$path"
    echo "$flavor on $host ($image)"

    start_server "$flavor" "$image" "$port"

    docker exec "gf-test-$flavor" gitea admin user create --username gf --email gf@example.com \
        --random-password --must-change-password=false --admin > /dev/null

    export GITFLEET_HOME="$work/$flavor"
    use_token "$flavor" "$host" everything all

    check_foundation "$flavor" "$host" "$work/$flavor-clone"
    check_git "$host"
    check_permissions "$flavor" "$host"
done

if [ "$failures" -gt 0 ]; then
    echo "$failures checks failed." >&2
    exit 1
fi

echo "All checks passed."
