use assert_cmd::Command;
use predicates::prelude::*;

fn get_help_output(args: &[&str]) -> String {
    let output = Command::cargo_bin("gitfleet")
        .unwrap()
        .args(args)
        .arg("--help")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    String::from_utf8_lossy(&output).trim_end().to_string()
}

#[test]
fn test_version_flag() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains("gitfleet"));
}

#[test]
fn test_help_flag() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Command every repository as one fleet",
        ));
}

#[test]
fn test_version_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("version")
        .assert()
        .success();
}

#[test]
fn test_alias_executes_expansion() {
    let home = tempfile::tempdir().unwrap();

    Command::cargo_bin("gitfleet")
        .unwrap()
        .env("GITFLEET_HOME", home.path())
        .args(["alias", "set", "v", "version"])
        .assert()
        .success();

    Command::cargo_bin("gitfleet")
        .unwrap()
        .env("GITFLEET_HOME", home.path())
        .arg("v")
        .assert()
        .success()
        .stdout(predicate::str::contains("0.2.1"));
}

#[test]
fn test_alias_cannot_shadow_canonical_command() {
    let home = tempfile::tempdir().unwrap();

    Command::cargo_bin("gitfleet")
        .unwrap()
        .env("GITFLEET_HOME", home.path())
        .args(["alias", "set", "version", "repo list"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "conflicts with a Gitfleet command",
        ));
}

#[test]
fn test_version_subcommand_ignores_malformed_credentials() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join(".config/gitfleet");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("credentials.toml"), "invalid = [toml").unwrap();

    Command::cargo_bin("gitfleet")
        .unwrap()
        .env("GITFLEET_HOME", home.path())
        .arg("version")
        .assert()
        .success();
}

#[test]
fn test_completion_ignores_malformed_credentials() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join(".config/gitfleet");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("credentials.toml"), "invalid = [toml").unwrap();

    Command::cargo_bin("gitfleet")
        .unwrap()
        .env("GITFLEET_HOME", home.path())
        .args(["completion", "generate", "bash"])
        .assert()
        .success();
}

#[test]
fn test_auth_logout_recovers_from_malformed_credentials() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join(".config/gitfleet");
    let credentials = folder.join("credentials.toml");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(&credentials, "invalid = [toml").unwrap();

    Command::cargo_bin("gitfleet")
        .unwrap()
        .env("GITFLEET_HOME", home.path())
        .args(["auth", "logout", "--yes"])
        .assert()
        .success();

    assert!(!credentials.exists());
}

#[test]
fn test_repo_rejects_removed_noop_flags() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .args(["repo", "create", "example", "--template", "source"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("unexpected argument '--template'"));

    Command::cargo_bin("gitfleet")
        .unwrap()
        .args(["repo", "list", "--type", "private"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("unexpected argument '--type'"));

    Command::cargo_bin("gitfleet")
        .unwrap()
        .args(["repo", "fork", "create", "owner/repo", "--org", "legacy"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("unexpected argument '--org'"));
}

#[test]
fn test_repo_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("repo")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("repo"));
}

#[test]
fn test_change_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("change")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("change"));
}

#[test]
fn test_issue_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("issue")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("issue"));
}

#[test]
fn test_auth_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("auth")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("auth"));
}

#[test]
fn test_config_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("config")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("config"));
}

#[test]
fn test_workspace_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("workspace")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("workspace"));
}

#[test]
fn test_repo_list_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("repo")
        .arg("list")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_repo_create_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("repo")
        .arg("create")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_repo_clone_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("repo")
        .arg("clone")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("--all"))
        .stdout(predicate::str::contains("--org"))
        .stdout(predicate::str::contains("--user"))
        .stdout(predicate::str::contains("--ssh"));
}

#[test]
fn test_repo_clone_rejects_repository_with_all() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .args(["repo", "clone", "owner/repo", "--all", "--org", "owner"])
        .assert()
        .failure();
}

#[test]
fn test_repo_clone_all_requires_owner_scope() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .args(["repo", "clone", "--all"])
        .assert()
        .failure();
}

#[test]
fn test_repo_clone_all_rejects_org_and_user() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .args(["repo", "clone", "--all", "--org", "org", "--user", "user"])
        .assert()
        .failure();
}

#[test]
fn test_pipeline_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("pipeline")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_release_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("release")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_label_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("label")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_inbox_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("inbox")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_access_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("access")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_advisory_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("advisory")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_alias_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("alias")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_analytics_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("analytics")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_attestation_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("attestation")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_browse_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("browse")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_code_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("code")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_comment_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("review")
        .arg("comment")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_dependency_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("deps")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_deploy_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("deploy")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_dev_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("dev")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_discussion_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("discussion")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_environment_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("environment")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_fork_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("repo")
        .arg("fork")
        .arg("--help")
        .assert()
        .success();

    Command::cargo_bin("gitfleet")
        .unwrap()
        .args(["repo", "fork", "create", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--owner"));
}

#[test]
fn test_govern_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("govern")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_identity_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("identity")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_license_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("license")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_milestone_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("planning")
        .arg("milestone")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_package_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("registry")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_policy_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("policy")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_project_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("planning")
        .arg("project")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_reaction_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("review")
        .arg("reaction")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_runner_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("runner")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_search_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("search")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_secret_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("secret")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_snippet_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("snippet")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_template_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("template")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_variable_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("variable")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_webhook_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("webhook")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_wiki_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("wiki")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_repo_delete_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("repo")
        .arg("delete")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_repo_star_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("repo")
        .arg("star")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_repo_unstar_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("repo")
        .arg("unstar")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_repo_view_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("repo")
        .arg("view")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_change_list_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("change")
        .arg("list")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_change_view_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("change")
        .arg("view")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_change_create_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("change")
        .arg("create")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_change_merge_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("change")
        .arg("create")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_issue_list_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("issue")
        .arg("list")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_issue_view_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("issue")
        .arg("view")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_issue_create_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("issue")
        .arg("create")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_label_list_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("label")
        .arg("list")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_label_create_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("label")
        .arg("create")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_label_delete_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("label")
        .arg("delete")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_pipeline_list_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("pipeline")
        .arg("list-runs")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_release_list_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("release")
        .arg("list")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_release_create_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("release")
        .arg("create")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_release_view_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("release")
        .arg("view")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_auth_login_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("auth")
        .arg("login")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_auth_status_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("auth")
        .arg("status")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("--capabilities"));
}

#[test]
fn test_paginated_commands_show_page_flag() {
    for args in [
        &["change", "list"][..],
        &["issue", "list"][..],
        &["release", "list"][..],
        &["pipeline", "list-runs"][..],
        &["search", "issues"][..],
        &["code", "search"][..],
    ] {
        Command::cargo_bin("gitfleet")
            .unwrap()
            .args(args)
            .arg("--help")
            .assert()
            .success()
            .stdout(predicate::str::contains("--page"));
    }
}

#[test]
fn test_config_show_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("config")
        .arg("get")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_workspace_init_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("workspace")
        .arg("define")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_json_flag_accepted() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("--json")
        .arg("version")
        .assert()
        .success();
}

#[test]
fn test_debug_flag_accepted() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("--debug")
        .arg("version")
        .assert()
        .success();
}

#[test]
fn test_repo_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("repo")
        .assert()
        .failure();
}

#[test]
fn test_change_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("change")
        .assert()
        .failure();
}

#[test]
fn test_issue_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("issue")
        .assert()
        .failure();
}

#[test]
fn test_label_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("label")
        .assert()
        .failure();
}

#[test]
fn test_pipeline_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("pipeline")
        .assert()
        .failure();
}

#[test]
fn test_release_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("release")
        .assert()
        .failure();
}

#[test]
fn test_auth_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("auth")
        .assert()
        .failure();
}

#[test]
fn test_config_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("config")
        .assert()
        .failure();
}

#[test]
fn test_webhook_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("webhook")
        .assert()
        .failure();
}

#[test]
fn test_inbox_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("inbox")
        .assert()
        .failure();
}

#[test]
fn test_search_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("search")
        .assert()
        .failure();
}

#[test]
fn test_secret_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("secret")
        .assert()
        .failure();
}

#[test]
fn test_variable_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("variable")
        .assert()
        .failure();
}

#[test]
fn test_runner_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("runner")
        .assert()
        .failure();
}

#[test]
fn test_environment_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("environment")
        .assert()
        .failure();
}

#[test]
fn test_deploy_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("deploy")
        .assert()
        .failure();
}

#[test]
fn test_access_org_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("access")
        .arg("org")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_access_team_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("access")
        .arg("team")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_security_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("security")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("List security advisories"));
}

#[test]
fn test_security_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("security")
        .assert()
        .failure();
}

#[test]
fn test_completion_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("completion")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("Generate shell completions"));
}

#[test]
fn test_milestone_list_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("planning")
        .arg("milestone")
        .arg("list")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_milestone_create_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("planning")
        .arg("milestone")
        .arg("create")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_milestone_view_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("planning")
        .arg("milestone")
        .arg("view")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_milestone_delete_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("planning")
        .arg("milestone")
        .arg("delete")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_project_list_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("planning")
        .arg("project")
        .arg("list")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_project_create_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("planning")
        .arg("project")
        .arg("create")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_project_view_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("planning")
        .arg("project")
        .arg("view")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_project_delete_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("planning")
        .arg("project")
        .arg("delete")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_reaction_list_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("review")
        .arg("reaction")
        .arg("list")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_reaction_create_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("review")
        .arg("reaction")
        .arg("create")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_reaction_delete_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("review")
        .arg("reaction")
        .arg("delete")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_comment_list_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("review")
        .arg("comment")
        .arg("list")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_snippet_list_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("snippet")
        .arg("list")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_snippet_view_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("snippet")
        .arg("view")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_snippet_create_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("snippet")
        .arg("create")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_snippet_delete_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("snippet")
        .arg("delete")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_package_list_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("registry")
        .arg("list")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_package_view_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("registry")
        .arg("view")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_dev_list_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("dev")
        .arg("list")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_dev_create_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("dev")
        .arg("create")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_dev_delete_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("dev")
        .arg("delete")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_wiki_view_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("wiki")
        .arg("view")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_wiki_create_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("wiki")
        .arg("create")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_wiki_edit_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("wiki")
        .arg("edit")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_wiki_delete_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("wiki")
        .arg("delete")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_discussion_list_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("discussion")
        .arg("list")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_discussion_view_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("discussion")
        .arg("view")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_discussion_create_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("discussion")
        .arg("create")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_dependency_review_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("deps")
        .arg("review")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_advisory_list_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("advisory")
        .arg("list")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_advisory_view_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("advisory")
        .arg("view")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_access_org_list_members_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("access")
        .arg("org")
        .arg("list-members")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_access_org_remove_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("access")
        .arg("org")
        .arg("remove")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_access_team_create_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("access")
        .arg("team")
        .arg("create")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_access_team_list_members_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("access")
        .arg("team")
        .arg("list-members")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_identity_gpg_add_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("identity")
        .arg("gpg-key")
        .arg("add")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_identity_gpg_delete_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("identity")
        .arg("gpg-key")
        .arg("delete")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_repo_archive_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("repo")
        .arg("archive")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_repo_unarchive_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("repo")
        .arg("unarchive")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_repo_rename_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("repo")
        .arg("rename")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_repo_edit_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("repo")
        .arg("edit")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_auth_setup_git_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("auth")
        .arg("setup-git")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_inbox_mark_read_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("inbox")
        .arg("mark-read")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_milestone_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("planning")
        .arg("milestone")
        .assert()
        .failure();
}

#[test]
fn test_project_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("planning")
        .arg("project")
        .assert()
        .failure();
}

#[test]
fn test_reaction_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("review")
        .arg("reaction")
        .assert()
        .failure();
}

#[test]
fn test_comment_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("review")
        .arg("comment")
        .assert()
        .failure();
}

#[test]
fn test_snippet_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("snippet")
        .assert()
        .failure();
}

#[test]
fn test_package_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("registry")
        .assert()
        .failure();
}

#[test]
fn test_dev_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("dev")
        .assert()
        .failure();
}

#[test]
fn test_wiki_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("wiki")
        .assert()
        .failure();
}

#[test]
fn test_discussion_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("discussion")
        .assert()
        .failure();
}

#[test]
fn test_dependency_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("deps")
        .assert()
        .failure();
}

#[test]
fn test_advisory_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("advisory")
        .assert()
        .failure();
}

#[test]
fn test_attestation_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("attestation")
        .assert()
        .failure();
}

#[test]
fn test_identity_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("identity")
        .assert()
        .failure();
}

#[test]
fn test_analytics_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("analytics")
        .assert()
        .failure();
}

#[test]
fn test_alias_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("alias")
        .assert()
        .failure();
}

#[test]
fn test_browse_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("browse")
        .assert()
        .failure();
}

#[test]
fn test_code_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("code")
        .assert()
        .failure();
}

#[test]
fn test_completion_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("completion")
        .assert()
        .failure();
}

#[test]
fn test_fork_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("repo")
        .arg("fork")
        .assert()
        .failure();
}

#[test]
fn test_govern_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("govern")
        .assert()
        .failure();
}

#[test]
fn test_license_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("license")
        .assert()
        .failure();
}

#[test]
fn test_policy_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("policy")
        .assert()
        .failure();
}

#[test]
fn test_template_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("template")
        .assert()
        .failure();
}

#[test]
fn test_workspace_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("workspace")
        .assert()
        .failure();
}

#[test]
fn test_dry_run_flag_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("--dry-run"));
}

#[test]
fn test_dry_run_flag_accepted() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("--dry-run")
        .arg("version")
        .assert()
        .success();
}

#[test]
fn test_git_credential_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("git-credential")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_yes_flag_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("--yes"));
}

#[test]
fn test_api_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("api")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("raw"));
}

#[test]
fn test_api_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("api")
        .assert()
        .failure();
}

#[test]
fn test_api_get_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("api")
        .arg("get")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_api_post_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("api")
        .arg("post")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_api_delete_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("api")
        .arg("delete")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_site_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("site")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("Pages"));
}

#[test]
fn test_site_requires_subcommand() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("site")
        .assert()
        .failure();
}

#[test]
fn test_site_get_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("site")
        .arg("get")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_site_create_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("site")
        .arg("create")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_site_delete_help() {
    Command::cargo_bin("gitfleet")
        .unwrap()
        .arg("site")
        .arg("delete")
        .arg("--help")
        .assert()
        .success();
}

// ===== Insta snapshot tests for --help output =====

#[test]
fn snapshot_help_main() {
    let output = get_help_output(&[]);

    insta::assert_snapshot!("help_main", output);
}

#[test]
fn snapshot_help_repo() {
    let output = get_help_output(&["repo"]);

    insta::assert_snapshot!("help_repo", output);
}

#[test]
fn snapshot_help_api() {
    let output = get_help_output(&["api"]);

    insta::assert_snapshot!("help_api", output);
}

#[test]
fn snapshot_help_site() {
    let output = get_help_output(&["site"]);

    insta::assert_snapshot!("help_site", output);
}

#[test]
fn snapshot_help_config() {
    let output = get_help_output(&["config"]);

    insta::assert_snapshot!("help_config", output);
}

fn workspace_archive(home: &std::path::Path, profile: Option<&str>) -> serde_json::Value {
    let mut command = Command::cargo_bin("gitfleet").unwrap();

    command
        .env("GITFLEET_HOME", home)
        .env("GITFLEET_CREDENTIAL_STORE", "file")
        .env_remove("GITFLEET_PROFILE")
        .args(["workspace", "archive", "fleet", "--dry-run", "--json"]);

    if let Some(profile) = profile {
        command.env("GITFLEET_PROFILE", profile);
    }

    let output = command.output().unwrap();

    serde_json::from_slice(&output.stdout).unwrap()
}

fn statuses(report: &serde_json::Value) -> Vec<&str> {
    report["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| result["status"].as_str().unwrap())
        .collect()
}

#[test]
fn a_workspace_spans_all_providers_with_one_profile_for_each_server() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join(".config/gitfleet");

    std::fs::create_dir_all(&folder).unwrap();

    let servers = [
        ("github", "github.com"),
        ("gitlab", "gitlab.com"),
        ("forgejo", "codeberg.org"),
        ("gitea", "http://127.0.0.1:3000/git"),
        ("gitea", "git.example.com"),
    ];

    let mut credentials = "active_profile = \"p0\"\n".to_string();

    // The last server has two profiles, and nothing says which of them is meant.
    for (index, (provider, host)) in servers.iter().chain(servers.last()).enumerate() {
        credentials.push_str(&format!(
            "[profiles.p{index}]\nprovider = \"{provider}\"\nhost = \"{host}\"\ntoken = \"secret\"\n"
        ));
    }

    std::fs::write(folder.join("credentials.toml"), credentials).unwrap();

    let mut define = Command::cargo_bin("gitfleet").unwrap();

    define
        .env("GITFLEET_HOME", home.path())
        .env("GITFLEET_CREDENTIAL_STORE", "file")
        .env_remove("GITFLEET_PROFILE")
        .args(["workspace", "define", "--name", "fleet"]);

    for (provider, host) in servers {
        define.args(["--repos", &format!("{provider}@{host}:org/repo")]);
    }

    define.assert().success();

    let report = workspace_archive(home.path(), None);

    assert_eq!(
        statuses(&report),
        [
            "would_archive",
            "would_archive",
            "would_archive",
            "would_archive",
            "skipped"
        ]
    );
    assert_eq!(report["results"][3]["host"], "http://127.0.0.1:3000/git");

    let profiles: Vec<_> = report["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| result["profile"].clone())
        .collect();

    assert_eq!(
        serde_json::json!(profiles),
        serde_json::json!(["p0", "p1", "p2", "p3", null])
    );

    Command::cargo_bin("gitfleet")
        .unwrap()
        .env("GITFLEET_HOME", home.path())
        .env("GITFLEET_CREDENTIAL_STORE", "file")
        .env_remove("GITFLEET_PROFILE")
        .args(["workspace", "archive", "fleet", "--json"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "Archive 4 repositories in workspace 'fleet' on github.com, gitlab.com, codeberg.org",
        ));

    let report = workspace_archive(home.path(), Some("p2"));

    assert_eq!(
        statuses(&report),
        ["skipped", "skipped", "would_archive", "skipped", "skipped"]
    );
}

const GIT_VARIABLES: [&str; 4] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
];

fn make_clone(folder: &std::path::Path, remote: &str) {
    for args in [
        vec!["init", "--quiet"],
        vec!["remote", "add", "origin", remote],
    ] {
        let mut git = std::process::Command::new("git");

        git.current_dir(folder).args(args);

        // Git tells a hook where this repository is, and this one must not be touched.
        for variable in GIT_VARIABLES {
            git.env_remove(variable);
        }

        assert!(git.status().unwrap().success());
    }
}

fn in_clone(home: &std::path::Path, clone: &std::path::Path, args: &[&str]) -> Command {
    let mut command = Command::cargo_bin("gitfleet").unwrap();

    command
        .current_dir(clone)
        .env("GITFLEET_HOME", home)
        .env("GITFLEET_CREDENTIAL_STORE", "file")
        .env("GITFLEET_FORGEJO_TOKEN", "secret")
        .env_remove("GITFLEET_PROFILE")
        .args(args);

    for variable in GIT_VARIABLES {
        command.env_remove(variable);
    }

    command
}

#[test]
fn a_clone_works_with_only_a_token_variable_after_the_advice_is_followed() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();

    make_clone(clone.path(), "https://codeberg.org/org/repo.git");

    in_clone(home.path(), clone.path(), &["browse", "open"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "gitfleet config set provider forgejo",
        ));

    in_clone(
        home.path(),
        clone.path(),
        &["config", "set", "provider", "forgejo"],
    )
    .assert()
    .success();

    in_clone(home.path(), clone.path(), &["browse", "open"])
        .assert()
        .success()
        .stdout(predicate::str::contains("https://codeberg.org/org/repo"));

    in_clone(home.path(), clone.path(), &["auth", "token", "--raw"])
        .assert()
        .success()
        .stdout(predicate::str::contains("secret"));
}

#[test]
fn a_profile_that_names_its_host_goes_before_one_that_does_not() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    let folder = home.path().join(".config/gitfleet");

    std::fs::create_dir_all(&folder).unwrap();
    make_clone(clone.path(), "https://github.com/org/repo.git");

    let credentials = r#"
active_profile = "a"

[profiles.a]
provider = "gitlab"
token = "secret-a"

[profiles.f]
provider = "forgejo"

[profiles.w]
token = "secret-w"

[profiles.x]
host = "github.com"
token = "secret-x"
"#;

    std::fs::write(folder.join("credentials.toml"), credentials).unwrap();

    for (host, password) in [
        ("github.com", "password=secret-x"),
        ("codeberg.org", "password=secret\n"),
    ] {
        in_clone(home.path(), clone.path(), &["git-credential", "get"])
            .write_stdin(format!("protocol=https\nhost={host}\n\n"))
            .assert()
            .success()
            .stdout(predicate::str::contains(password));
    }

    in_clone(home.path(), clone.path(), &["auth", "detect"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Switched to profile 'x'"));
}

/// Secrets come in through standard input, reach the server as they are, and show up nowhere else.
#[test]
fn secret_values_come_from_standard_input_and_stay_out_of_the_output() {
    use wiremock::matchers::{body_partial_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let server = runtime.block_on(MockServer::start());

    let mocks = [
        (
            "actions/secrets/KEY",
            serde_json::json!({ "data": "top\nvalue" }),
        ),
        (
            "actions/variables/KEY",
            serde_json::json!({ "value": "top\nvalue" }),
        ),
        (
            "hooks",
            serde_json::json!({ "config": { "secret": "top\nvalue" } }),
        ),
    ];

    for (endpoint, body) in mocks {
        let verb = if endpoint.contains("secrets") {
            "PUT"
        } else {
            "POST"
        };
        let hook = serde_json::json!({ "id": 1, "type": "forgejo", "events": ["push"] });

        runtime.block_on(
            Mock::given(method(verb))
                .and(path(format!("/api/v1/repos/org/repo/{endpoint}")))
                .and(body_partial_json(body))
                .respond_with(ResponseTemplate::new(201).set_body_json(hook))
                .expect(2)
                .mount(&server),
        );
    }

    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    let folder = home.path().join(".config/gitfleet");

    std::fs::create_dir_all(&folder).unwrap();
    make_clone(clone.path(), &format!("{}/org/repo.git", server.uri()));

    let credentials = format!(
        "active_profile = \"f\"\n\n[profiles.f]\nprovider = \"forgejo\"\nhost = \"{}\"\ntoken = \"secret-f\"\n",
        server.uri()
    );

    std::fs::write(folder.join("credentials.toml"), credentials).unwrap();

    let commands: [&[&str]; 3] = [
        &["secret", "set", "KEY", "--stdin"],
        &["variable", "set", "KEY", "--stdin"],
        &[
            "webhook",
            "create",
            "--url",
            "https://example.com",
            "--events",
            "push",
            "--secret-stdin",
        ],
    ];

    for command in commands {
        for flag in ["--json", "--debug"] {
            in_clone(home.path(), clone.path(), command)
                .arg(flag)
                .write_stdin("top\nvalue\n")
                .assert()
                .success()
                .stdout(predicate::str::contains("top").not())
                .stderr(predicate::str::contains("top").not());
        }

        for nothing in ["", "\n"] {
            in_clone(home.path(), clone.path(), command)
                .write_stdin(nothing)
                .assert()
                .failure()
                .stderr(predicate::str::contains("it is empty"));
        }
    }

    // In a loop such as `while read name value`, the input holds the other lines.
    for command in [["secret", "set", "KEY"], ["variable", "set", "KEY"]] {
        in_clone(home.path(), clone.path(), &command)
            .write_stdin("OTHER value\n")
            .assert()
            .failure()
            .stderr(predicate::str::contains("--stdin"));
    }

    let empty: [&[&str]; 2] = [
        &["secret", "set", "KEY", ""],
        &[
            "webhook",
            "create",
            "--url",
            "https://a.test",
            "--secret",
            "",
        ],
    ];

    for command in empty {
        in_clone(home.path(), clone.path(), command)
            .assert()
            .failure()
            .stderr(predicate::str::contains("it is empty"));
    }
}

/// A home with a profile for a Forgejo server that accepts a secret and a webhook, and a clone.
fn home_on_forgejo(
    runtime: &tokio::runtime::Runtime,
) -> (wiremock::MockServer, tempfile::TempDir, tempfile::TempDir) {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = runtime.block_on(MockServer::start());
    let hook = serde_json::json!({ "id": 1, "type": "forgejo", "events": ["push"] });

    for (verb, endpoint) in [("PUT", "actions/secrets/KEY"), ("POST", "hooks")] {
        runtime.block_on(
            Mock::given(method(verb))
                .and(path(format!("/api/v1/repos/org/repo/{endpoint}")))
                .respond_with(ResponseTemplate::new(201).set_body_json(hook.clone()))
                .mount(&server),
        );
    }

    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    let folder = home.path().join(".config/gitfleet");

    std::fs::create_dir_all(&folder).unwrap();
    make_clone(clone.path(), &format!("{}/org/repo.git", server.uri()));

    let credentials = format!(
        "active_profile = \"f\"\n\n[profiles.f]\nprovider = \"forgejo\"\nhost = \"{}\"\ntoken = \"secret-f\"\n",
        server.uri()
    );

    std::fs::write(folder.join("credentials.toml"), credentials).unwrap();

    (server, home, clone)
}

const WEBHOOK: [&str; 6] = [
    "webhook",
    "create",
    "--url",
    "https://example.com",
    "--events",
    "push",
];

#[test]
fn secrets_as_arguments_work_and_warn_once() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (_server, home, clone) = home_on_forgejo(&runtime);

    let webhook = [&WEBHOOK[..], &["--secret", "hunter2"]].concat();

    let commands: [(&[&str], &str); 3] = [
        (&["secret", "set", "KEY", "hunter2"], "--stdin"),
        (&webhook, "--secret-stdin"),
        (&["config", "set", "token", "hunter2"], "--stdin"),
    ];

    for (command, replacement) in commands {
        for flags in [&[][..], &["--json"], &["--debug"], &["--dry-run", "--json"]] {
            let output = in_clone(home.path(), clone.path(), command)
                .args(flags)
                .assert()
                .success()
                .get_output()
                .clone();

            let stdout = String::from_utf8(output.stdout).unwrap();
            let stderr = String::from_utf8(output.stderr).unwrap();

            assert_eq!(stderr.matches("deprecated").count(), 1, "{stderr}");
            assert!(stderr.contains("0.5.0"), "{stderr}");
            assert!(stderr.contains(replacement), "{stderr}");
            assert!(!stdout.contains("deprecated"), "{stdout}");
            assert!(!format!("{stdout}{stderr}").contains("hunter2"));

            if flags == ["--dry-run", "--json"] {
                serde_json::from_str::<serde_json::Value>(&stdout).unwrap();
                serde_json::from_str::<serde_json::Value>(&stderr).unwrap();
            }
        }
    }
}

#[test]
fn only_secrets_as_arguments_are_deprecated() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (_server, home, clone) = home_on_forgejo(&runtime);

    let webhook = [&WEBHOOK[..], &["--secret-stdin"]].concat();

    let commands: [&[&str]; 6] = [
        &["secret", "set", "KEY", "--stdin"],
        &webhook,
        &WEBHOOK,
        &["config", "set", "default_org", "acme"],
        &["config", "set", "pin", "--stdin"],
        &["config", "set", "token", "--stdin"],
    ];

    for command in commands {
        in_clone(home.path(), clone.path(), command)
            .write_stdin("hunter2\n")
            .assert()
            .success()
            .stdout(predicate::str::contains("hunter2").not())
            .stderr(predicate::str::contains("deprecated").not())
            .stderr(predicate::str::contains("hunter2").not());
    }

    let credentials =
        std::fs::read_to_string(home.path().join(".config/gitfleet/credentials.toml")).unwrap();

    assert!(credentials.contains("token = \"hunter2\""), "{credentials}");
    assert!(credentials.contains("pin = \"hunter2\""), "{credentials}");
}

#[test]
fn a_missing_config_value_says_how_to_pass_it() {
    let home = tempfile::tempdir().unwrap();

    let commands = [
        (vec!["config", "set", "token"], "--stdin"),
        (vec!["config", "set", "host"], "as an argument"),
        (vec!["config", "set", "host", "--stdin"], "as an argument"),
    ];

    for (command, advice) in commands {
        in_clone(home.path(), home.path(), &command)
            .write_stdin("value\n")
            .assert()
            .failure()
            .stderr(predicate::str::contains(advice));
    }
}

#[test]
fn config_never_shows_the_value_of_a_secret_key() {
    let home = tempfile::tempdir().unwrap();

    for key in ["github_token", "api-key", "apikey", "passphrase"] {
        let commands = [
            (vec!["config", "set", key, "hunter2"], true),
            (vec!["config", "set", key, "hunter2", "--dry-run"], true),
            (vec!["config", "get", key], false),
            (vec!["config", "get", key, "--json"], false),
        ];

        for (command, warns) in commands {
            let output = in_clone(home.path(), home.path(), &command)
                .assert()
                .success()
                .get_output()
                .clone();

            let stdout = String::from_utf8(output.stdout).unwrap();
            let stderr = String::from_utf8(output.stderr).unwrap();

            assert!(
                !format!("{stdout}{stderr}").contains("hunter2"),
                "{command:?}"
            );
            assert_eq!(stderr.contains("deprecated"), warns, "{command:?}");
        }
    }
}

#[test]
fn a_broken_credentials_file_does_not_show_its_secrets() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join(".config/gitfleet");

    std::fs::create_dir_all(&folder).unwrap();

    let broken = [
        "[profiles.f]\ntoken = \"hunter2\n",
        "[profiles]\nf = \"hunter2\"\n",
    ];

    for content in broken {
        std::fs::write(folder.join("credentials.toml"), content).unwrap();

        in_clone(home.path(), home.path(), &["config", "set", "pin", "1"])
            .assert()
            .failure()
            .stderr(predicate::str::contains("line 2"))
            .stderr(predicate::str::contains("hunter2").not());
    }
}

/// Runs the filter that the documentation of `label` gives, or returns nothing without `jq`.
fn documented_label_template(labels: &serde_json::Value) -> Option<String> {
    use std::io::Write;

    let page = include_str!("../../gitfleet-docs/commands/label.md");

    let filter: Vec<&str> = page
        .lines()
        .skip_while(|line| !line.starts_with("cat > to-template.jq"))
        .skip(1)
        .take_while(|line| *line != "EOF")
        .collect();

    let mut jq = std::process::Command::new("jq")
        .args(["-r", &filter.join("\n")])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok()?;

    let mut input = jq.stdin.take().unwrap();

    input.write_all(labels.to_string().as_bytes()).unwrap();
    drop(input);

    let output = jq.wait_with_output().unwrap();

    assert!(output.status.success());

    Some(String::from_utf8(output.stdout).unwrap())
}

#[test]
fn a_documented_copy_of_a_label_template_keeps_its_renames() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, ResponseTemplate};

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (server, home, clone) = home_on_forgejo(&runtime);

    runtime.block_on(
        Mock::given(method("GET"))
            .and(path("/api/v1/repos/org/repo/labels"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
                { "id": 1, "name": "enhancement", "color": "ffffff", "description": "" }
            ])))
            .mount(&server),
    );

    let shown = in_clone(
        home.path(),
        clone.path(),
        &["label", "template", "show", "gitfleet", "--json"],
    )
    .assert()
    .success()
    .get_output()
    .stdout
    .clone();

    let mut template: serde_json::Value = serde_json::from_slice(&shown).unwrap();

    // The label list of a server can leave the description out.
    template["labels"][0]["description"] = serde_json::Value::Null;

    let Some(copy) = documented_label_template(&template["labels"]) else {
        eprintln!("Skipped, because jq is not installed.");
        return;
    };

    std::fs::write(clone.path().join("labels.toml"), copy).unwrap();

    let sync = ["label", "sync", "--file", "labels.toml", "--replace"];

    in_clone(home.path(), clone.path(), &sync)
        .args(["--dry-run", "--json"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"rename\""))
        .stdout(predicate::str::contains("\"delete\"").not());
}

#[test]
fn a_note_of_the_server_cannot_control_the_terminal() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let server = runtime.block_on(MockServer::start());

    let branch = serde_json::json!({ "name": "main", "effective_branch_protection_name": "" });
    let rule = serde_json::json!({ "rule_name": "main", "note": "read \u{1b}[2J\u{7}this" });

    runtime.block_on(async {
        Mock::given(method("GET"))
            .and(path("/api/v1/repos/org/repo/branches/main"))
            .respond_with(ResponseTemplate::new(200).set_body_json(branch))
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/api/v1/repos/org/repo/branch_protections"))
            .respond_with(ResponseTemplate::new(201).set_body_json(rule))
            .expect(1)
            .mount(&server)
            .await;
    });

    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    let folder = home.path().join(".config/gitfleet");

    std::fs::create_dir_all(&folder).unwrap();
    make_clone(clone.path(), &format!("{}/org/repo.git", server.uri()));

    let credentials = format!(
        "active_profile = \"f\"\n\n[profiles.f]\nprovider = \"forgejo\"\nhost = \"{}\"\ntoken = \"secret-f\"\n",
        server.uri()
    );

    std::fs::write(folder.join("credentials.toml"), credentials).unwrap();

    in_clone(
        home.path(),
        clone.path(),
        &["policy", "branch-protection", "set", "main"],
    )
    .assert()
    .success()
    .stdout(predicate::str::contains("read "))
    .stdout(predicate::str::contains("this"))
    .stdout(predicate::str::contains("\u{1b}[2J").not())
    .stdout(predicate::str::contains("\u{7}").not());
}
