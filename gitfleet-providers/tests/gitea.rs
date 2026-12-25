//! Forgejo and Gitea share one implementation, so most tests run for both of them.
//!
//! The answers follow the swagger documents of Forgejo 17 and Gitea 28, shortened to the fields
//! that matter. `gitfleet-scripts/test-gitea.sh` runs the program against real servers.

use gitfleet_core::errors::GitfleetError;
use gitfleet_core::provider::GitProvider;
use gitfleet_core::types::{Label, MilestoneState};
use gitfleet_providers::GiteaProvider;
use gitfleet_providers::gitea::Flavor;
use serde_json::{Value, json};
use wiremock::matchers::{any, body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const TOKEN: &str = "testtoken";
const BOTH: [Flavor; 2] = [Flavor::Forgejo, Flavor::Gitea];

fn provider(flavor: Flavor, server: &MockServer) -> GiteaProvider {
    GiteaProvider::with_server_url(flavor, &server.uri(), Some(TOKEN.to_string()))
}

fn repository(id: usize) -> Value {
    json!({
        "id": id,
        "name": format!("repo-{id}"),
        "full_name": format!("org/repo-{id}"),
        "owner": { "login": "org" },
        "description": "",
        "website": "https://example.com",
        "private": false,
        "internal": false,
        "fork": false,
        "archived": false,
        "default_branch": "main",
        "stars_count": 4,
        "open_issues_count": 2,
        "language": "Rust",
        "html_url": format!("https://git.example.com/org/repo-{id}"),
        "clone_url": format!("https://git.example.com/org/repo-{id}.git"),
        "updated_at": "2026-01-02T00:00:00Z"
    })
}

fn labels() -> Value {
    json!([
        { "id": 11, "name": "bug", "color": "EE0701", "description": "" },
        { "id": 12, "name": "Bug", "color": "ffffff", "description": "Another one" }
    ])
}

async fn answer(server: &MockServer, verb: &str, endpoint: &str, response: ResponseTemplate) {
    Mock::given(method(verb))
        .and(path(endpoint))
        .and(header("authorization", "token testtoken"))
        .respond_with(response)
        .mount(server)
        .await;
}

fn query_number(request: &Request, name: &str) -> usize {
    request
        .url
        .query_pairs()
        .find(|(key, _)| key == name)
        .and_then(|(_, value)| value.parse().ok())
        .unwrap()
}

/// A list that the server cuts into pages of at most `cap` entries, as real ones do.
fn paged(total: usize, cap: usize) -> impl Fn(&Request) -> ResponseTemplate {
    move |request| {
        let size = query_number(request, "limit").min(cap);
        let start = (query_number(request, "page") - 1) * size;

        let items: Vec<Value> = (start + 1..=total.min(start + size))
            .map(repository)
            .collect();

        ResponseTemplate::new(200)
            .insert_header("x-total-count", total.to_string().as_str())
            .set_body_json(items)
    }
}

async fn requests(server: &MockServer) -> usize {
    server.received_requests().await.unwrap().len()
}

#[tokio::test]
async fn a_repository_looks_like_one_of_the_other_providers() {
    for flavor in BOTH {
        let server = MockServer::start().await;
        let found = ResponseTemplate::new(200).set_body_json(repository(7));

        answer(&server, "GET", "/git/api/v1/repos/org/repo-7", found).await;

        let provider = GiteaProvider::with_server_url(
            flavor,
            &format!("{}/git", server.uri()),
            Some(TOKEN.to_string()),
        );

        let repository = provider
            .repo_ops()
            .unwrap()
            .get_repo("org/repo-7")
            .await
            .unwrap();

        assert_eq!(provider.id(), flavor.id());
        assert_eq!(repository["full_name"], "org/repo-7");
        assert_eq!(repository["visibility"], "public");
        assert_eq!(repository["stargazers_count"], 4);
        assert_eq!(repository["homepage"], "https://example.com");
        assert_eq!(repository["description"], Value::Null);
        assert_eq!(repository["owner"]["login"], "org");
    }
}

#[tokio::test]
async fn a_long_list_is_read_to_its_end() {
    for (total, cap) in [(120, 50), (100, 50), (70, 30), (0, 50)] {
        let server = MockServer::start().await;

        Mock::given(path("/api/v1/user/repos"))
            .respond_with(paged(total, cap))
            .mount(&server)
            .await;

        let found = provider(Flavor::Forgejo, &server)
            .repo_ops()
            .unwrap()
            .list_user_repos()
            .await
            .unwrap();

        let ids: Vec<u64> = found.iter().map(|repository| repository.id).collect();

        assert_eq!(ids, (1..=total as u64).collect::<Vec<_>>(), "{total} {cap}");
    }
}

#[tokio::test]
async fn a_link_to_another_server_only_says_that_there_is_more() {
    let server = MockServer::start().await;
    let elsewhere = MockServer::start().await;

    let link = format!(
        "<{}/api/v1/orgs/org/repos?page=2>; rel=\"next\"",
        elsewhere.uri()
    );

    Mock::given(path("/api/v1/orgs/org/repos"))
        .and(query_param("page", "1"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("link", link.as_str())
                .set_body_json(json!([repository(1)])),
        )
        .mount(&server)
        .await;

    Mock::given(path("/api/v1/orgs/org/repos"))
        .and(query_param("page", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([repository(2)])))
        .mount(&server)
        .await;

    let found = provider(Flavor::Gitea, &server)
        .repo_ops()
        .unwrap()
        .list_org_repos("org")
        .await
        .unwrap();

    assert_eq!(found.len(), 2);
    assert_eq!(requests(&elsewhere).await, 0);
}

#[tokio::test]
async fn a_page_of_results_is_the_same_on_servers_with_small_pages() {
    for cap in [50, 30, 7] {
        for total in [250_usize, 80, 70, 0] {
            let server = MockServer::start().await;

            Mock::given(path("/api/v1/repos/search"))
                .respond_with(move |request: &Request| {
                    let size = query_number(request, "limit").min(cap);
                    let start = (query_number(request, "page") - 1) * size;
                    let items: Vec<Value> = (start + 1..=total.min(start + size))
                        .map(repository)
                        .collect();

                    ResponseTemplate::new(200)
                        .insert_header("x-total-count", total.to_string().as_str())
                        .set_body_json(json!({ "ok": true, "data": items }))
                })
                .mount(&server)
                .await;

            let provider = provider(Flavor::Gitea, &server);
            let search = provider.search_ops().unwrap();

            for (limit, page) in [(80, 2), (100, 3), (50, 2), (10, 1), (10, 8)] {
                let found = search
                    .search_repos("repo", None, None, limit, Some(page))
                    .await
                    .unwrap();

                let names: Vec<&str> = found
                    .items
                    .iter()
                    .map(|item| item["full_name"].as_str().unwrap())
                    .collect();

                let start = (page - 1) as usize * limit as usize;
                let expected: Vec<String> = (start + 1..=total.min(start + limit as usize))
                    .map(|number| format!("org/repo-{number}"))
                    .collect();

                assert_eq!(names, expected, "{limit} {page} of {total} by {cap}");
                assert_eq!(found.total_count, total as u64);
            }
        }
    }
}

#[tokio::test]
async fn the_old_name_of_a_repository_leads_to_the_new_one() {
    let server = MockServer::start().await;

    let moved = ResponseTemplate::new(301).insert_header("location", "/api/v1/repos/org/repo-2");
    let found = ResponseTemplate::new(200).set_body_json(repository(2));

    answer(&server, "GET", "/api/v1/repos/org/old", moved).await;
    answer(&server, "GET", "/api/v1/repos/org/repo-2", found).await;

    let repository = provider(Flavor::Forgejo, &server)
        .repo_ops()
        .unwrap()
        .get_repo("org/old")
        .await
        .unwrap();

    assert_eq!(repository["name"], "repo-2");
}

#[tokio::test]
async fn a_token_does_not_follow_a_redirect_to_another_server() {
    for flavor in BOTH {
        let server = MockServer::start().await;
        let elsewhere = MockServer::start().await;

        Mock::given(any())
            .respond_with(ResponseTemplate::new(307).insert_header(
                "location",
                format!("{}/api/v1/user", elsewhere.uri()).as_str(),
            ))
            .mount(&server)
            .await;

        let provider = provider(flavor, &server);

        let read = provider.auth_ops().unwrap().get_authenticated_user().await;
        let write = provider.repo_ops().unwrap().star_repo("org/repo").await;

        for error in [read.unwrap_err(), write.unwrap_err()] {
            assert!(error.to_string().contains("redirected to"), "{error}");
            assert!(!error.to_string().contains(TOKEN));
        }

        assert_eq!(requests(&elsewhere).await, 0);
    }
}

#[tokio::test]
async fn a_change_is_not_turned_into_a_read_by_a_redirect() {
    let server = MockServer::start().await;
    let moved = ResponseTemplate::new(301).insert_header("location", "/api/v1/repos/org/new");

    answer(&server, "PATCH", "/api/v1/repos/org/old", moved).await;

    let error = provider(Flavor::Gitea, &server)
        .repo_ops()
        .unwrap()
        .archive_repo("org/old")
        .await
        .unwrap_err();

    assert!(
        error.to_string().contains("/api/v1/repos/org/new"),
        "{error}"
    );
    assert_eq!(requests(&server).await, 1);
}

#[tokio::test]
async fn a_redirect_in_a_circle_ends() {
    let server = MockServer::start().await;
    let moved = ResponseTemplate::new(302).insert_header("location", "/api/v1/user");

    answer(&server, "GET", "/api/v1/user", moved).await;

    let error = provider(Flavor::Gitea, &server)
        .auth_ops()
        .unwrap()
        .get_authenticated_user()
        .await
        .unwrap_err();

    assert!(error.to_string().contains("too many times"), "{error}");
}

#[tokio::test]
async fn nothing_is_asked_without_a_token_unless_it_is_public() {
    let server = MockServer::start().await;

    Mock::given(path("/api/v1/repos/org/repo-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(repository(1)))
        .mount(&server)
        .await;

    let provider = GiteaProvider::with_server_url(Flavor::Forgejo, &server.uri(), None);
    let repositories = provider.repo_ops().unwrap();

    let error = repositories.list_user_repos().await.unwrap_err();

    assert!(matches!(error, GitfleetError::TokenRequired(_)), "{error}");
    assert_eq!(requests(&server).await, 0);

    repositories.get_repo("org/repo-1").await.unwrap();

    let received = server.received_requests().await.unwrap();

    assert!(!received[0].headers.contains_key("authorization"));
}

#[tokio::test]
async fn a_refusal_of_the_server_keeps_its_kind_and_hides_the_token() {
    type Check = fn(&GitfleetError) -> bool;

    let cases: [(u16, Check); 4] = [
        (401, |error| matches!(error, GitfleetError::Auth(_))),
        (404, |error| matches!(error, GitfleetError::NotFound(_))),
        (422, |error| {
            matches!(error, GitfleetError::Unprocessable(_))
        }),
        (429, |error| matches!(error, GitfleetError::RateLimit(_))),
    ];

    for (status, is_expected) in cases {
        let server = MockServer::start().await;

        answer(
            &server,
            "DELETE",
            "/api/v1/repos/org/repo",
            ResponseTemplate::new(status).set_body_json(json!({ "message": TOKEN })),
        )
        .await;

        let error = provider(Flavor::Gitea, &server)
            .repo_ops()
            .unwrap()
            .delete_repo("org/repo")
            .await
            .unwrap_err();

        assert!(is_expected(&error), "{status}: {error:?}");
        assert!(!format!("{error:?} {error}").contains(TOKEN));
    }
}

#[tokio::test]
async fn the_reason_of_the_server_is_shown_but_not_trusted() {
    let long = "x".repeat(5000);

    let cases = [
        (
            403,
            json!({ "message": "token lacks write:user" }),
            " (token lacks write:user)",
        ),
        (
            405,
            json!({ "message": "Please try again later" }),
            " (Please try again later)",
        ),
        (
            403,
            json!({ "message": "bad\u{1b}[31m\r\u{202e}token testtoken" }),
            " (bad[31m token [redacted])",
        ),
        (403, json!({ "message": "test\u{7}token" }), " ([redacted])"),
        (
            403,
            json!({ "message": "bad TESTTOKEN" }),
            " (bad [redacted])",
        ),
        (
            403,
            json!({ "message": "bad Basic dXNlcjp0ZXN0dG9rZW4=" }),
            " (bad Basic [redacted])",
        ),
        (403, json!({ "message": "" }), ""),
        (403, json!({ "error": "other shape" }), ""),
        (409, json!("no object"), ""),
        (
            403,
            json!({ "message": long }),
            &format!(" ({})", "x".repeat(200)),
        ),
    ];

    for (status, body, reason) in cases {
        let server = MockServer::start().await;
        let refused = ResponseTemplate::new(status).set_body_json(body);

        answer(&server, "PUT", "/api/v1/user/starred/org/repo", refused).await;

        let error = provider(Flavor::Forgejo, &server)
            .repo_ops()
            .unwrap()
            .star_repo("org/repo")
            .await
            .unwrap_err();

        assert_eq!(
            error.to_string(),
            format!("Unexpected status code.: {status}{reason}")
        );
    }
}

#[tokio::test]
async fn a_new_repository_is_private_or_public_but_not_internal() {
    for flavor in BOTH {
        let server = MockServer::start().await;

        Mock::given(method("POST"))
            .and(path("/api/v1/orgs/org/repos"))
            .and(body_json(json!({
                "name": "repo-1",
                "private": true,
                "auto_init": true,
                "description": "New"
            })))
            .respond_with(ResponseTemplate::new(201).set_body_json(repository(1)))
            .expect(1)
            .mount(&server)
            .await;

        let provider = provider(flavor, &server);
        let repositories = provider.repo_ops().unwrap();
        let create = |visibility| {
            repositories.create_repo(
                "repo-1",
                visibility,
                Some("org"),
                Some("org"),
                Some("New"),
                true,
            )
        };

        create("private").await.unwrap();

        let error = create("internal").await.unwrap_err();

        assert!(matches!(error, GitfleetError::Unprocessable(_)), "{error}");
    }
}

#[tokio::test]
async fn an_edit_uses_the_names_of_the_server() {
    let server = MockServer::start().await;

    Mock::given(method("PATCH"))
        .and(path("/api/v1/repos/org/repo-1"))
        .and(body_json(json!({
            "description": "New",
            "website": "https://example.org",
            "private": true
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(repository(1)))
        .expect(1)
        .mount(&server)
        .await;

    provider(Flavor::Forgejo, &server)
        .repo_ops()
        .unwrap()
        .update_repo(
            "org/repo-1",
            json!({
                "description": "New",
                "homepage": "https://example.org",
                "visibility": "private"
            }),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn a_label_is_found_by_its_name_and_changed_by_its_id() {
    let server = MockServer::start().await;
    let list = ResponseTemplate::new(200).set_body_json(labels());

    answer(&server, "GET", "/api/v1/repos/org/repo/labels", list).await;

    Mock::given(method("PATCH"))
        .and(path("/api/v1/repos/org/repo/labels/12"))
        .and(body_json(json!({
            "name": "defect",
            "color": "#00ff00",
            "description": "Broken"
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 12, "name": "defect", "color": "00FF00", "description": "Broken"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let provider = provider(Flavor::Gitea, &server);
    let operations = provider.label_ops().unwrap();

    let desired = Label {
        name: "defect".to_string(),
        color: "00ff00".to_string(),
        description: "Broken".to_string(),
        new_name: None,
    };

    let updated = operations
        .update_label("Bug", &desired, "org/repo")
        .await
        .unwrap();

    assert_eq!(updated.color, "00ff00");

    let error = operations
        .delete_label("missing", "org/repo")
        .await
        .unwrap_err();

    assert!(matches!(error, GitfleetError::NotFound(_)), "{error}");
    assert!(error.to_string().contains("missing"), "{error}");
}

#[tokio::test]
async fn only_gitea_searches_code() {
    let server = MockServer::start().await;

    Mock::given(path("/api/v1/repos/org/repo/code/search"))
        .and(query_param("q", "fn main"))
        .and(query_param("limit", "20"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "total_count": 1,
            "incomplete_results": false,
            "items": [{
                "name": "main.rs",
                "path": "src/main.rs",
                "html_url": "https://gitea.com/org/repo/src/main.rs",
                "repository": { "full_name": "org/repo" }
            }]
        })))
        .mount(&server)
        .await;

    let search = |flavor| {
        let provider = provider(flavor, &server);

        async move {
            provider
                .code_ops()
                .unwrap()
                .search_code("fn main", Some("org/repo"), None, 20, None)
                .await
        }
    };

    let error = search(Flavor::Forgejo).await.unwrap_err();

    assert_eq!(
        error.to_string(),
        "Provider \"forgejo\" does not support code search."
    );
    assert_eq!(requests(&server).await, 0);

    let found = search(Flavor::Gitea).await.unwrap();

    assert_eq!(found[0].file, "src/main.rs");
    assert_eq!(found[0].repo, "org/repo");
}

#[tokio::test]
async fn an_older_gitea_says_what_code_search_needs() {
    let server = MockServer::start().await;

    answer(
        &server,
        "GET",
        "/api/v1/search/code",
        ResponseTemplate::new(404),
    )
    .await;

    let error = provider(Flavor::Gitea, &server)
        .search_ops()
        .unwrap()
        .search_code("fn main", 20, None)
        .await
        .unwrap_err();

    assert!(error.to_string().contains("Gitea 29"), "{error}");
}

#[tokio::test]
async fn found_issues_are_sorted_only_where_the_server_can() {
    let server = MockServer::start().await;

    Mock::given(path("/api/v1/repos/issues/search"))
        .and(query_param("type", "issues"))
        .and(query_param("state", "all"))
        .and(query_param("sort", "latest"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-total-count", "1")
                .set_body_json(json!([{ "number": 3, "title": "Crash" }])),
        )
        .mount(&server)
        .await;

    let forgejo = provider(Flavor::Forgejo, &server);
    let gitea = provider(Flavor::Gitea, &server);

    let found = forgejo
        .search_ops()
        .unwrap()
        .search_issues("crash", Some("latest"), None, 10, None)
        .await
        .unwrap();

    assert_eq!(found.total_count, 1);
    assert_eq!(found.items[0]["title"], "Crash");

    for (provider, sort, order) in [
        (&gitea, Some("latest"), None),
        (&forgejo, None, Some("asc")),
    ] {
        let error = provider
            .search_ops()
            .unwrap()
            .search_issues("crash", sort, order, 10, None)
            .await
            .unwrap_err();

        assert!(
            matches!(error, GitfleetError::UnsupportedCapability(_)),
            "{error}"
        );
    }
}

#[tokio::test]
async fn a_file_is_read_from_a_reference_with_a_slash() {
    let server = MockServer::start().await;

    Mock::given(path("/api/v1/repos/org/repo/contents/docs/a%20b.md"))
        .and(query_param("ref", "feature/one"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "path": "docs/a b.md",
            "encoding": "base64",
            "content": "aGVsbG8="
        })))
        .mount(&server)
        .await;

    let file = provider(Flavor::Forgejo, &server)
        .code_ops()
        .unwrap()
        .get_file_contents("org/repo", "docs/a b.md", Some("feature/one"))
        .await
        .unwrap();

    assert_eq!(file["content"], "hello");
}

#[tokio::test]
async fn a_gpg_key_is_named_by_its_address() {
    let server = MockServer::start().await;

    let keys = ResponseTemplate::new(200).set_body_json(json!([
        {
            "id": 1,
            "key_id": "ABCD",
            "created_at": "2026-01-01T00:00:00Z",
            "emails": [{ "email": "dev@example.com", "verified": true }]
        },
        { "id": 2, "key_id": "EF01", "created_at": "2026-01-01T00:00:00Z", "emails": null }
    ]));

    answer(&server, "GET", "/api/v1/user/gpg_keys", keys).await;

    let found = provider(Flavor::Gitea, &server)
        .identity_ops()
        .unwrap()
        .list_gpg_keys()
        .await
        .unwrap();

    assert_eq!(found[0].name, "dev@example.com");
    assert_eq!(found[1].name, "EF01");
}

#[tokio::test]
async fn a_raw_change_may_answer_without_content() {
    let server = MockServer::start().await;

    let endpoint = "/api/v1/user/starred/org/repo";

    answer(&server, "PUT", endpoint, ResponseTemplate::new(204)).await;
    answer(&server, "DELETE", endpoint, ResponseTemplate::new(204)).await;

    let provider = provider(Flavor::Forgejo, &server);
    let raw = provider.raw_api_ops().unwrap();

    let done = raw.raw_put("/user/starred/org/repo", json!({})).await;
    let deleted = raw.raw_delete("/user/starred/org/repo").await;

    assert_eq!(done.unwrap()["status"], "done");
    assert_eq!(deleted.unwrap()["status"], "deleted");

    // Gitea answers a merge with status 200 and nothing else.
    let merge = "/api/v1/repos/org/repo/pulls/1/merge";

    answer(&server, "POST", merge, ResponseTemplate::new(200)).await;

    let merged = raw.raw_post("/repos/org/repo/pulls/1/merge", json!({}));

    assert_eq!(merged.await.unwrap()["status"], "done");

    // Nothing was changed by reading, so an answer without content says nothing.
    for (path, status) in [("empty", 200), ("nothing", 204)] {
        let endpoint = format!("/api/v1/{path}");

        answer(&server, "GET", &endpoint, ResponseTemplate::new(status)).await;

        let read = raw.raw_get(&format!("/{path}")).await;

        assert!(read.is_err(), "{path}: {read:?}");
    }

    for endpoint in ["/../../admin", "/..\\..\\..\\admin"] {
        let escape = raw.raw_get(endpoint).await.unwrap_err();

        assert!(escape.to_string().contains("traversal"), "{escape}");
    }
}

fn pull(number: u64) -> Value {
    json!({
        "number": number,
        "title": "WIP: Faster search",
        "state": "open",
        "draft": true,
        "merged": false,
        "mergeable": true,
        "html_url": format!("https://git.example.com/org/repo/pulls/{number}"),
        "body": "Why it is faster",
        "allow_maintainer_edit": true,
        "user": { "login": "dev" },
        "labels": [{ "id": 11, "name": "bug", "color": "ee0701" }],
        "requested_reviewers": null,
        "head": {
            "ref": "faster",
            "sha": "abc123",
            "repo": { "full_name": "dev/repo", "html_url": "https://git.example.com/dev/repo" }
        },
        "base": { "ref": "main", "sha": "def456", "repo": { "full_name": "org/repo" } }
    })
}

#[tokio::test]
async fn a_draft_is_made_with_the_words_that_mark_one() {
    for flavor in BOTH {
        let server = MockServer::start().await;

        Mock::given(method("POST"))
            .and(path("/api/v1/repos/org/repo/pulls"))
            .and(body_json(json!({
                "title": "WIP: Faster search",
                "head": "dev:faster",
                "base": "main",
                "body": ""
            })))
            .respond_with(ResponseTemplate::new(201).set_body_json(pull(5)))
            .expect(1)
            .mount(&server)
            .await;

        let change = provider(flavor, &server)
            .change_ops()
            .unwrap()
            .create_change(
                "org/repo",
                "Faster search",
                "dev:faster",
                "main",
                None,
                true,
            )
            .await
            .unwrap();

        assert_eq!(change.number, 5);
        assert_eq!(change.draft, Some(true));
        assert_eq!(change.user.unwrap().login, "dev");
        assert_eq!(change.head.r#ref, "faster");
        assert_eq!(change.head.repo.unwrap().full_name, "dev/repo");
        assert!(change.maintainer_can_modify);
    }
}

#[tokio::test]
async fn a_title_that_marks_a_draft_is_sent_as_it_is() {
    let cases = [
        ("WIP: Faster search", true, "WIP: Faster search"),
        ("wip:Faster search", true, "wip:Faster search"),
        ("[WIP] Faster search", true, "[WIP] Faster search"),
        ("  WIP: Faster search ", true, "WIP: Faster search"),
        ("WIPE the cache", true, "WIP: WIPE the cache"),
        ("Faster search", false, "Faster search"),
    ];

    for (title, draft, sent) in cases {
        let server = MockServer::start().await;

        Mock::given(method("POST"))
            .and(path("/api/v1/repos/org/repo/pulls"))
            .and(body_json(json!({
                "title": sent,
                "head": "faster",
                "base": "main",
                "body": ""
            })))
            .respond_with(ResponseTemplate::new(201).set_body_json(pull(5)))
            .expect(1)
            .mount(&server)
            .await;

        provider(Flavor::Forgejo, &server)
            .change_ops()
            .unwrap()
            .create_change("org/repo", title, "faster", "main", None, draft)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn a_merge_names_the_commit_that_was_looked_at() {
    for (flavor, field) in [(Flavor::Forgejo, "Do"), (Flavor::Gitea, "do")] {
        let server = MockServer::start().await;
        let found = ResponseTemplate::new(200).set_body_json(pull(5));

        answer(&server, "GET", "/api/v1/repos/org/repo/pulls/5", found).await;

        Mock::given(method("POST"))
            .and(path("/api/v1/repos/org/repo/pulls/5/merge"))
            .and(body_json(
                json!({ field: "squash", "head_commit_id": "abc123" }),
            ))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&server)
            .await;

        let result = provider(flavor, &server)
            .change_ops()
            .unwrap()
            .merge_change("org/repo", 5, "squash")
            .await
            .unwrap();

        assert_eq!(result["merged"], true);
    }
}

#[tokio::test]
async fn changes_are_filtered_with_the_names_of_each_server() {
    for (flavor, base_filter) in [(Flavor::Forgejo, "base"), (Flavor::Gitea, "base_branch")] {
        let server = MockServer::start().await;

        Mock::given(path("/api/v1/repos/org/repo/pulls"))
            .and(query_param("state", "open"))
            .and(query_param(base_filter, "release/1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([pull(5)])))
            .mount(&server)
            .await;

        let provider = provider(flavor, &server);
        let changes = provider.change_ops().unwrap();

        let found = changes
            .list_changes("org/repo", "open", 10, None, Some("release/1"), None)
            .await
            .unwrap();

        assert_eq!(found.len(), 1);

        let by_head = changes
            .list_changes(
                "org/repo",
                "open",
                10,
                None,
                Some("release/1"),
                Some("faster"),
            )
            .await;

        match flavor {
            Flavor::Forgejo => {
                by_head.unwrap();

                let received = server.received_requests().await.unwrap();

                assert!(received[1].url.query().unwrap().contains("head=faster"));
            }
            Flavor::Gitea => {
                let error = by_head.unwrap_err();

                assert!(
                    matches!(error, GitfleetError::UnsupportedCapability(_)),
                    "{error}"
                );
            }
        }
    }
}

#[tokio::test]
async fn a_new_issue_gets_its_labels_by_their_ids() {
    let server = MockServer::start().await;
    let list = ResponseTemplate::new(200).set_body_json(labels());

    answer(&server, "GET", "/api/v1/repos/org/repo/labels", list).await;

    Mock::given(method("POST"))
        .and(path("/api/v1/repos/org/repo/issues"))
        .and(body_json(json!({
            "title": "Crash",
            "body": "It stops",
            "labels": [12],
            "assignees": ["dev"]
        })))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(json!({ "number": 9, "title": "Crash" })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let provider = provider(Flavor::Gitea, &server);
    let issues = provider.issue_ops().unwrap();
    let assignees = ["dev".to_string()];

    let issue = issues
        .create_issue(
            "org/repo",
            "Crash",
            Some("It stops"),
            &["Bug".to_string()],
            &assignees,
        )
        .await
        .unwrap();

    assert_eq!(issue["number"], 9);

    // Creating the issue without the label would look like success.
    let error = issues
        .create_issue("org/repo", "Crash", None, &["missing".to_string()], &[])
        .await
        .unwrap_err();

    assert!(error.to_string().contains("missing"), "{error}");
}

#[tokio::test]
async fn a_list_of_issues_has_no_pull_requests_and_knows_its_total() {
    let server = MockServer::start().await;

    Mock::given(path("/api/v1/repos/org/repo/issues"))
        .and(query_param("type", "issues"))
        .and(query_param("state", "closed"))
        .and(query_param("labels", "bug,needs info"))
        .and(query_param("assigned_by", "dev"))
        .and(query_param("limit", "10"))
        .respond_with(|request: &Request| {
            let is_last_page = query_number(request, "page") == 2;
            let count = if is_last_page { 1 } else { 10 };

            ResponseTemplate::new(200)
                .insert_header("x-total-count", "11")
                .set_body_json(vec![json!({ "number": 1, "title": "Old" }); count])
        })
        .mount(&server)
        .await;

    let found = provider(Flavor::Forgejo, &server)
        .issue_ops()
        .unwrap()
        .list_issues(
            "org/repo",
            "closed",
            10,
            Some(2),
            &["bug".to_string(), "needs info".to_string()],
            &["dev".to_string()],
        )
        .await
        .unwrap();

    assert_eq!(found["total_count"], 11);
    assert_eq!(found["items"].as_array().unwrap().len(), 1);
    assert_eq!(found["items"][0]["title"], "Old");
}

#[tokio::test]
async fn an_empty_list_may_be_null() {
    let server = MockServer::start().await;

    for endpoint in ["reactions", "comments"] {
        answer(
            &server,
            "GET",
            &format!("/api/v1/repos/org/repo/issues/1/{endpoint}"),
            ResponseTemplate::new(200).set_body_json(Value::Null),
        )
        .await;
    }

    let provider = provider(Flavor::Gitea, &server);

    let reactions = provider
        .review_ops()
        .unwrap()
        .list_reactions_for_issue("org/repo", 1)
        .await
        .unwrap();

    let comments = provider
        .issue_ops()
        .unwrap()
        .list_issue_comments("org/repo", 1)
        .await
        .unwrap();

    assert!(reactions.is_empty());
    assert_eq!(comments, json!([]));
}

#[tokio::test]
async fn a_reaction_is_not_deleted_by_an_id_it_does_not_have() {
    let server = MockServer::start().await;

    let error = provider(Flavor::Forgejo, &server)
        .review_ops()
        .unwrap()
        .delete_reaction_for_issue("org/repo", 1, 0)
        .await
        .unwrap_err();

    assert!(
        matches!(error, GitfleetError::UnsupportedCapability(_)),
        "{error}"
    );
    assert_eq!(requests(&server).await, 0);
}

#[tokio::test]
async fn a_due_date_ends_with_its_day() {
    let server = MockServer::start().await;

    Mock::given(method("PATCH"))
        .and(path("/api/v1/repos/org/repo/milestones/31"))
        .and(body_json(json!({
            "due_on": "2027-01-31T23:59:59Z",
            "state": "closed"
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 31,
            "title": "One",
            "state": "closed",
            "due_on": "2027-01-31T23:59:59Z",
            "open_issues": 1,
            "closed_issues": 2
        })))
        .expect(1)
        .mount(&server)
        .await;

    let milestone = provider(Flavor::Gitea, &server)
        .planning_ops()
        .unwrap()
        .update_milestone(
            "org/repo",
            31,
            json!({ "due_on": "2027-01-31", "state": "closed" }),
        )
        .await
        .unwrap();

    assert_eq!(milestone.number, 31);
    assert!(matches!(milestone.state, MilestoneState::Closed));
    assert_eq!(milestone.closed_issues, 2);
}

#[tokio::test]
async fn a_release_is_deleted_by_its_tag_before_its_id() {
    let server = MockServer::start().await;
    let tagged = ResponseTemplate::new(200).set_body_json(json!({ "id": 7 }));

    answer(
        &server,
        "GET",
        "/api/v1/repos/org/repo/releases/tags/2026",
        tagged,
    )
    .await;

    for id in [7, 41] {
        answer(
            &server,
            "DELETE",
            &format!("/api/v1/repos/org/repo/releases/{id}"),
            ResponseTemplate::new(204),
        )
        .await;
    }

    let provider = provider(Flavor::Forgejo, &server);
    let releases = provider.release_ops().unwrap();

    releases.delete_release("org/repo", "2026").await.unwrap();
    releases.delete_release("org/repo", "41").await.unwrap();

    let error = releases.delete_release("org/repo", "v9").await.unwrap_err();

    assert!(matches!(error, GitfleetError::NotFound(_)), "{error}");

    let deleted: Vec<String> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|request| request.method.as_str() == "DELETE")
        .map(|request| request.url.path().to_string())
        .collect();

    assert_eq!(
        deleted,
        [
            "/api/v1/repos/org/repo/releases/7",
            "/api/v1/repos/org/repo/releases/41"
        ]
    );
}

#[tokio::test]
async fn a_release_shows_its_files() {
    let server = MockServer::start().await;

    let release = json!({
        "id": 7,
        "tag_name": "v1.0",
        "name": "One",
        "draft": false,
        "prerelease": false,
        "assets": [{
            "id": 3,
            "name": "tool.tar.gz",
            "size": 12,
            "browser_download_url": "https://git.example.com/org/repo/releases/download/v1.0/tool.tar.gz"
        }]
    });

    answer(
        &server,
        "GET",
        "/api/v1/repos/org/repo/releases/tags/v1.0",
        ResponseTemplate::new(200).set_body_json(release),
    )
    .await;

    let found = provider(Flavor::Gitea, &server)
        .release_ops()
        .unwrap()
        .fetch_release_by_tag("org/repo", "v1.0")
        .await
        .unwrap();

    assert_eq!(found["assets"][0]["name"], "tool.tar.gz");
}
