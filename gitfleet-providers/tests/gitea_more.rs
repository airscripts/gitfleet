//! The parts of Forgejo and Gitea that are not about code: actions, access, and rules. The answers
//! are those of Forgejo 17.0.5 and Gitea 28.5.0, without the fields that nothing reads.

use gitfleet_core::errors::GitfleetError;
use gitfleet_core::provider::{GitProvider, ProviderCapability};
use gitfleet_providers::gitea::{Flavor, GiteaProvider};
use serde_json::{Value, json};
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const TOKEN: &str = "testtoken";
const BOTH: [Flavor; 2] = [Flavor::Forgejo, Flavor::Gitea];
const REPO: &str = "/api/v1/repos/org/repo";

fn provider(flavor: Flavor, server: &MockServer) -> GiteaProvider {
    GiteaProvider::with_server_url(flavor, &server.uri(), Some(TOKEN.to_string()))
}

fn mock(verb: &str, endpoint: &str) -> wiremock::MockBuilder {
    Mock::given(method(verb))
        .and(path(endpoint))
        .and(header("authorization", "token testtoken"))
}

async fn answer(server: &MockServer, verb: &str, endpoint: &str, response: ResponseTemplate) {
    mock(verb, endpoint)
        .respond_with(response)
        .mount(server)
        .await;
}

fn ok(body: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

fn done() -> ResponseTemplate {
    ResponseTemplate::new(204)
}

fn missing() -> ResponseTemplate {
    ResponseTemplate::new(404).set_body_json(json!({ "message": "not found" }))
}

fn is_unsupported<T>(result: Result<T, GitfleetError>) -> bool {
    matches!(result, Err(GitfleetError::UnsupportedCapability(_)))
}

async fn requests(server: &MockServer) -> Vec<Request> {
    server.received_requests().await.unwrap()
}

/// The verbs of the requests that change something.
async fn changes(server: &MockServer) -> Vec<String> {
    requests(server)
        .await
        .iter()
        .map(|request| request.method.to_string())
        .filter(|verb| verb != "GET")
        .collect()
}

#[test]
fn the_capabilities_are_those_with_an_api() {
    let provider = GiteaProvider::new(Flavor::Gitea);

    for capability in [
        ProviderCapability::Pipelines,
        ProviderCapability::Secrets,
        ProviderCapability::Registry,
        ProviderCapability::TagProtection,
    ] {
        assert!(provider.capabilities().contains(&capability));
    }

    for capability in [
        ProviderCapability::Environments,
        ProviderCapability::Deployments,
        ProviderCapability::Snippets,
    ] {
        assert!(!provider.capabilities().contains(&capability));
    }

    assert!(provider.environment_ops().is_none());
    assert!(provider.deploy_ops().is_none());
    assert!(provider.snippet_ops().is_none());
}

fn forgejo_run(id: u64, status: &str) -> Value {
    json!({
        "id": id,
        "title": "ci",
        "workflow_id": "ci.yml",
        "prettyref": "main",
        "commit_sha": "79ba3e2",
        "event": "push",
        "event_payload": "{}",
        "status": status
    })
}

#[tokio::test]
async fn the_runs_of_forgejo_get_the_common_names() {
    for (status, expected, conclusion) in [
        ("success", "completed", json!("success")),
        ("failure", "completed", json!("failure")),
        ("cancelled", "completed", json!("cancelled")),
        ("running", "in_progress", Value::Null),
        ("waiting", "queued", Value::Null),
    ] {
        let server = MockServer::start().await;

        answer(
            &server,
            "GET",
            &format!("{REPO}/actions/runs/7"),
            ok(forgejo_run(7, status)),
        )
        .await;

        let provider = provider(Flavor::Forgejo, &server);
        let run = provider
            .pipeline_ops()
            .unwrap()
            .get_run("org/repo", 7)
            .await
            .unwrap();

        assert_eq!(run["status"], expected);
        assert_eq!(run["conclusion"], conclusion);
        assert_eq!(run["name"], "ci");
        assert_eq!(run["head_branch"], "main");
        assert_eq!(run["head_sha"], "79ba3e2");
        assert!(run.get("event_payload").is_none());
    }
}

#[tokio::test]
async fn the_runs_of_gitea_keep_their_status() {
    let server = MockServer::start().await;
    let run = json!({
        "id": 1,
        "display_title": "ci",
        "path": "ci.yml@refs/heads/main",
        "status": "completed",
        "conclusion": "cancelled",
        "head_branch": "main"
    });

    mock("GET", &format!("{REPO}/actions/runs"))
        .and(query_param("status", "completed"))
        .and(query_param("page", "1"))
        .respond_with(
            ok(json!({ "workflow_runs": [run], "total_count": 1 }))
                .insert_header("x-total-count", "1"),
        )
        .mount(&server)
        .await;

    let runs = provider(Flavor::Gitea, &server)
        .pipeline_ops()
        .unwrap()
        .list_runs("org/repo", "status=completed", 10, None)
        .await
        .unwrap();

    assert_eq!(runs["total_count"], 1);
    assert_eq!(runs["workflow_runs"][0]["name"], "ci");
    assert_eq!(runs["workflow_runs"][0]["status"], "completed");
    assert_eq!(runs["workflow_runs"][0]["conclusion"], "cancelled");
}

/// Forgejo has the total of its runs only inside the answer.
#[tokio::test]
async fn a_total_inside_the_answer_leads_to_the_next_page() {
    let server = MockServer::start().await;

    mock("GET", &format!("{REPO}/actions/runs"))
        .respond_with(|request: &Request| {
            let page = request
                .url
                .query_pairs()
                .find(|(name, _)| name == "page")
                .map(|(_, value)| value.parse::<u64>().unwrap())
                .unwrap();

            // This server allows only ten entries for a page.
            let first = (page - 1) * 10;
            let runs: Vec<_> = (first..(first + 10).min(24))
                .map(|id| forgejo_run(id, "success"))
                .collect();

            ok(json!({ "workflow_runs": runs, "total_count": 24 }))
        })
        .mount(&server)
        .await;

    let provider = provider(Flavor::Forgejo, &server);
    let runs = provider
        .pipeline_ops()
        .unwrap()
        .list_runs("org/repo", "", 24, None)
        .await
        .unwrap();

    assert_eq!(runs["total_count"], 24);
    assert_eq!(runs["workflow_runs"].as_array().unwrap().len(), 24);
}

#[tokio::test]
async fn only_gitea_lists_workflows_and_all_at_once() {
    let server = MockServer::start().await;
    let workflows: Vec<_> = (1..=5)
        .map(|number| json!({ "id": format!("{number}.yml"), "name": "CI" }))
        .collect();

    answer(
        &server,
        "GET",
        &format!("{REPO}/actions/workflows"),
        ok(json!({ "workflows": workflows, "total_count": 5 })),
    )
    .await;

    let gitea = provider(Flavor::Gitea, &server);
    let found = gitea
        .pipeline_ops()
        .unwrap()
        .list_workflows("org/repo", 2, Some(3))
        .await
        .unwrap();

    assert_eq!(found["total_count"], 5);
    assert_eq!(found["workflows"], json!([{ "id": "5.yml", "name": "CI" }]));

    let before = requests(&server).await.len();
    let forgejo = provider(Flavor::Forgejo, &server);
    let ops = forgejo.pipeline_ops().unwrap();

    assert!(is_unsupported(
        ops.list_workflows("org/repo", 2, None).await
    ));
    assert!(is_unsupported(ops.get_workflow("org/repo", "1.yml").await));
    assert_eq!(requests(&server).await.len(), before);
}

#[tokio::test]
async fn a_workflow_is_started_by_its_file() {
    for flavor in BOTH {
        let server = MockServer::start().await;

        mock(
            "POST",
            &format!("{REPO}/actions/workflows/ci.yml/dispatches"),
        )
        .and(body_json(json!({ "ref": "main" })))
        .respond_with(done())
        .expect(1)
        .mount(&server)
        .await;

        let provider = provider(flavor, &server);
        let ops = provider.pipeline_ops().unwrap();

        ops.dispatch_pipeline("org/repo", Some("ci.yml"), "main", None)
            .await
            .unwrap();

        let unnamed = ops.dispatch_pipeline("org/repo", None, "main", None).await;

        assert!(matches!(unnamed, Err(GitfleetError::Unprocessable(_))));
    }
}

#[tokio::test]
async fn a_secret_is_sent_as_it_is_and_keeps_its_description() {
    for (flavor, body) in [
        (Flavor::Forgejo, json!({ "data": "hunter2hunter2" })),
        (
            Flavor::Gitea,
            json!({ "data": "hunter2hunter2", "description": "For the registry" }),
        ),
    ] {
        let server = MockServer::start().await;

        answer(
            &server,
            "GET",
            &format!("{REPO}/actions/secrets"),
            ok(json!([
                { "name": "OTHER", "description": "No", "created_at": "2026-12-24T06:44:32Z" },
                { "name": "API_KEY", "description": "For the registry", "created_at": "" }
            ])),
        )
        .await;

        mock("PUT", &format!("{REPO}/actions/secrets/api_key"))
            .and(body_json(body))
            .respond_with(done())
            .expect(1)
            .mount(&server)
            .await;

        let provider = provider(flavor, &server);
        let ops = provider.secret_ops().unwrap();

        ops.store_repo_secret("org", "repo", "api_key", "hunter2hunter2")
            .await
            .unwrap();

        let secrets = ops.list_repo_secrets("org", "repo").await.unwrap();

        assert_eq!(secrets.total_count, 2);
        assert_eq!(secrets.secrets[1].name, "API_KEY");

        assert!(is_unsupported(ops.get_repo_public_key("org", "repo").await));
        assert!(is_unsupported(
            ops.set_repo_secret("org", "repo", "a", "b", "c").await
        ));
    }
}

#[tokio::test]
async fn no_error_repeats_a_secret() {
    let value = "line-one-of-a-key\nline-two-of-a-key";
    let echo = json!({ "message": format!("cannot store {value} for testtoken, bad name") });

    for flavor in BOTH {
        let server = MockServer::start().await;

        answer(
            &server,
            "GET",
            &format!("{REPO}/actions/secrets"),
            ok(json!([])),
        )
        .await;

        for (verb, endpoint) in [
            ("PUT", "actions/secrets/KEY"),
            ("POST", "actions/variables/KEY"),
            ("POST", "hooks"),
        ] {
            answer(
                &server,
                verb,
                &format!("{REPO}/{endpoint}"),
                ResponseTemplate::new(400).set_body_json(&echo),
            )
            .await;
        }

        let provider = provider(flavor, &server);
        let hook = json!({
            "config": { "url": "https://example.com", "secret": value },
            "events": [],
            "active": true
        });

        let errors = [
            provider
                .secret_ops()
                .unwrap()
                .store_repo_secret("org", "repo", "KEY", value)
                .await
                .unwrap_err(),
            provider
                .variable_ops()
                .unwrap()
                .set_repo_variable("org", "repo", "KEY", value)
                .await
                .unwrap_err(),
            provider
                .webhook_ops()
                .unwrap()
                .create_webhook("org/repo", hook)
                .await
                .unwrap_err(),
        ];

        for error in errors {
            let text = format!("{error} {error:?}");

            assert!(text.contains("bad name"), "{text}");
            assert!(!text.contains("of-a-key"), "{text}");
            assert!(!text.contains(TOKEN), "{text}");
        }
    }
}

#[tokio::test]
async fn a_variable_is_created_or_changed() {
    for flavor in BOTH {
        let server = MockServer::start().await;
        let known = json!({ "name": "MODE", "data": "old", "description": "How it runs" });

        answer(
            &server,
            "GET",
            &format!("{REPO}/actions/variables/MODE"),
            ok(known.clone()),
        )
        .await;
        answer(
            &server,
            "GET",
            &format!("{REPO}/actions/variables/NEW"),
            missing(),
        )
        .await;
        answer(
            &server,
            "GET",
            &format!("{REPO}/actions/variables"),
            ok(json!([known])),
        )
        .await;

        mock("PUT", &format!("{REPO}/actions/variables/MODE"))
            .and(body_json(
                json!({ "value": "fast", "description": "How it runs" }),
            ))
            .respond_with(done())
            .expect(1)
            .mount(&server)
            .await;
        mock("POST", &format!("{REPO}/actions/variables/NEW"))
            .and(body_json(json!({ "value": "fast" })))
            .respond_with(ResponseTemplate::new(201))
            .expect(1)
            .mount(&server)
            .await;

        let provider = provider(flavor, &server);
        let ops = provider.variable_ops().unwrap();

        for name in ["MODE", "NEW"] {
            ops.set_repo_variable("org", "repo", name, "fast")
                .await
                .unwrap();
        }

        let variables = ops.list_repo_variables("org", "repo").await.unwrap();

        assert_eq!(variables.variables[0].name, "MODE");
        assert_eq!(variables.variables[0].value, None);
    }
}

fn hook(id: u64, kind: &str, events: &[&str]) -> Value {
    json!({
        "id": id,
        "type": kind,
        "config": { "url": "https://example.com/hook", "content_type": "json" },
        "events": events,
        "authorization_header": "Bearer hidden",
        "active": true,
        "created_at": "2026-12-24T06:44:50Z",
        "updated_at": "2026-12-24T06:44:50Z"
    })
}

fn hook_input(events: &[&str]) -> Value {
    json!({
        "name": "web",
        "config": { "url": "https://example.com/hook", "content_type": "json", "secret": "s" },
        "events": events,
        "active": true
    })
}

#[tokio::test]
async fn a_webhook_is_of_the_kind_of_its_server() {
    for flavor in BOTH {
        let server = MockServer::start().await;
        let kind = flavor.id().name();

        mock("POST", &format!("{REPO}/hooks"))
            .and(body_json(json!({
                "type": kind,
                "config": {
                    "url": "https://example.com/hook",
                    "content_type": "json",
                    "secret": "s"
                },
                "events": ["push", "issues_only"],
                "active": true
            })))
            .respond_with(ResponseTemplate::new(201).set_body_json(hook(
                4,
                kind,
                &["push", "issues"],
            )))
            .expect(1)
            .mount(&server)
            .await;

        let provider = provider(flavor, &server);
        let created = provider
            .webhook_ops()
            .unwrap()
            .create_webhook("org/repo", hook_input(&["push", "issues_only"]))
            .await
            .unwrap();

        assert_eq!(created.id, 4);
        assert_eq!(created.name, kind);
        assert_eq!(created.url, "https://example.com/hook");
        assert!(!format!("{created:?}").contains("hidden"));
    }
}

#[tokio::test]
async fn a_webhook_for_an_unknown_event_is_taken_back() {
    let server = MockServer::start().await;

    answer(
        &server,
        "POST",
        &format!("{REPO}/hooks"),
        ResponseTemplate::new(201).set_body_json(hook(4, "gitea", &["push"])),
    )
    .await;
    answer(&server, "DELETE", &format!("{REPO}/hooks/4"), done()).await;

    let error = provider(Flavor::Gitea, &server)
        .webhook_ops()
        .unwrap()
        .create_webhook("org/repo", hook_input(&["push", "deployment"]))
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("deployment"), "{error}");
    assert!(!error.contains("push"), "{error}");
    assert_eq!(changes(&server).await, ["POST", "DELETE"]);
}

#[tokio::test]
async fn a_webhook_that_cannot_be_taken_back_is_named() {
    let server = MockServer::start().await;

    answer(
        &server,
        "POST",
        &format!("{REPO}/hooks"),
        ResponseTemplate::new(201).set_body_json(hook(4, "gitea", &["push"])),
    )
    .await;
    answer(
        &server,
        "DELETE",
        &format!("{REPO}/hooks/4"),
        ResponseTemplate::new(403),
    )
    .await;

    let error = provider(Flavor::Gitea, &server)
        .webhook_ops()
        .unwrap()
        .create_webhook("org/repo", hook_input(&["deployment"]))
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("deployment"), "{error}");
    assert!(error.contains("403"), "{error}");
    assert!(
        error.contains("gitfleet webhook delete 4 --repo org/repo"),
        "{error}"
    );
}

#[tokio::test]
async fn the_case_of_a_webhook_event_does_not_matter() {
    let server = MockServer::start().await;

    answer(
        &server,
        "POST",
        &format!("{REPO}/hooks"),
        ResponseTemplate::new(201).set_body_json(hook(4, "gitea", &["push", "issues"])),
    )
    .await;

    provider(Flavor::Gitea, &server)
        .webhook_ops()
        .unwrap()
        .create_webhook("org/repo", hook_input(&["Push", "Issues_Only"]))
        .await
        .unwrap();
}

fn branch(name: &str, rule: &str) -> ResponseTemplate {
    ok(json!({
        "name": name,
        "protected": !rule.is_empty(),
        "effective_branch_protection_name": rule
    }))
}

#[tokio::test]
async fn a_new_branch_rule_holds_for_administrators() {
    for (flavor, field) in [
        (Flavor::Forgejo, "apply_to_admins"),
        (Flavor::Gitea, "block_admin_merge_override"),
    ] {
        for (rule, others, has_note) in [
            ("main", json!([{ "rule_name": "other" }]), false),
            ("release/*", json!([]), false),
            ("release/1*", json!([{ "rule_name": "release/*" }]), true),
        ] {
            let server = MockServer::start().await;

            answer(
                &server,
                "GET",
                &format!("{REPO}/branch_protections"),
                ok(others),
            )
            .await;

            // A pattern has no branch to look up.
            answer(
                &server,
                "GET",
                &format!("{REPO}/branches/main"),
                branch("main", ""),
            )
            .await;

            let mut body = json!({ "rule_name": rule });
            body[field] = true.into();

            mock("POST", &format!("{REPO}/branch_protections"))
                .and(body_json(&body))
                .respond_with(ResponseTemplate::new(201).set_body_json(&body))
                .expect(1)
                .mount(&server)
                .await;

            let created = provider(flavor, &server)
                .policy_ops()
                .unwrap()
                .protect_branch("org/repo", rule, json!({ "enforce_admins": true }))
                .await
                .unwrap();

            assert!(created.get("changed").is_none());
            assert_eq!(created.get("note").is_some(), has_note, "{rule}");
        }
    }
}

/// A rule of its own would take the approvals away that the rule in effect asks for.
#[tokio::test]
async fn a_branch_that_a_rule_covers_is_left_alone() {
    for flavor in BOTH {
        for (name, rule) in [
            ("main", "main"),
            ("release/1", "release/*"),
            ("Main", "main"),
            ("release/*", "release/*"),
        ] {
            let server = MockServer::start().await;
            let settings = json!({ "rule_name": rule, "required_approvals": 2 });

            answer(
                &server,
                "GET",
                &format!("{REPO}/branches/{}", name.replace('/', "%2F")),
                branch(name, rule),
            )
            .await;
            answer(
                &server,
                "GET",
                &format!(
                    "{REPO}/branch_protections/{}",
                    rule.replace('/', "%2F").replace('*', "%2A")
                ),
                ok(settings),
            )
            .await;

            let found = provider(flavor, &server)
                .policy_ops()
                .unwrap()
                .protect_branch("org/repo", name, json!({ "enforce_admins": true }))
                .await
                .unwrap();

            assert_eq!(
                found,
                json!({ "rule_name": rule, "required_approvals": 2, "changed": false })
            );
            assert!(changes(&server).await.is_empty(), "{name}");
        }
    }
}

#[tokio::test]
async fn a_branch_that_cannot_be_checked_gets_no_rule() {
    let server = MockServer::start().await;

    for (name, response) in [
        // Some databases ignore case.
        ("MAIN", branch("main", "")),
        ("hidden", ok(json!({ "name": "hidden", "protected": true }))),
    ] {
        answer(&server, "GET", &format!("{REPO}/branches/{name}"), response).await;
    }

    let provider = provider(Flavor::Gitea, &server);
    let ops = provider.policy_ops().unwrap();

    for (name, reason) in [
        ("mian", "a pattern such as 'mian*'"),
        ("MAIN", "'MAIN' was not found"),
        ("hidden", "may not see"),
    ] {
        let error = ops
            .protect_branch("org/repo", name, json!({ "enforce_admins": true }))
            .await
            .unwrap_err()
            .to_string();

        assert!(error.contains(reason), "{error}");
    }

    assert!(changes(&server).await.is_empty());
}

#[tokio::test]
async fn a_branch_is_covered_by_the_rule_for_its_pattern() {
    let server = MockServer::start().await;

    // The path of a request keeps what is encoded in it.
    for (endpoint, response) in [
        ("branch_protections/release%2F1", missing()),
        ("branches/release%2F1", branch("release/1", "release/*")),
        (
            "branch_protections/release%2F%2A",
            ok(json!({ "rule_name": "release/*" })),
        ),
        ("branch_protections/free", missing()),
        ("branches/free", branch("free", "")),
    ] {
        answer(&server, "GET", &format!("{REPO}/{endpoint}"), response).await;
    }

    let provider = provider(Flavor::Gitea, &server);
    let ops = provider.policy_ops().unwrap();

    let rule = ops
        .get_branch_protection("org/repo", "release/1")
        .await
        .unwrap();
    let free = ops.get_branch_protection("org/repo", "free").await;

    assert_eq!(rule["rule_name"], "release/*");
    assert!(matches!(free, Err(GitfleetError::NotFound(_))));
}

#[tokio::test]
async fn a_tag_rule_allows_the_person_who_makes_it() {
    for flavor in BOTH {
        let server = MockServer::start().await;
        let rule = json!({
            "id": 3,
            "name_pattern": "v*",
            "whitelist_usernames": ["dev"],
            "created_at": "2026-12-24T06:46:33Z"
        });

        answer(
            &server,
            "GET",
            "/api/v1/user",
            ok(json!({ "id": 1, "login": "dev" })),
        )
        .await;
        answer(
            &server,
            "GET",
            &format!("{REPO}/tag_protections"),
            ok(json!([rule])),
        )
        .await;
        answer(
            &server,
            "DELETE",
            &format!("{REPO}/tag_protections/3"),
            done(),
        )
        .await;

        mock("POST", &format!("{REPO}/tag_protections"))
            .and(body_json(
                json!({ "name_pattern": "v*", "whitelist_usernames": ["dev"] }),
            ))
            .respond_with(ResponseTemplate::new(201).set_body_json(&rule))
            .expect(1)
            .mount(&server)
            .await;

        let provider = provider(flavor, &server);
        let ops = provider.policy_ops().unwrap();

        let created = ops.create_tag_protection("org/repo", "v*").await.unwrap();
        let listed = ops.list_tag_protection("org/repo").await.unwrap();

        assert_eq!(created.identifier, "3");
        assert_eq!(listed[0].pattern, "v*");

        ops.delete_tag_protection("org/repo", "3").await.unwrap();

        let by_pattern = ops.delete_tag_protection("org/repo", "v*").await;

        assert!(matches!(by_pattern, Err(GitfleetError::Unprocessable(_))));
    }
}

#[tokio::test]
async fn members_and_teams_of_an_organization() {
    for flavor in BOTH {
        let server = MockServer::start().await;
        let teams = json!([{ "id": 1, "name": "Owners" }, { "id": 5, "name": "Web-Devs" }]);

        for (endpoint, response) in [
            ("orgs/acme/teams", ok(teams)),
            (
                "orgs/acme/members",
                ok(json!([{ "id": 1, "login": "dev" }])),
            ),
            ("teams/5/members", ok(json!([{ "id": 2, "login": "ann" }]))),
            ("orgs/acme/members/ann", done()),
            ("orgs/acme/members/eve", missing()),
        ] {
            answer(&server, "GET", &format!("/api/v1/{endpoint}"), response).await;
        }

        let new = json!({ "id": 6, "name": "docs", "permission": "read" });

        answer(
            &server,
            "POST",
            "/api/v1/orgs/acme/teams",
            ResponseTemplate::new(201).set_body_json(new),
        )
        .await;
        answer(&server, "DELETE", "/api/v1/orgs/acme/members/ann", done()).await;

        let provider = provider(flavor, &server);
        let ops = provider.access_ops().unwrap();

        assert_eq!(
            ops.list_org_members("acme").await.unwrap(),
            json!([{ "id": 1, "login": "dev", "type": "User" }])
        );
        assert_eq!(ops.list_teams("acme").await.unwrap()[1]["slug"], "Web-Devs");
        assert_eq!(
            ops.list_team_members("acme", "web-devs").await.unwrap()[0]["login"],
            "ann"
        );
        assert!(matches!(
            ops.list_team_members("acme", "none").await,
            Err(GitfleetError::NotFound(_))
        ));

        assert_eq!(
            ops.create_team("acme", "docs").await.unwrap()["slug"],
            "docs"
        );

        ops.remove_org_member("acme", "ann").await.unwrap();

        // The server would answer that it removed her.
        assert!(matches!(
            ops.remove_org_member("acme", "eve").await,
            Err(GitfleetError::NotFound(_))
        ));
        assert!(is_unsupported(
            ops.invite_org_member("acme", "eve", "member").await
        ));

        assert_eq!(changes(&server).await, ["POST", "DELETE"]);
    }
}

#[tokio::test]
async fn a_refusal_says_what_was_wrong() {
    for flavor in BOTH {
        let server = MockServer::start().await;

        answer(
            &server,
            "POST",
            "/api/v1/orgs/acme/teams",
            ResponseTemplate::new(422)
                .set_body_json(json!({ "message": "[Name]: AlphaDashDot testtoken" })),
        )
        .await;

        let error = provider(flavor, &server)
            .access_ops()
            .unwrap()
            .create_team("acme", "Two Words")
            .await
            .unwrap_err();

        assert!(matches!(error, GitfleetError::Unprocessable(_)));
        assert!(error.to_string().contains("AlphaDashDot"), "{error}");
        assert!(!error.to_string().contains(TOKEN), "{error}");
    }
}

#[tokio::test]
async fn a_collaborator_gets_a_permission_that_the_server_knows() {
    let server = MockServer::start().await;

    mock("PUT", &format!("{REPO}/collaborators/ann"))
        .and(body_json(json!({ "permission": "write" })))
        .respond_with(done())
        .expect(1)
        .mount(&server)
        .await;

    let provider = provider(Flavor::Forgejo, &server);
    let ops = provider.access_ops().unwrap();

    ops.invite_collaborator("org", "repo", "ann", "push")
        .await
        .unwrap();

    let unknown = ops.invite_collaborator("org", "repo", "ann", "owner").await;

    assert!(matches!(unknown, Err(GitfleetError::Unprocessable(_))));
}

fn page(title: &str, sub_url: &str) -> Value {
    json!({ "title": title, "sub_url": sub_url, "content_base64": "aGVsbG8gd2lraQ==" })
}

#[tokio::test]
async fn an_edited_wiki_page_keeps_its_title() {
    for flavor in BOTH {
        let server = MockServer::start().await;

        answer(
            &server,
            "GET",
            &format!("{REPO}/wiki/pages"),
            ok(json!([page("Two Words", "Two-Words")])),
        )
        .await;
        answer(
            &server,
            "GET",
            &format!("{REPO}/wiki/page/Two-Words"),
            ok(page("Two Words", "Two-Words")),
        )
        .await;

        mock("PATCH", &format!("{REPO}/wiki/page/Two-Words"))
            .and(body_json(
                json!({ "title": "Two Words", "content_base64": "aGVsbG8gd2lraQ==" }),
            ))
            .respond_with(ok(page("Two Words", "Two-Words")))
            .expect(1)
            .mount(&server)
            .await;

        let provider = provider(flavor, &server);
        let updated = provider
            .wiki_ops()
            .unwrap()
            .update_wiki_page("org/repo", "Two Words", "hello wiki")
            .await
            .unwrap();

        assert_eq!(updated.content, "hello wiki");
        assert_eq!(updated.page.path, "Two-Words");
    }
}

/// The servers answer for `a b` when they are asked for `a-b`.
#[tokio::test]
async fn a_similar_wiki_page_is_not_touched() {
    for flavor in BOTH {
        let server = MockServer::start().await;

        answer(
            &server,
            "GET",
            &format!("{REPO}/wiki/pages"),
            ok(json!([
                page("a b", "a-b"),
                page("a-b", "a-b.-"),
                page("twice", "twice"),
                page("twice", "twice.-")
            ])),
        )
        .await;

        for (title, path) in [("a b", "a-b"), ("a-b", "a-b.-")] {
            answer(
                &server,
                "GET",
                &format!("{REPO}/wiki/page/{path}"),
                ok(page(title, path)),
            )
            .await;
        }

        mock("DELETE", &format!("{REPO}/wiki/page/a-b.-"))
            .respond_with(done())
            .expect(1)
            .mount(&server)
            .await;
        mock("PATCH", &format!("{REPO}/wiki/page/a-b.-"))
            .and(body_json(
                json!({ "title": "a-b", "content_base64": "bmV3" }),
            ))
            .respond_with(ok(page("a-b", "a-b.-")))
            .expect(1)
            .mount(&server)
            .await;

        let provider = provider(flavor, &server);
        let ops = provider.wiki_ops().unwrap();

        ops.update_wiki_page("org/repo", "a-b", "new")
            .await
            .unwrap();
        ops.delete_wiki_page("org/repo", "a-b").await.unwrap();

        let viewed = ops.get_wiki_page("org/repo", "a b").await.unwrap();

        assert_eq!(viewed.page.path, "a-b");

        let ambiguous = ops
            .delete_wiki_page("org/repo", "twice")
            .await
            .unwrap_err()
            .to_string();

        assert!(ambiguous.contains("twice, twice.-"), "{ambiguous}");
        assert_eq!(changes(&server).await, ["PATCH", "DELETE"]);
    }
}

/// As when `wiki delete a-b` runs again after it deleted the page `a-b`.
#[tokio::test]
async fn a_change_does_not_reach_another_wiki_page_through_its_path() {
    let server = MockServer::start().await;

    answer(
        &server,
        "GET",
        &format!("{REPO}/wiki/pages"),
        ok(json!([
            page("a b", "a-b"),
            page("twice", "first"),
            page("twice", "second")
        ])),
    )
    .await;
    answer(
        &server,
        "GET",
        &format!("{REPO}/wiki/page/second"),
        ok(page("twice", "second")),
    )
    .await;
    answer(
        &server,
        "DELETE",
        &format!("{REPO}/wiki/page/second"),
        done(),
    )
    .await;

    let provider = provider(Flavor::Gitea, &server);
    let ops = provider.wiki_ops().unwrap();

    for error in [
        ops.delete_wiki_page("org/repo", "a-b").await.unwrap_err(),
        ops.update_wiki_page("org/repo", "a-b", "new")
            .await
            .unwrap_err(),
    ] {
        assert!(error.to_string().contains("the wiki page 'a b'"), "{error}");
    }

    assert!(changes(&server).await.is_empty());

    // Only the path tells these two apart.
    ops.delete_wiki_page("org/repo", "second").await.unwrap();

    assert_eq!(changes(&server).await, ["DELETE"]);
}

#[tokio::test]
async fn a_wiki_page_that_does_not_exist_is_not_created_by_an_edit() {
    let server = MockServer::start().await;

    answer(
        &server,
        "GET",
        &format!("{REPO}/wiki/pages"),
        ok(json!([page("Home", "Home")])),
    )
    .await;

    let provider = provider(Flavor::Forgejo, &server);
    let ops = provider.wiki_ops().unwrap();

    assert!(matches!(
        ops.update_wiki_page("org/repo", "Hme", "text").await,
        Err(GitfleetError::NotFound(_))
    ));
    assert!(matches!(
        ops.delete_wiki_page("org/repo", "Hme").await,
        Err(GitfleetError::NotFound(_))
    ));
    assert!(changes(&server).await.is_empty());
}

#[tokio::test]
async fn a_wiki_page_is_found_by_the_path_in_the_list() {
    let server = MockServer::start().await;
    let special = page("Guides/How To-Do?", "Guides%2FHow+To-Do%3F.-");

    answer(
        &server,
        "GET",
        &format!("{REPO}/wiki/pages"),
        ok(json!([special, page("Trap", "../../../user/keys")])),
    )
    .await;
    answer(
        &server,
        "GET",
        &format!("{REPO}/wiki/page/Guides%2FHow+To-Do%3F.-"),
        ok(special.clone()),
    )
    .await;
    answer(
        &server,
        "DELETE",
        &format!("{REPO}/wiki/page/Guides%2FHow+To-Do%3F.-"),
        done(),
    )
    .await;

    let provider = provider(Flavor::Gitea, &server);
    let ops = provider.wiki_ops().unwrap();

    let viewed = ops
        .get_wiki_page("org/repo", "Guides%2FHow+To-Do%3F.-")
        .await
        .unwrap();

    assert_eq!(viewed.page.title, "Guides/How To-Do?");

    ops.delete_wiki_page("org/repo", "Guides/How To-Do?")
        .await
        .unwrap();

    let trap = ops.delete_wiki_page("org/repo", "Trap").await.unwrap_err();

    assert!(trap.to_string().contains("cannot be used"), "{trap}");
    assert_eq!(changes(&server).await, ["DELETE"]);
}

#[tokio::test]
async fn a_wiki_without_pages_is_empty() {
    let server = MockServer::start().await;

    answer(&server, "GET", REPO, ok(json!({ "id": 1 }))).await;

    let provider = provider(Flavor::Forgejo, &server);
    let ops = provider.wiki_ops().unwrap();

    assert!(ops.list_wiki_pages("org/repo").await.unwrap().is_empty());
    assert!(matches!(
        ops.list_wiki_pages("org/none").await,
        Err(GitfleetError::NotFound(_))
    ));
}

#[tokio::test]
async fn a_package_is_shown_with_all_its_versions() {
    for flavor in BOTH {
        let server = MockServer::start().await;
        let package = |id: u64, name: &str, version: &str| {
            json!({
                "id": id,
                "owner": { "login": "org" },
                "repository": null,
                "type": "generic",
                "name": name,
                "version": version,
                "html_url": "https://git.example.com/p",
                "created_at": "2026-12-24T06:44:53Z"
            })
        };

        mock("GET", "/api/v1/packages/org")
            .and(query_param("type", "generic"))
            .respond_with(ok(json!([
                package(1, "tool", "1.0"),
                package(3, "tool-extra", "9.0"),
                package(2, "tool", "1.1")
            ])))
            .mount(&server)
            .await;

        let provider = provider(flavor, &server);
        let ops = provider.registry_ops().unwrap();

        let found = ops.get_package("org", "generic", "tool").await.unwrap();

        assert_eq!(found["version"], "1.1");
        assert_eq!(found["versions"], json!(["1.1", "1.0"]));
        assert_eq!(found["package_type"], "generic");

        assert!(matches!(
            ops.get_package("org", "generic", "too").await,
            Err(GitfleetError::NotFound(_))
        ));

        let listed = ops
            .list_packages("org", Some("generic"), 2, None)
            .await
            .unwrap();

        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].owner, "org");
        assert_eq!(listed[0].package_type, "generic");
    }
}

#[tokio::test]
async fn notifications_are_listed_and_marked() {
    for flavor in BOTH {
        let server = MockServer::start().await;
        let thread = json!({
            "id": 1,
            "repository": { "full_name": "org/repo" },
            "subject": { "title": "Hello", "type": "Issue" },
            "unread": true,
            "updated_at": "2026-12-24T06:50:00Z"
        });

        mock("GET", "/api/v1/notifications")
            .and(query_param("all", "false"))
            .respond_with(ok(json!([thread])))
            .mount(&server)
            .await;
        mock("GET", &format!("{REPO}/notifications"))
            .and(query_param("all", "true"))
            .respond_with(ok(json!([])))
            .mount(&server)
            .await;
        mock("PUT", "/api/v1/notifications")
            .and(query_param("to-status", "read"))
            .respond_with(ResponseTemplate::new(205))
            .expect(1)
            .mount(&server)
            .await;

        let provider = provider(flavor, &server);
        let ops = provider.notification_ops().unwrap();

        let unread = ops.list_notifications(false, false, None).await.unwrap();

        assert_eq!(unread[0].subject_title, "Hello");
        assert_eq!(unread[0].subject_type, "Issue");
        assert_eq!(unread[0].repository, "org/repo");

        assert!(
            ops.list_notifications(true, false, Some("org/repo"))
                .await
                .unwrap()
                .is_empty()
        );
        assert!(is_unsupported(
            ops.list_notifications(false, true, None).await
        ));

        ops.mark_notifications_read().await.unwrap();
    }
}

#[tokio::test]
async fn runners_look_the_same_from_both_servers() {
    let forgejo = json!([
        { "id": 1, "name": "box", "status": "active", "labels": ["docker"] },
        { "id": 2, "name": "old", "status": "offline", "labels": null }
    ]);
    let gitea = json!({
        "runners": [
            { "id": 1, "name": "box", "status": "online", "busy": true, "labels": [{ "name": "docker" }] },
            { "id": 2, "name": "old", "status": "offline", "busy": false, "labels": [] }
        ],
        "total_count": 2
    });

    for (flavor, body) in [(Flavor::Forgejo, forgejo), (Flavor::Gitea, gitea)] {
        let server = MockServer::start().await;

        answer(&server, "GET", &format!("{REPO}/actions/runners"), ok(body)).await;

        let provider = provider(flavor, &server);
        let runners = provider
            .runner_ops()
            .unwrap()
            .list_runners("org/repo")
            .await
            .unwrap();

        assert_eq!(runners.len(), 2);
        assert_eq!(runners[0].status, "online");
        assert_eq!(runners[0].labels, ["docker"]);
        assert!(runners[0].busy);
        assert_eq!(runners[1].status, "offline");
        assert!(!runners[1].busy);
    }
}

#[tokio::test]
async fn templates_and_licenses_are_listed() {
    for flavor in BOTH {
        let server = MockServer::start().await;
        let template = json!({
            "name": "Bug",
            "title": "[b]",
            "about": "A bug",
            "labels": ["bug"],
            "content": "Body",
            "file_name": ".forgejo/ISSUE_TEMPLATE/bug.md"
        });

        for (endpoint, body) in [
            ("repos/org/repo/issue_templates", json!([template])),
            ("repos/org/plain/issue_templates", Value::Null),
            (
                "licenses",
                json!([{ "key": "MIT", "name": "MIT", "url": "" }]),
            ),
            (
                "licenses/MIT",
                json!({ "key": "MIT", "name": "MIT", "body": "MIT License" }),
            ),
            ("repos/org/repo/licenses", json!(["MIT"])),
        ] {
            answer(&server, "GET", &format!("/api/v1/{endpoint}"), ok(body)).await;
        }

        let provider = provider(flavor, &server);
        let templates = provider.template_ops().unwrap();

        let found = templates.list_issue_templates("org/repo").await.unwrap();

        assert_eq!(found[0].filename, "bug.md");
        assert_eq!(found[0].labels.as_deref().unwrap(), ["bug"]);
        assert!(
            templates
                .list_issue_templates("org/plain")
                .await
                .unwrap()
                .is_empty()
        );

        let licenses = provider.license_ops().unwrap();

        assert_eq!(licenses.list_licenses().await.unwrap()[0].spdx_id, "MIT");
        assert_eq!(
            licenses.get_license("MIT").await.unwrap().body,
            "MIT License"
        );

        let of_repository = licenses.repo_license("org/repo").await;

        match flavor {
            Flavor::Forgejo => assert!(is_unsupported(of_repository)),
            Flavor::Gitea => assert_eq!(of_repository.unwrap(), json!(["MIT"])),
        }
    }
}
