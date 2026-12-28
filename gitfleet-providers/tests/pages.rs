//! A list that ends after its first page looks whole, so each one is read to its end.

use gitfleet_core::provider::GitProvider;
use gitfleet_providers::{GitHubProvider, GitLabProvider};
use serde_json::{Value, json};
use serial_test::serial;
use wiremock::matchers::{method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TOKENS: [&str; 2] = ["GITFLEET_GITHUB_TOKEN", "GITFLEET_GITLAB_TOKEN"];

fn set_tokens() {
    for name in TOKENS {
        // SAFETY: This test serializes process-environment mutation with `serial_test`.
        unsafe { std::env::set_var(name, "testtoken") };
    }

    // SAFETY: This test serializes process-environment mutation with `serial_test`.
    unsafe { std::env::set_var("GITFLEET_PROFILE", "__gitfleet_integration_test__") };
}

fn unset_tokens() {
    for name in TOKENS.into_iter().chain(["GITFLEET_PROFILE"]) {
        // SAFETY: This test serializes process-environment mutation with `serial_test`.
        unsafe { std::env::remove_var(name) };
    }
}

fn entry(number: u64) -> Value {
    json!({
        "id": number,
        "name": format!("entry-{number}"),
        "html_url": "",
        "created_at": "",
        "updated_at": "",
    })
}

/// One entry on each of two pages, alone or in the named field of an object.
async fn two_pages(server: &MockServer, endpoint: &str, field: Option<&str>) {
    let is_gitlab = endpoint.starts_with("/projects/");

    let body = |number| match field {
        Some(field) if !is_gitlab => json!({"total_count": 2, field: [entry(number)]}),
        _ => json!([entry(number)]),
    };

    let second = format!(
        "<{}{endpoint}?per_page=100&page=2>; rel=\"next\"",
        server.uri()
    );

    Mock::given(method("GET"))
        .and(path(endpoint))
        .and(query_param_is_missing("page"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("link", second.as_str())
                .insert_header("x-next-page", "2")
                .set_body_json(body(1)),
        )
        .expect(1)
        .mount(server)
        .await;

    Mock::given(method("GET"))
        .and(path(endpoint))
        .and(query_param("page", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body(2)))
        .expect(1)
        .mount(server)
        .await;
}

/// Checks that a list has the entries of both pages.
macro_rules! reads_both_pages {
    ($provider:ident, $endpoint:expr, $field:expr, $ops:ident.$list:ident($($argument:expr),*)) => {{
        let server = MockServer::start().await;

        two_pages(&server, $endpoint, $field).await;

        let provider = $provider::with_base_url(&server.uri());
        let ops = provider.$ops().expect("the operations");
        let found = ops.$list($($argument),*).await.expect($endpoint);
        let found = serde_json::to_value(found).expect("a value");

        let entries = match $field {
            Some(field) if found.is_object() => &found[field],
            _ => &found,
        };

        assert_eq!(entries.as_array().map(Vec::len), Some(2), "{}", $endpoint);
    }};
}

#[tokio::test]
#[serial]
async fn the_lists_of_github_are_read_to_their_end() {
    let none: Option<&str> = None;

    set_tokens();

    reads_both_pages!(
        GitHubProvider,
        "/repos/o/r/issues/7/comments",
        none,
        issue_ops.list_issue_comments("o/r", 7)
    );
    reads_both_pages!(
        GitHubProvider,
        "/repos/o/r/pulls/7/comments",
        none,
        change_ops.list_change_comments("o/r", 7)
    );
    reads_both_pages!(
        GitHubProvider,
        "/repos/o/r/issues/7/reactions",
        none,
        review_ops.list_reactions_for_issue("o/r", 7)
    );
    reads_both_pages!(
        GitHubProvider,
        "/repos/o/r/hooks",
        none,
        webhook_ops.list_webhooks("o/r")
    );
    reads_both_pages!(
        GitHubProvider,
        "/repos/o/r/rulesets",
        none,
        governance_ops.list_rulesets("o/r")
    );
    reads_both_pages!(
        GitHubProvider,
        "/users/someone/gists",
        none,
        snippet_ops.list_snippets("someone")
    );
    reads_both_pages!(
        GitHubProvider,
        "/repos/o/r/dependabot/alerts",
        none,
        advisory_ops.list_dependabot_alerts("o/r", None)
    );
    reads_both_pages!(
        GitHubProvider,
        "/repos/o/r/code-scanning/alerts",
        none,
        advisory_ops.list_codeql_alerts("o/r", None)
    );
    reads_both_pages!(
        GitHubProvider,
        "/repos/o/r/secret-scanning/alerts",
        none,
        advisory_ops.list_secret_scanning_alerts("o/r", None)
    );

    reads_both_pages!(
        GitHubProvider,
        "/notifications",
        none,
        notification_ops.list_notifications(false, false, None)
    );

    unset_tokens();
}

#[tokio::test]
#[serial]
async fn the_lists_of_github_inside_an_object_are_read_to_their_end() {
    set_tokens();

    reads_both_pages!(
        GitHubProvider,
        "/repos/o/r/actions/runners",
        Some("runners"),
        runner_ops.list_runners("o/r")
    );
    reads_both_pages!(
        GitHubProvider,
        "/repos/o/r/actions/secrets",
        Some("secrets"),
        secret_ops.list_repo_secrets("o", "r")
    );
    reads_both_pages!(
        GitHubProvider,
        "/repos/o/r/actions/variables",
        Some("variables"),
        variable_ops.list_repo_variables("o", "r")
    );
    reads_both_pages!(
        GitHubProvider,
        "/repos/o/r/environments",
        Some("environments"),
        environment_ops.list_environments("o", "r")
    );
    reads_both_pages!(
        GitHubProvider,
        "/repos/o/r/codespaces",
        Some("codespaces"),
        dev_env_ops.list_codespaces("o/r")
    );
    reads_both_pages!(
        GitHubProvider,
        "/repos/o/r/attestations/sha256:1",
        Some("attestations"),
        attestation_ops.list_attestations("o/r", "sha256:1")
    );

    unset_tokens();
}

#[tokio::test]
#[serial]
async fn the_lists_of_gitlab_are_read_to_their_end() {
    let none: Option<&str> = None;

    set_tokens();

    reads_both_pages!(
        GitLabProvider,
        "/projects/o%2Fr/issues/7/notes",
        none,
        issue_ops.list_issue_comments("o/r", 7)
    );
    reads_both_pages!(
        GitLabProvider,
        "/projects/o%2Fr/merge_requests/7/notes",
        none,
        change_ops.list_change_comments("o/r", 7)
    );
    reads_both_pages!(
        GitLabProvider,
        "/projects/o%2Fr/issues/7/award_emoji",
        none,
        review_ops.list_reactions_for_issue("o/r", 7)
    );
    reads_both_pages!(
        GitLabProvider,
        "/projects/o%2Fr/runners",
        none,
        runner_ops.list_runners("o/r")
    );
    reads_both_pages!(
        GitLabProvider,
        "/projects/o%2Fr/hooks",
        none,
        webhook_ops.list_webhooks("o/r")
    );
    reads_both_pages!(
        GitLabProvider,
        "/projects/o%2Fr/wikis",
        none,
        wiki_ops.list_wiki_pages("o/r")
    );
    reads_both_pages!(
        GitLabProvider,
        "/projects/o%2Fr/environments",
        Some("environments"),
        environment_ops.list_environments("o", "r")
    );
    reads_both_pages!(
        GitLabProvider,
        "/projects/o%2Fr/protected_tags",
        none,
        policy_ops.list_tag_protection("o/r")
    );
    reads_both_pages!(
        GitLabProvider,
        "/projects/o%2Fr/repository/tree",
        none,
        browse_ops.list_contents("o/r", None)
    );
    reads_both_pages!(
        GitLabProvider,
        "/projects/o%2Fr/templates/issues",
        none,
        template_ops.list_issue_templates("o/r")
    );
    reads_both_pages!(
        GitLabProvider,
        "/snippets",
        none,
        snippet_ops.list_snippets("")
    );
    reads_both_pages!(
        GitLabProvider,
        "/user/keys",
        none,
        identity_ops.list_ssh_keys()
    );
    reads_both_pages!(
        GitLabProvider,
        "/user/gpg_keys",
        none,
        identity_ops.list_gpg_keys()
    );

    reads_both_pages!(
        GitLabProvider,
        "/todos",
        none,
        notification_ops.list_notifications(false, false, None)
    );
    reads_both_pages!(
        GitLabProvider,
        "/templates/licenses",
        none,
        license_ops.list_licenses()
    );

    unset_tokens();
}

#[tokio::test]
#[serial]
async fn a_package_of_gitlab_is_found_behind_similar_names() {
    let server = MockServer::start().await;
    let endpoint = "/projects/o%2Fr/packages";
    let package = |name: &str| json!([{"id": 1, "name": name, "package_type": "npm"}]);

    Mock::given(method("GET"))
        .and(path(endpoint))
        .and(query_param_is_missing("page"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-next-page", "2")
                .set_body_json(package("card-tools")),
        )
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path(endpoint))
        .and(query_param("page", "2"))
        .and(query_param("package_name", "card"))
        .respond_with(ResponseTemplate::new(200).set_body_json(package("card")))
        .mount(&server)
        .await;

    set_tokens();

    let provider = GitLabProvider::with_base_url(&server.uri());
    let ops = provider.registry_ops().expect("the operations");
    let found = ops.get_package("o/r", "npm", "card").await;

    unset_tokens();

    assert_eq!(found.expect("the package")["name"], "card");
}
