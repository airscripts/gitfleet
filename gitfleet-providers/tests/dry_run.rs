//! The safety net below `--dry-run`. It counts for the whole process, so these tests have a file of
//! their own.

use gitfleet_core::errors::GitfleetError;
use gitfleet_core::provider::GitProvider;
use gitfleet_providers::{GitHubProvider, GitLabProvider};
use serde_json::json;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn is_stopped<T>(result: Result<T, GitfleetError>) -> bool {
    matches!(result, Err(GitfleetError::DryRun(_)))
}

/// GitHub is asked for an ID before each of these changes, also with POST.
#[tokio::test]
async fn a_dry_run_reads_with_graphql_and_stops_at_the_mutation() {
    // SAFETY: All tests in this file set the same values.
    unsafe {
        std::env::set_var("GITFLEET_GITHUB_TOKEN", "testtoken");
        std::env::set_var("GITFLEET_HOME", env!("CARGO_TARGET_TMPDIR"));
        std::env::set_var("GITFLEET_CREDENTIAL_STORE", "file");
    }

    gitfleet_core::dry_run::turn_on();

    let server = MockServer::start().await;

    for (query, data) in [
        ("GetRepoId", json!({ "repository": { "id": "R_1" } })),
        (
            "ProjectOwner",
            json!({ "repositoryOwner": { "id": "O_1" } }),
        ),
    ] {
        Mock::given(method("POST"))
            .and(path("/graphql"))
            .and(body_string_contains(query))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": data })))
            .expect(1)
            .mount(&server)
            .await;
    }

    let provider = GitHubProvider::with_base_url(&server.uri());

    let discussion = provider
        .discussion_ops()
        .unwrap()
        .create_discussion("org", "repo", "Title", "Body", Some("C_1"))
        .await;

    let project = provider
        .planning_ops()
        .unwrap()
        .create_project("org", "Title", None)
        .await;

    assert!(is_stopped(discussion));
    assert!(is_stopped(project));
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn a_dry_run_stops_the_changes_of_gitlab() {
    // SAFETY: All tests in this file set the same values.
    unsafe {
        std::env::set_var("GITFLEET_GITLAB_TOKEN", "testtoken");
        std::env::set_var("GITFLEET_HOME", env!("CARGO_TARGET_TMPDIR"));
        std::env::set_var("GITFLEET_CREDENTIAL_STORE", "file");
    }

    gitfleet_core::dry_run::turn_on();

    let server = MockServer::start().await;
    let provider = GitLabProvider::with_base_url(&server.uri());

    // Asks first whether the variable is there.
    let variable = provider
        .variable_ops()
        .unwrap()
        .set_repo_variable("org", "repo", "KEY", "value")
        .await;

    let wiki = provider
        .wiki_ops()
        .unwrap()
        .create_wiki_page("org/repo", "Title", "Text")
        .await;

    assert!(is_stopped(variable));
    assert!(is_stopped(wiki));

    let requests = server.received_requests().await.unwrap();

    assert!(!requests.is_empty());
    assert!(requests.iter().all(|request| request.method == "GET"));
}
