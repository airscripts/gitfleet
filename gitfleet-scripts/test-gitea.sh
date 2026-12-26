#!/usr/bin/env bash
# Runs Gitfleet against real Forgejo and Gitea servers in Docker, on this machine only.
#
# usage: gitfleet-scripts/test-gitea.sh <gitfleet> [forgejo|gitea]
#
# It needs docker, git, curl, and jq. Everything it creates is called gf-test-... and is removed at
# the end, apart from the images.
set -euo pipefail

# Git tells a hook, and a command of a rebase, where its repository is. The Git commands below
# would change that one instead of the clones that they are meant for.
# shellcheck disable=SC2046
unset $(git rev-parse --local-env-vars)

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
containers=()
volumes=()

clean_up() {
    for name in "${containers[@]}"; do
        docker rm --force --volumes "$name" > /dev/null 2>&1 || true
    done

    for name in "${volumes[@]}"; do
        docker volume rm "$name" > /dev/null 2>&1 || true
    done

    rm -rf "${work:?}"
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

# What the next commands read from standard input.
input=/dev/null

# check <name> <jq condition> <arguments of gitfleet>
check() {
    local name="$1" condition="$2" output
    shift 2

    if ! output="$("$gitfleet" "$@" --json 2> "$work/errors" < "$input")"; then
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

    if output="$("$gitfleet" "$@" --json 2>&1 < "$input")"; then
        fail "$name" "it worked: $output"
    elif ! grep -qF -- "$text" <<< "$output"; then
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

    if docker volume inspect "$name" > /dev/null 2>&1; then
        echo "A volume called $name exists already. Remove it first." >&2
        exit 1
    fi

    prefix="$(tr '[:lower:]' '[:upper:]' <<< "$flavor")"

    # The end removes only what is noted here, so each is noted once this run has made it.
    docker volume create "$name" > /dev/null
    volumes+=("$name")

    docker create --name "$name" \
        --publish "127.0.0.1:$port:3000" \
        --volume "$name:/var/lib/gitea" \
        --memory 1g \
        --env "${prefix}__security__INSTALL_LOCK=true" \
        --env "${prefix}__database__DB_TYPE=sqlite3" \
        --env "${prefix}__server__ROOT_URL=http://127.0.0.1:$port$path/" \
        --env "${prefix}__server__LOCAL_ROOT_URL=http://127.0.0.1:3000$path/" \
        --env "${prefix}__server__USE_SUB_URL_PATH=true" \
        --env "${prefix}__server__DISABLE_SSH=true" \
        --env "${prefix}__log__LEVEL=Warn" \
        "$image" > /dev/null
    containers+=("$name")

    docker start "$name" > /dev/null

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

token_of_profile() {
    sed -n 's/^token = "\(.*\)"$/\1/p' "$GITFLEET_HOME/.config/gitfleet/credentials.toml"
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
    refuse "a repository goes public only with a yes" "use --yes" \
        repo edit gf/one --visibility public
    check "a repository is edited" '.homepage == "https://example.com" and .visibility == "public"' \
        repo edit gf/one --homepage https://example.com --visibility public --yes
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
        # Without the clone, the commands below would change the repository of this script.
        cd "$clone" || exit "$((failures + 1))"

        check "the folder finds its server" 'length > 0' label create here --color ffffff
        git -C "$clone" remote set-url origin https://unknown.example.com/gf/one.git
        refuse "an unknown server is explained" "gitfleet auth login --provider" label list
        git -C "$clone" remote set-url origin https://codeberg.org/gf/one.git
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

check_collaboration() {
    local flavor="$1" host="$2" number milestone

    "$gitfleet" repo create work --initialize --json > /dev/null
    "$gitfleet" label create bug --color ee0701 --repo gf/work --json > /dev/null

    check "an issue is created" '.number == 1 and .state == "open"' \
        issue create Crash --body "It stops" --repo gf/work
    check "issues are listed" '.total_count == 1 and .items[0].title == "Crash"' \
        issue list --repo gf/work
    check "an issue is viewed" '.user.login == "gf" and .body == "It stops"' \
        issue view 1 --repo gf/work

    check "an issue without comments has none" 'length == 0' \
        review comment list 1 --target issue --repo gf/work
    check "an issue is commented" '.body == "Seen"' \
        review comment create 1 Seen --target issue --repo gf/work
    check "its comment is listed" 'length == 1 and .[0].user.login == "gf"' \
        review comment list 1 --target issue --repo gf/work

    check "an issue without reactions has none" 'length == 0' \
        review reaction list 1 --repo gf/work
    check "a reaction is added" '.content == "heart"' \
        review reaction create 1 heart --repo gf/work
    check "a reaction is listed" '.[0].user == "gf"' review reaction list 1 --repo gf/work
    refuse "a reaction is not deleted by ID" "does not support" \
        review reaction delete 0 1 --repo gf/work --yes

    for method in merge squash rebase; do
        "$gitfleet" api post --endpoint "/repos/gf/work/contents/$method.txt" --yes --json \
            --body "{\"content\":\"aGVsbG8=\",\"message\":\"$method\",\"new_branch\":\"$method\"}" \
            > /dev/null

        number="$("$gitfleet" change create "Add $method" --head "$method" --repo gf/work --json |
            jq .number)"

        # The server decides in the background whether a change can be merged.
        for _ in $(seq 30); do
            if "$gitfleet" change view "$number" --repo gf/work --json | jq -e .mergeable \
                > /dev/null; then
                break
            fi

            sleep 1
        done

        check "a change is merged with $method" '.merged' \
            change merge "$number" --method "$method" --repo gf/work --yes
        check "it is merged" '.merged and .state == "closed"' \
            change view "$number" --repo gf/work
    done

    "$gitfleet" api post --endpoint /repos/gf/work/contents/draft.txt --yes --json \
        --body '{"content":"aGVsbG8=","message":"draft","new_branch":"draft"}' > /dev/null
    check "a draft is a draft" '.draft and .title == "WIP: Later"' \
        change create Later --head draft --draft --repo gf/work
    check "changes are filtered by state" 'length == 1' change list --repo gf/work
    check "changes are filtered by their base" 'length == 1' \
        change list --base-branch main --repo gf/work
    check "another base has none" 'length == 0' change list --base-branch other --repo gf/work
    check "issues do not list changes" '.total_count == 1' issue list --state all --repo gf/work

    milestone="$("$gitfleet" planning milestone create One --repo gf/work --json | jq .number)"
    check "a milestone has a due date" '.due_on | startswith("2027-01-31")' \
        planning milestone update "$milestone" --due-date 2027-01-31 --repo gf/work
    check "a milestone is closed" '.state == "Closed"' \
        planning milestone update "$milestone" --state closed --repo gf/work
    check "closed milestones are listed" 'length == 1' \
        planning milestone list --state closed --repo gf/work
    check "a milestone is deleted" '.' \
        planning milestone delete "$milestone" --repo gf/work --yes
    refuse "it is gone" "not found" planning milestone view "$milestone" --repo gf/work
    refuse "projects are not supported" "does not support" planning project list --owner gf

    check "a release is created" '.tag_name == "v1.0" and (.assets | length) == 0' \
        release create --tag v1.0 --title One --repo gf/work
    check "a release with a slash in its tag is created" '.prerelease' \
        release create --tag tool/v1.0 --prerelease --repo gf/work
    check "it is found" '.tag_name == "tool/v1.0"' release view tool/v1.0 --repo gf/work

    echo hello > "$work/tool.txt"
    curl --fail --silent --show-error --output /dev/null \
        --header "Authorization: token $(token_of_profile)" \
        --form "attachment=@$work/tool.txt" \
        "$host/api/v1/repos/gf/work/releases/$(
            "$gitfleet" release view v1.0 --repo gf/work --json | jq .id
        )/assets?name=tool.txt"
    check "a release shows its files" '.assets[0].name == "tool.txt"' \
        release view v1.0 --repo gf/work

    check "releases are listed" 'length == 2' release list --repo gf/work
    check "a release is deleted by its tag" '.' release delete tool/v1.0 --repo gf/work --yes
    check "the other one is still there" 'length == 1' release list --repo gf/work

    use_token "$flavor" "$host" planning write:issue,read:repository
    check "issues need write:issue and read:repository" '.number > 0' \
        issue create Scoped --repo gf/work
    check "milestones need no more" '.title == "Scoped"' \
        planning milestone create Scoped --repo gf/work

    use_token "$flavor" "$host" releases write:repository,read:issue
    check "releases and changes need write:repository" '.tag_name == "v2.0"' \
        release create --tag v2.0 --repo gf/work
    check "changes need no more" '.title == "WIP: Later"' change view 5 --repo gf/work

    use_token "$flavor" "$host" fleet write:repository,read:user
}

# as_ann <flavor> <host> <method> <path> <body>: a request of a second person.
as_ann() {
    curl --fail --silent --show-error --output /dev/null --request "$3" \
        --header "Authorization: token $(< "$work/$1-ann")" \
        --header "Content-Type: application/json" --data "$5" "$2/api/v1$4"
}

add_runner() {
    local flavor="$1" host="$2" token

    if [ "$flavor" = forgejo ]; then
        "$gitfleet" api post --endpoint /repos/gf/rest/actions/runners --yes --json \
            --body '{"name":"box"}' > /dev/null
        return
    fi

    token="$("$gitfleet" api post --yes --json --body '{}' \
        --endpoint /repos/gf/rest/actions/runners/registration-token | jq -r .token)"

    curl --fail --silent --show-error --output /dev/null \
        --header "Content-Type: application/json" \
        --data "{\"name\":\"box\",\"token\":\"$token\",\"labels\":[\"x\"],\"version\":\"v1\"}" \
        "$host/api/actions/runner.v1.RunnerService/Register"
}

# Previews of commands that would each leave something behind.
check_dry_run() {
    local kind

    echo "never-shown-value" > "$work/value"
    check "an issue is previewed" \
        '.dry_run and .target == "gf/rest issue Broken" and (.change | endswith("/repos/gf/rest/issues"))' \
        issue create Broken --repo gf/rest --dry-run
    check "a label is previewed" '.dry_run' label create new --repo gf/rest --dry-run
    check "a repository is previewed" '.dry_run' repo create previewed --dry-run
    check "a webhook is previewed without its path" \
        '.dry_run and .options.url == "http://127.0.0.1:9"' \
        webhook create --url http://127.0.0.1:9/hook --events push --repo gf/rest --dry-run
    check "a wiki page is previewed" '.dry_run' \
        wiki create --title Home --content Text --repo gf/rest --dry-run
    check "a branch rule is previewed" '.dry_run' \
        policy branch-protection set main --repo gf/rest --dry-run
    check "a tag rule is previewed" '.dry_run' \
        policy tag-protection create 'v*' --repo gf/rest --dry-run

    for kind in secret variable; do
        input="$work/value"
        check "a $kind is previewed without its value" \
            '.dry_run and (tostring | contains("never-shown") | not)' \
            "$kind" set KEY --stdin --repo gf/rest --dry-run
        input=/dev/null
        check "no $kind was made" '.total_count == 0' "$kind" list --repo gf/rest
    done

    check "a raw request is previewed without values" \
        '.endpoint == "/user/repos?a=[hidden]" and .body == {"name": "[hidden]"}' \
        api post --endpoint '/user/repos?a=never-shown' --body '{"name":"never-shown"}' --dry-run
    refuse "a missing wiki page has no preview" "not found" \
        wiki delete Missing --repo gf/rest --yes --dry-run
    refuse "what the server lacks has no preview" "does not support" \
        environment delete live --repo gf/rest --yes --dry-run
    refuse "a merge has no preview" "has no preview" change merge 1 --repo gf/rest --yes --dry-run
    check "no issue was made" '.total_count == 0' issue list --repo gf/rest
    check "no label was made" 'all(.[]; .name != "new")' label list --repo gf/rest
    check "no webhook was made" 'length == 0' webhook list --repo gf/rest
    check "no wiki page was made" 'length == 0' wiki list --repo gf/rest
    check "no tag rule was made" 'length == 0' policy tag-protection list --repo gf/rest
    refuse "no branch rule was made" "not found" policy branch-protection get main --repo gf/rest
    refuse "no repository was made" "not found" repo view gf/previewed
}

check_pipelines() {
    local flavor="$1" workflow

    workflow="$(printf 'name: Build\non: [push, workflow_dispatch]\njobs:\n  t:\n    runs-on: x\n    steps:\n      - run: echo hi\n' | base64 | tr -d '\n')"
    "$gitfleet" api post --endpoint /repos/gf/rest/contents/.gitea/workflows/ci.yml --yes --json \
        --body "{\"content\":\"$workflow\",\"message\":\"ci\"}" > /dev/null

    # The server creates the run in the background.
    for _ in $(seq 30); do
        if "$gitfleet" pipeline list-runs --repo gf/rest --json | jq -e '.total_count == 1' \
            > /dev/null; then
            break
        fi

        sleep 1
    done

    check "a push starts a run" \
        '.workflow_runs[0] | .name == "ci" and .status == "queued" and .head_branch == "main"' \
        pipeline list-runs --repo gf/rest
    check "a workflow is started" '.' pipeline trigger ci.yml --ref main --repo gf/rest
    refuse "a workflow has to be named" "Name the workflow" \
        pipeline trigger --ref main --repo gf/rest
    refuse "an unknown workflow is not found" "not found" \
        pipeline trigger other.yml --ref main --repo gf/rest

    for _ in $(seq 13); do
        "$gitfleet" pipeline trigger ci.yml --ref main --repo gf/rest --json > /dev/null
    done

    check "runs have pages" '(.workflow_runs | length) == 5 and .total_count == 15' \
        pipeline list-runs --limit 10 --page 2 --repo gf/rest

    refuse "a run is not cancelled without a yes" "--yes" pipeline cancel 1 --repo gf/rest
    check "a dry run cancels nothing" '.dry_run' pipeline cancel 1 --repo gf/rest --dry-run
    check "the run still waits" '.status == "queued"' pipeline view-run 1 --repo gf/rest
    check "a run is cancelled" '.' pipeline cancel 1 --repo gf/rest --yes
    check "it says so" '.status == "completed" and .conclusion == "cancelled"' \
        pipeline view-run 1 --repo gf/rest
    check "runs are filtered" '.total_count == 1' \
        pipeline list-runs --filter status=cancelled --repo gf/rest
    check "a run is repeated" '.' pipeline rerun 1 --repo gf/rest
    check "it waits again" '.status == "queued"' pipeline view-run 1 --repo gf/rest

    if [ "$flavor" = gitea ]; then
        check "workflows are listed" '.workflows[0].id == "ci.yml"' \
            pipeline list-def --repo gf/rest
        check "a workflow is viewed" '.name == "Build"' pipeline view-def ci.yml --repo gf/rest
    else
        refuse "workflows are not listed" "does not support" pipeline list-def --repo gf/rest
    fi
}

check_secrets() {
    local flavor="$1" kind

    echo "first-secret-value" > "$work/value"

    for kind in secret variable; do
        input="$work/value"
        check "a $kind is created from standard input" '.' "$kind" set api_key --stdin \
            --repo gf/rest
        refuse "input that nobody asked for is not read" "--stdin" \
            "$kind" set api_key --repo gf/rest
        input=/dev/null
        refuse "a $kind without a value is refused" "it is empty" \
            "$kind" set api_key --stdin --repo gf/rest

        if [ "$flavor" = gitea ]; then
            "$gitfleet" api put --endpoint "/repos/gf/rest/actions/${kind}s/API_KEY" --yes --json \
                --body '{"data":"x","value":"x","description":"Mine"}' > /dev/null
        fi

        input="$work/value"
        check "a $kind is replaced" '.' "$kind" set API_KEY --stdin --repo gf/rest
        input=/dev/null

        if [ "$flavor" = gitea ]; then
            check "the description of the $kind stays" '.[0].description == "Mine"' \
                api get --endpoint "/repos/gf/rest/actions/${kind}s"
        fi

        check "a $kind is listed without its value" \
            ".total_count == 1 and .${kind}s[0].name == \"API_KEY\" and (tostring | contains(\"value\") | not)" \
            "$kind" list --repo gf/rest
        refuse "a $kind with a bad name is refused" "name" "$kind" set bad-name x --repo gf/rest

        refuse "a $kind is not deleted without a yes" "--yes" \
            "$kind" delete API_KEY --repo gf/rest
        check "a dry run keeps the $kind" '.dry_run' \
            "$kind" delete API_KEY --repo gf/rest --dry-run
        check "the $kind is still there" '.total_count == 1' "$kind" list --repo gf/rest
        check "a $kind is deleted" '.' "$kind" delete API_KEY --repo gf/rest --yes
        check "the $kind is gone" '.total_count == 0' "$kind" list --repo gf/rest
        refuse "a missing $kind is not found" "not found" \
            "$kind" delete API_KEY --repo gf/rest --yes
    done

    refuse "there is no public key" "does not support" secret public-key --repo gf/rest
}

check_webhooks() {
    local hook

    echo "webhook-secret-value" > "$work/value"
    input="$work/value"
    check "a webhook is created" '.active and (tostring | contains("webhook-secret") | not)' \
        webhook create --url http://127.0.0.1:9/hook --events push --events pull_request \
        --secret-stdin --active --repo gf/rest
    input=/dev/null

    hook="$("$gitfleet" webhook list --repo gf/rest --json | jq '.[0].id')"
    refuse "a webhook for an unknown event is refused" "deployment" \
        webhook create --url http://127.0.0.1:9/hook --events deployment --active --repo gf/rest
    check "none is left behind" 'length == 1 and (.[0].events | index("pull_request"))' \
        webhook list --repo gf/rest
    check "the case of an event does not matter" '.events == ["push"]' \
        webhook create --url http://127.0.0.1:9/hook --events Push --active --repo gf/rest
    check "the second webhook is deleted" '.' webhook delete "$(
        "$gitfleet" webhook list --repo gf/rest --json | jq '[.[].id] | max'
    )" --repo gf/rest --yes
    check "a webhook is tested" '.' webhook test "$hook" --repo gf/rest
    refuse "a webhook is not deleted without a yes" "--yes" webhook delete "$hook" --repo gf/rest
    check "a webhook is deleted" '.' webhook delete "$hook" --repo gf/rest --yes
    refuse "it is gone" "not found" webhook test "$hook" --repo gf/rest
}

check_rules() {
    local flavor="$1" field=apply_to_admins rule

    [ "$flavor" = forgejo ] || field=block_admin_merge_override

    refuse "a free branch has no rule" "not found" \
        policy branch-protection get main --repo gf/rest
    check "a branch is protected" ".rule_name == \"main\" and .$field and (.enable_push | not)" \
        policy branch-protection set main --repo gf/rest

    "$gitfleet" api patch --endpoint /repos/gf/rest/branch_protections/main --yes --json \
        --body '{"required_approvals":2,"enable_push":true}' > /dev/null
    check "protecting it again changes nothing" \
        '.required_approvals == 2 and .enable_push and .changed == false' \
        policy branch-protection set main --repo gf/rest
    refuse "a branch in other case is not the same" "not found" \
        policy branch-protection set MAIN --repo gf/rest
    refuse "a branch that does not exist gets no rule" "not found" \
        policy branch-protection set mian --repo gf/rest
    check "no other rule appeared" 'length == 1' \
        api get --endpoint /repos/gf/rest/branch_protections

    "$gitfleet" api post --endpoint /repos/gf/rest/branches --yes --json \
        --body '{"new_branch_name":"release/1","old_branch_name":"main"}' > /dev/null
    check "a pattern is protected" '.rule_name == "release/*"' \
        policy branch-protection set 'release/*' --repo gf/rest
    check "it covers a branch" '.rule_name == "release/*"' \
        policy branch-protection get release/1 --repo gf/rest
    "$gitfleet" api patch --endpoint '/repos/gf/rest/branch_protections/release%2F*' --yes --json \
        --body '{"required_approvals":2}' > /dev/null
    check "a covered branch keeps its approvals" \
        '.rule_name == "release/*" and .required_approvals == 2 and .changed == false' \
        policy branch-protection set release/1 --repo gf/rest
    check "the pattern is still in effect" '.effective_branch_protection_name == "release/*"' \
        api get --endpoint /repos/gf/rest/branches/release%2F1

    check "a narrower pattern says that the older rule wins" '.note | contains("older rule")' \
        policy branch-protection set 'release/1*' --repo gf/rest
    check "the older rule does win" '.effective_branch_protection_name == "release/*"' \
        api get --endpoint /repos/gf/rest/branches/release%2F1
    check "the narrower rule is deleted" '.' \
        policy branch-protection delete 'release/1*' --repo gf/rest --yes

    "$gitfleet" repo create empty --json > /dev/null
    refuse "a branch of an empty repository needs a pattern" "a pattern such as 'main*'" \
        policy branch-protection set main --repo gf/empty
    check "a pattern protects it" '.rule_name == "main*"' \
        policy branch-protection set 'main*' --repo gf/empty

    refuse "a rule is not deleted without a yes" "--yes" \
        policy branch-protection delete main --repo gf/rest
    check "a rule is deleted" '.' policy branch-protection delete main --repo gf/rest --yes
    check "a rule for a pattern is deleted" '.' \
        policy branch-protection delete 'release/*' --repo gf/rest --yes
    refuse "a rule is gone" "not found" policy branch-protection get release/1 --repo gf/rest

    check "one branch is protected" '.rule_name == "release/1"' \
        policy branch-protection set release/1 --repo gf/rest
    check "a pattern beside it is allowed" '.note | contains("older rule")' \
        policy branch-protection set 'rel*' --repo gf/rest
    check "the rule of the branch stays in effect" \
        '.effective_branch_protection_name == "release/1"' \
        api get --endpoint /repos/gf/rest/branches/release%2F1
    check "a protected branch is shown in a dry run" '.dry_run and .changed == false' \
        policy branch-protection set release/1 --repo gf/rest --dry-run
    check "the pattern is deleted" '.' \
        policy branch-protection delete 'rel*' --repo gf/rest --yes
    check "the rule of the branch is deleted" '.' \
        policy branch-protection delete release/1 --repo gf/rest --yes

    check "a tag is protected" '.pattern == "v*"' \
        policy tag-protection create 'v*' --repo gf/rest
    rule="$("$gitfleet" policy tag-protection list --repo gf/rest --json | jq -r '.[0].identifier')"
    check "its creator is allowed" '.whitelist_usernames == ["gf"]' \
        api get --endpoint "/repos/gf/rest/tag_protections/$rule"
    refuse "a pattern does not name a rule" "by its number" \
        policy tag-protection delete 'v*' --repo gf/rest --yes
    check "a tag rule is deleted" '.' \
        policy tag-protection delete "$rule" --repo gf/rest --yes
    check "no tag rule is left" 'length == 0' policy tag-protection list --repo gf/rest
}

check_wiki() {
    check "a wiki without pages is empty" 'length == 0' wiki list --repo gf/rest
    refuse "the wiki of a missing repository is not found" "not found" wiki list --repo gf/none
    check "a page is created" '.content == "Hello"' \
        wiki create --title Home --content Hello --repo gf/rest
    refuse "a page is not created twice" "already exists" \
        wiki create --title Home --content Other --repo gf/rest
    check "a page with a difficult name is created" '.title == "Guides/How To-Do é?"' \
        wiki create --title "Guides/How To-Do é?" --content Hello --repo gf/rest
    check "it is found by its title" '.content == "Hello"' \
        wiki view "Guides/How To-Do é?" --repo gf/rest
    check "it is edited" '.title == "Guides/How To-Do é?" and .content == "Changed"' \
        wiki edit "Guides/How To-Do é?" --content Changed --repo gf/rest
    refuse "a missing page is not edited" "not found" \
        wiki edit Hme --content Changed --repo gf/rest
    check "no other page appeared" 'length == 2 and any(.[]; .title == "Home")' \
        wiki list --repo gf/rest
    check "a page is found by its path" '.content == "Changed"' wiki view \
        "$("$gitfleet" wiki list --repo gf/rest --json |
            jq -r '.[] | select(.title != "Home").path')" --repo gf/rest
    refuse "a page is not deleted without a yes" "--yes" wiki delete Home --repo gf/rest
    check "a page is deleted" '.' wiki delete "Guides/How To-Do é?" --repo gf/rest --yes
    check "the other page stays" 'length == 1' wiki list --repo gf/rest

    "$gitfleet" wiki create --title "a b" --content space --repo gf/rest --json > /dev/null
    "$gitfleet" wiki create --title "a-b" --content hyphen --repo gf/rest --json > /dev/null
    check "a similar title is another page" '.content == "hyphen"' wiki view a-b --repo gf/rest
    check "only the named page is edited" '.title == "a-b"' \
        wiki edit a-b --content edited --repo gf/rest
    check "its neighbour keeps its text" '.content == "space"' wiki view "a b" --repo gf/rest
    check "only the named page is deleted" '.' wiki delete a-b --repo gf/rest --yes
    refuse "deleting it again does not reach the neighbour" "wiki page 'a b'" \
        wiki delete a-b --repo gf/rest --yes
    refuse "nor does an edit" "wiki page 'a b'" \
        wiki edit a-b --content Other --repo gf/rest
    check "its neighbour is still there" 'map(.title) | sort == ["Home", "a b"]' \
        wiki list --repo gf/rest
    check "its neighbour is found by its path" '.title == "a b"' wiki view a-b --repo gf/rest
    check "its neighbour is deleted" '.' wiki delete "a b" --repo gf/rest --yes
}

check_people() {
    local flavor="$1" host="$2"

    "$gitfleet" api post --endpoint /orgs --body '{"username":"crew"}' --yes --json > /dev/null

    check "a team is created" '.slug == "Web-Devs" and .units_map["repo.code"] == "read"' \
        access team create crew "Web-Devs"
    refuse "a team name with a space is explained" "Name" access team create crew "Two Words"
    check "teams are listed" 'length == 2' access team list crew
    "$gitfleet" api put --yes --json --body '{}' --endpoint "/teams/$(
        "$gitfleet" access team list crew --json | jq '.[] | select(.name == "Web-Devs").id'
    )/members/ann" > /dev/null
    check "a team has members" '.[0].login == "ann"' access team list-members crew web-devs
    refuse "a missing team is not found" "not found" access team list-members crew none
    check "an organization has members" 'length == 2 and .[0].type == "User"' \
        access org list-members crew
    refuse "nobody is invited to an organization" "does not support" access org invite crew ann
    refuse "nobody is removed without a yes" "--yes" access org remove crew ann
    check "a member is removed" '.' access org remove crew ann --yes
    refuse "a stranger is not removed" "not found" access org remove crew ann --yes
    refuse "the last owner stays" "last member" access org remove crew gf --yes

    as_ann "$flavor" "$host" POST /repos/gf/rest/issues '{"title":"Hello","body":"@gf"}'

    for _ in $(seq 30); do
        if "$gitfleet" inbox list --json | jq -e 'length > 0' > /dev/null; then
            break
        fi

        sleep 1
    done

    check "a notification is listed" \
        '.[0] | .subject_title == "Hello" and .unread and .repository == "gf/rest"' inbox list
    check "one repository has its own" 'length == 1' inbox list --repo gf/rest
    refuse "participation is unknown" "does not support" inbox list --participating
    refuse "notifications are not read without a yes" "--yes" inbox mark-read
    check "notifications are read" '.' inbox mark-read --yes
    check "none is unread" 'length == 0' inbox list
    check "all of them are still there" 'length == 1 and (.[0].unread | not)' inbox list --all
}

check_rest() {
    local flavor="$1" host="$2" template version

    "$gitfleet" repo create rest --initialize --json > /dev/null

    check_dry_run
    check_pipelines "$flavor"
    check_secrets "$flavor"
    check_webhooks
    check_rules "$flavor"
    check_wiki
    check_people "$flavor" "$host"

    add_runner "$flavor" "$host"
    check "a runner is listed" '.[0].name == "box" and .[0].status == "offline"' \
        runner list --repo gf/rest
    refuse "a runner is not removed without a yes" "--yes" runner remove 1 --repo gf/rest
    check "a runner is removed" '.' runner remove 1 --repo gf/rest --yes
    check "no runner is left" 'length == 0' runner list --repo gf/rest

    for version in 1.0 1.1; do
        echo hello | curl --fail --silent --show-error --output /dev/null --upload-file - \
            --header "Authorization: token $(token_of_profile)" \
            "$host/api/packages/gf/generic/tool/$version/tool.txt"
    done
    check "packages are listed by version" 'length == 2 and .[0].package_type == "generic"' \
        registry list --owner gf
    check "another type has none" 'length == 0' \
        registry list --owner gf --package-type npm
    check "a package has its versions" '.version == "1.1" and .versions == ["1.1", "1.0"]' \
        registry view --owner gf --package-type generic --package-name tool
    refuse "a missing package is not found" "not found" \
        registry view --owner gf --package-type generic --package-name too

    check "a repository without templates has none" 'length == 0' template list --repo gf/rest
    template="$(printf -- '---\nname: Bug\nabout: A bug\nlabels:\n  - bug\n---\nBody\n' | base64 | tr -d '\n')"
    "$gitfleet" api post --endpoint /repos/gf/rest/contents/.gitea/ISSUE_TEMPLATE/bug.md \
        --yes --json --body "{\"content\":\"$template\",\"message\":\"template\"}" > /dev/null
    check "a template is listed" '.[0].name == "Bug" and .[0].labels == ["bug"]' \
        template list --repo gf/rest

    check "licenses are listed" 'length > 5' license list
    check "a license is viewed" '.body | startswith("MIT License")' license view MIT

    refuse "environments are not supported" "does not support" environment list --repo gf/rest
    refuse "deployments are not supported" "does not support" deploy list --repo gf/rest
    refuse "snippets are not supported" "does not support" snippet list --owner gf

    use_token "$flavor" "$host" automation write:repository
    check "variables need write:repository" '.' variable set MODE fast --repo gf/rest
    check "runs need no more" '.total_count > 0' pipeline list-runs --repo gf/rest
    check "webhooks need no more" 'length == 0' webhook list --repo gf/rest
    check "the wiki needs no more" 'length == 1' wiki list --repo gf/rest
    check "branch rules need no more" '.' policy branch-protection set main --repo gf/rest
    refuse "a tag rule needs read:user" "403" policy tag-protection create 'v*' --repo gf/rest

    use_token "$flavor" "$host" rules write:repository,read:user
    check "a tag rule needs no more than that" '.' \
        policy tag-protection create 'v*' --repo gf/rest

    use_token "$flavor" "$host" inbox write:notification
    check "notifications need write:notification" 'length == 0' inbox list
    use_token "$flavor" "$host" packages read:package
    check "packages need read:package" 'length == 2' registry list --owner gf
    use_token "$flavor" "$host" people write:organization
    check "teams need write:organization" '.' access team create crew writers
    use_token "$flavor" "$host" texts read:misc
    check "licenses need read:misc" '.key == "MIT"' license view MIT

    use_token "$flavor" "$host" last write:repository,read:user
}

# One workspace with a repository on each server.
check_fleet() {
    export GITFLEET_HOME="$work/fleet"
    mkdir -p "$GITFLEET_HOME/.config/gitfleet"

    {
        echo 'active_profile = "forgejo"'

        for flavor in forgejo gitea; do
            sed "1,2d; s/^\[profiles.local\]/[profiles.$flavor]/" \
                "$work/$flavor/.config/gitfleet/credentials.toml"
        done
    } > "$GITFLEET_HOME/.config/gitfleet/credentials.toml"

    chmod 600 "$GITFLEET_HOME/.config/gitfleet/credentials.toml"

    "$gitfleet" workspace define --name fleet --json \
        --repos "forgejo@http://127.0.0.1:$forgejo_port:gf/work" \
        --repos "gitea@http://127.0.0.1:$gitea_port/git:gf/work" > /dev/null

    check "a workspace is archived on both servers" '.summary.archived == 2' \
        workspace archive fleet --yes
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

    docker exec "gf-test-$flavor" gitea admin user create --username ann --email ann@example.com \
        --random-password --must-change-password=false > /dev/null
    docker exec "gf-test-$flavor" gitea admin user generate-access-token --username ann \
        --token-name issues --scopes write:issue --raw | tail -n 1 > "$work/$flavor-ann"

    export GITFLEET_HOME="$work/$flavor"
    use_token "$flavor" "$host" everything all

    check_foundation "$flavor" "$host" "$work/$flavor-clone"
    check_git "$host"
    check_permissions "$flavor" "$host"

    use_token "$flavor" "$host" collaboration all
    check_collaboration "$flavor" "$host"

    use_token "$flavor" "$host" rest all
    check_rest "$flavor" "$host"
done

if [ "$flavors" = "forgejo gitea" ]; then
    echo "both"
    check_fleet
fi

if [ "$failures" -gt 0 ]; then
    echo "$failures checks failed." >&2
    exit 1
fi

echo "All checks passed."
