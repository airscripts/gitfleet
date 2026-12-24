//! Runs every command of the real program with `--dry-run`, and fails when one changes something.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Output;

use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Never part of any output.
const SECRET: &str = "hunter2hunter2";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Expected {
    /// Runs as usual.
    Read,
    /// Shows a preview with a Gitea profile.
    Preview,
    /// Shows a preview with a GitHub profile, because Gitea has no such thing.
    GitHubPreview,
    /// Has to ask GitHub something first, which this test never does.
    Offline,
    /// Stops at once.
    Refusal,
}

use Expected::{GitHubPreview, Offline, Preview, Read, Refusal};

/// A call of each command. One without an entry fails the test.
const CALLS: &[(Expected, &str)] = &[
    (Read, "access org list-members acme"),
    (GitHubPreview, "access org invite acme ann"),
    (Preview, "access org remove acme ann"),
    (Read, "access team list acme"),
    (Preview, "access team create acme web"),
    (Read, "access team list-members acme web"),
    (Read, "advisory list"),
    (Read, "advisory view 1"),
    (Preview, "alias set short version"),
    (Read, "alias get co"),
    (Read, "alias list"),
    (Preview, "alias delete co"),
    (Read, "analytics views"),
    (Read, "analytics clones"),
    (Read, "api get --endpoint /user"),
    (Preview, "api post --endpoint /user/repos --body {}"),
    (Preview, "api put --endpoint /user/repos --body {}"),
    (Preview, "api patch --endpoint /user/repos --body {}"),
    (Preview, "api delete --endpoint /user/repos"),
    (Read, "attestation list --subject-digest sha256:0"),
    (Refusal, "auth login"),
    (Preview, "auth logout"),
    (Read, "auth status"),
    (Read, "auth token"),
    (Read, "auth list"),
    (Preview, "auth switch hub"),
    (Preview, "auth detect"),
    (Preview, "auth setup-git"),
    (Read, "browse open"),
    (Preview, "change create Title --head topic"),
    (Read, "change list"),
    (Read, "change view 1"),
    (Refusal, "change merge 1"),
    (Read, "code search word"),
    (Read, "code view README.md"),
    (Read, "completion generate bash"),
    (Preview, "completion mangen man"),
    (Preview, "config set token hunter2hunter2"),
    (Read, "config get provider"),
    (Preview, "config unset token"),
    (Read, "deps list"),
    (Read, "deps review --base a --head b"),
    (Read, "deploy list"),
    (GitHubPreview, "deploy create --ref main --environment live"),
    (Read, "dev list"),
    (GitHubPreview, "dev create"),
    (GitHubPreview, "dev delete 1"),
    (Read, "discussion list"),
    (Read, "discussion view 1"),
    (Offline, "discussion create Title"),
    (Read, "environment list"),
    (GitHubPreview, "environment create live"),
    (GitHubPreview, "environment delete live"),
    (Read, "govern list-rulesets"),
    (GitHubPreview, "govern create-ruleset --name main"),
    (GitHubPreview, "govern delete-ruleset 1"),
    (Read, "identity ssh-key list"),
    (Preview, "identity ssh-key add laptop hunter2hunter2"),
    (Preview, "identity ssh-key delete 1"),
    (Read, "identity gpg-key list"),
    (Preview, "identity gpg-key add hunter2hunter2"),
    (Preview, "identity gpg-key delete 1"),
    (Read, "inbox list"),
    (Preview, "inbox mark-read"),
    (Preview, "issue create Title"),
    (Read, "issue list"),
    (Read, "issue view 1"),
    (Read, "label template list"),
    (Read, "label template show github"),
    (Read, "label list"),
    (Preview, "label create new"),
    (Preview, "label delete bug"),
    (Preview, "label rename bug defect"),
    (Preview, "label sync --template github"),
    (Read, "license list"),
    (Read, "license view MIT"),
    (Read, "planning milestone list"),
    (Preview, "planning milestone create Title"),
    (Read, "planning milestone view 1"),
    (Preview, "planning milestone update 1 --title New"),
    (Preview, "planning milestone delete 1"),
    (Read, "planning project list"),
    (Read, "planning project view 1"),
    (Offline, "planning project create Title"),
    (GitHubPreview, "planning project delete 1"),
    (Read, "pipeline list-def"),
    (Read, "pipeline view-def ci.yml"),
    (Read, "pipeline list-runs"),
    (Read, "pipeline view-run 1"),
    (Preview, "pipeline trigger ci.yml --ref main"),
    (Preview, "pipeline cancel 1"),
    (Preview, "pipeline rerun 1"),
    (Read, "policy branch-protection get main"),
    (Preview, "policy branch-protection set main"),
    (Preview, "policy branch-protection delete main"),
    (Read, "policy tag-protection list"),
    (Preview, "policy tag-protection create v1"),
    (Preview, "policy tag-protection delete 1"),
    (Read, "registry list --owner acme"),
    (
        Read,
        "registry view --owner acme --package-type npm --package-name a",
    ),
    (Read, "release list"),
    (Read, "release view v1"),
    (Preview, "release create --tag v1"),
    (Preview, "release delete v1"),
    (Preview, "repo create new"),
    (Read, "repo list"),
    (Read, "repo view org/repo"),
    (Preview, "repo clone org/repo"),
    (Preview, "repo delete org/repo"),
    (Preview, "repo archive org/repo"),
    (Preview, "repo unarchive org/repo"),
    (Preview, "repo rename org/repo new"),
    (Preview, "repo star org/repo"),
    (Preview, "repo unstar org/repo"),
    (Read, "repo fork list"),
    (Preview, "repo fork create org/repo"),
    (Preview, "repo edit org/repo --description New"),
    (Read, "review comment list 1"),
    (Preview, "review comment create 1 Text"),
    (Read, "review reaction list 1"),
    (Preview, "review reaction create 1 heart"),
    (GitHubPreview, "review reaction delete 1 1"),
    (Read, "runner list"),
    (Preview, "runner remove 1"),
    (Read, "search issues word"),
    (Read, "search repos word"),
    (Read, "search code word"),
    (Read, "secret list"),
    (Preview, "secret set KEY hunter2hunter2"),
    (Preview, "secret delete KEY"),
    (Read, "secret public-key"),
    (Read, "security advisories"),
    (Read, "security secret-scans"),
    (Read, "security codeql"),
    (Read, "site get"),
    (GitHubPreview, "site create --source main"),
    (GitHubPreview, "site delete"),
    (Read, "snippet list"),
    (Read, "snippet view 1"),
    (GitHubPreview, "snippet create --file note.txt"),
    (GitHubPreview, "snippet delete 1"),
    (Read, "template list"),
    (Read, "variable list"),
    (Preview, "variable set KEY hunter2hunter2"),
    (Preview, "variable delete KEY"),
    (Read, "version"),
    (Read, "webhook list"),
    (
        Preview,
        "webhook create --url https://hooks.example.com/hunter2hunter2 --events push --secret hunter2hunter2",
    ),
    (Preview, "webhook delete 1"),
    (Preview, "webhook test 1"),
    (Read, "wiki list"),
    (Read, "wiki view Home"),
    (Preview, "wiki create --title New --content Text"),
    (Preview, "wiki edit Home --content Text"),
    (Preview, "wiki delete Home"),
    (Preview, "workspace define --name fleet --repos org/repo"),
    (Read, "workspace list"),
    (Preview, "workspace remove fleet"),
    (Preview, "workspace archive fleet"),
];

struct Computer {
    folder: tempfile::TempDir,
    runtime: tokio::runtime::Runtime,
    server: MockServer,
}

impl Computer {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let server = runtime.block_on(MockServer::start());

        let computer = Self {
            folder,
            runtime,
            server,
        };

        let config = computer.path("home/.config/gitfleet");

        std::fs::create_dir_all(&config).unwrap();

        // Commands refuse a folder from another server than the one of the profile.
        for (folder, remote) in [
            ("tea", format!("{}/org/repo.git", computer.server.uri())),
            ("hub", "https://github.com/org/repo.git".to_string()),
        ] {
            let folder = computer.path(folder);

            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("note.txt"), "text").unwrap();

            git(&folder, &["init", "--quiet"]);
            git(&folder, &["remote", "add", "origin", &remote]);
        }

        let credentials = format!(
            r#"active_profile = "tea"

[aliases]
co = "change list"

[profiles.tea]
provider = "gitea"
host = "{}"
token = "token-of-tea"

[profiles.hub]
provider = "github"
host = "github.com"
token = "token-of-hub"
"#,
            computer.server.uri()
        );

        let workspaces = format!(
            r#"[[workspaces]]
name = "fleet"

[[workspaces.repositories]]
provider = "Gitea"
host = "{}"
namespace = "org"
name = "repo"
"#,
            computer.server.uri()
        );

        std::fs::write(config.join("credentials.toml"), credentials).unwrap();
        std::fs::write(config.join("workspaces.toml"), workspaces).unwrap();

        computer.answer("user", serde_json::json!({ "id": 1, "login": "me" }));
        computer.answer("repos/org/repo/actions/secrets", serde_json::json!([]));
        computer.answer(
            "repos/org/repo/branches/main",
            serde_json::json!({ "name": "main", "effective_branch_protection_name": "" }),
        );
        computer.answer(
            "repos/org/repo/labels",
            serde_json::json!([{ "id": 1, "name": "bug", "color": "ff0000", "description": "" }]),
        );
        computer.answer(
            "repos/org/repo/releases/tags/v1",
            serde_json::json!({ "id": 1, "tag_name": "v1" }),
        );
        computer.answer("orgs/acme/members/ann", serde_json::json!({}));
        computer.answer(
            "repos/org/repo/wiki/pages",
            serde_json::json!([{ "title": "Home", "sub_url": "Home" }]),
        );
        computer.answer(
            "repos/org/repo/wiki/page/Home",
            serde_json::json!({ "title": "Home", "sub_url": "Home", "content_base64": "" }),
        );

        computer
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// Everything that has no answer is not found.
    fn answer(&self, endpoint: &str, body: serde_json::Value) {
        self.runtime.block_on(
            Mock::given(method("GET"))
                .and(path(format!("/api/v1/{endpoint}")))
                .respond_with(ResponseTemplate::new(200).set_body_json(body))
                .mount(&self.server),
        );
    }

    /// Runs in a clone of a repository on the server of the profile.
    fn run(&self, arguments: &[&str], profile: &str) -> Output {
        self.command(arguments, profile).output().unwrap()
    }

    fn command(&self, arguments: &[&str], profile: &str) -> std::process::Command {
        let mut command = std::process::Command::new(assert_cmd::cargo::cargo_bin("gitfleet"));

        without_git_variables(&mut command);

        command
            .current_dir(self.path(profile))
            .env("GITFLEET_HOME", self.path("home"))
            .env("GITFLEET_CREDENTIAL_STORE", "file")
            .env("GIT_CONFIG_GLOBAL", self.path("home/gitconfig"))
            // Nothing listens there, so no request can leave this computer.
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .env("NO_PROXY", "127.0.0.1")
            .env_remove("GITFLEET_PROFILE")
            .stdin(std::process::Stdio::null())
            .args(arguments);

        if profile != "tea" {
            command.env("GITFLEET_PROFILE", profile);
        }

        command
    }

    /// The requests other than reads that reached the server.
    fn changes(&self) -> Vec<String> {
        self.runtime
            .block_on(self.server.received_requests())
            .unwrap()
            .iter()
            .filter(|request| request.method.as_str() != "GET")
            .map(|request| format!("{} {}", request.method, request.url.path()))
            .collect()
    }

    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        fn collect(folder: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();

                if path.is_dir() {
                    collect(&path, files);
                    files.insert(path, Vec::new());
                } else {
                    files.insert(path.clone(), std::fs::read(path).unwrap());
                }
            }
        }

        let mut files = BTreeMap::new();
        collect(self.folder.path(), &mut files);

        files
    }
}

fn git(folder: &Path, arguments: &[&str]) {
    let mut git = std::process::Command::new("git");

    git.current_dir(folder).args(arguments);
    without_git_variables(&mut git);

    assert!(git.status().unwrap().success());
}

/// Git tells a hook where its repository is, and that one must not be touched.
fn without_git_variables(command: &mut std::process::Command) {
    for variable in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
    ] {
        command.env_remove(variable);
    }
}

/// The full names of all commands, from the help that people see.
fn commands_in_help(computer: &Computer, parents: &[&str]) -> Vec<String> {
    let help = computer.run(&[parents, &["--help"]].concat(), "tea");
    let help = String::from_utf8(help.stdout).unwrap();

    let subcommands: Vec<&str> = help
        .lines()
        .skip_while(|line| *line != "Commands:")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.strip_prefix("  "))
        .filter(|line| !line.starts_with(' '))
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "help")
        .collect();

    if subcommands.is_empty() {
        return vec![parents.join(" ")];
    }

    subcommands
        .iter()
        .flat_map(|name| commands_in_help(computer, &[parents, &[name]].concat()))
        .collect()
}

#[test]
fn no_command_changes_anything_in_a_dry_run() {
    let computer = Computer::new();
    let commands = commands_in_help(&computer, &[]);
    let files = computer.files();

    assert!(commands.len() > 100, "{commands:?}");

    let mut failures = Vec::new();

    for command in &commands {
        let calls: Vec<_> = CALLS
            .iter()
            .filter(|(_, call)| call == command || call.starts_with(&format!("{command} ")))
            .collect();

        let [(expected, call)] = calls.as_slice() else {
            failures.push(format!("{command}: add one call of it to CALLS"));

            continue;
        };

        let arguments: Vec<&str> = call.split(' ').collect();
        let profile = match expected {
            GitHubPreview | Offline => "hub",
            _ => "tea",
        };

        for output_flag in [Some("--json"), None] {
            // `api` would only repeat the body that it is given.
            let flags: Vec<&str> = output_flag.into_iter().chain(["--dry-run"]).collect();
            let output = computer.run(&[&arguments[..], &flags].concat(), profile);

            let stdout = String::from_utf8(output.stdout).unwrap();
            let stderr = String::from_utf8(output.stderr).unwrap();
            let all = format!("{stdout}{stderr}");

            let is_as_expected = match expected {
                Read => !all.contains("Would ") && !all.contains("\"dry_run\""),
                Preview | GitHubPreview if output_flag.is_some() => {
                    serde_json::from_str::<serde_json::Value>(&stdout)
                        .is_ok_and(|preview| preview["dry_run"] == true)
                        && output.status.success()
                }
                Preview | GitHubPreview => output.status.success(),
                Offline => output.status.code() == Some(1),
                Refusal => output.status.code() == Some(3) && all.contains("no preview"),
            };

            if !is_as_expected {
                failures.push(format!("{call} {flags:?} is no {expected:?}:\n{all}"));
            }

            if all.contains(SECRET) {
                failures.push(format!("{call} {flags:?} shows a secret:\n{all}"));
            }
        }

        if computer.files() != files {
            failures.push(format!("{call} changed files"));

            break;
        }

        let changes = computer.changes();

        if !changes.is_empty() {
            failures.push(format!("{call} sent {changes:?}"));

            break;
        }
    }

    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn a_preview_says_what_would_change_and_where() {
    let computer = Computer::new();
    let run = |arguments: &[&str]| -> serde_json::Value {
        let output = computer.run(&[arguments, &["--dry-run", "--json"]].concat(), "tea");

        serde_json::from_slice(&output.stdout).unwrap()
    };

    let issue = run(&["issue", "create", "Broken", "--body", "Text"]);

    assert_eq!(issue["action"], "create");
    assert_eq!(issue["target"], "org/repo issue Broken");
    assert_eq!(issue["change"], "POST /api/v1/repos/org/repo/issues");
    assert_eq!(issue["profile"], "tea");
    assert_eq!(issue["provider"], "gitea");
    assert_eq!(issue["host"], computer.server.uri());
    assert_eq!(issue["options"]["body"], "Text");

    let secret = run(&["secret", "set", "KEY", SECRET]);

    assert_eq!(secret["target"], "org/repo secret KEY");
    assert_eq!(secret["options"]["value"], "[hidden]");

    let alias = run(&["alias", "set", "short", "version"]);

    assert!(
        alias["change"]
            .as_str()
            .unwrap()
            .contains("credentials.toml")
    );
    assert!(alias.get("profile").is_none());

    let human = computer.run(&["issue", "create", "Broken", "--dry-run"], "tea");
    let human = String::from_utf8(human.stdout).unwrap();

    assert!(
        human.contains("Would create org/repo issue Broken"),
        "{human}"
    );
    assert!(human.contains("tea"), "{human}");
}

/// What fails without the option also fails with it.
#[test]
fn a_dry_run_still_checks_the_arguments() {
    let computer = Computer::new();

    for (arguments, reason) in [
        (vec!["change", "create", "Title"], "--head"),
        (vec!["alias", "set", "issue", "version"], "conflicts"),
        (vec!["alias", "delete", "none"], "not found"),
        (vec!["auth", "switch", "none"], "not found"),
        (vec!["environment", "create", "live"], "does not support"),
        (vec!["environment", "delete", "live"], "does not support"),
        (vec!["workspace", "remove", "none"], "not found"),
        (
            vec!["workspace", "define", "--name", "new", "--repos", "bad!!"],
            "Invalid repository",
        ),
        (vec!["label", "delete", "none"], "not found"),
        (vec!["wiki", "delete", "None"], "not found"),
        (vec!["policy", "tag-protection", "delete", "v1"], "number"),
    ] {
        let output = computer.run(&[&arguments[..], &["--dry-run"]].concat(), "tea");
        let error = String::from_utf8(output.stderr).unwrap();

        assert_eq!(output.status.code(), Some(1), "{arguments:?}: {error}");
        assert!(error.contains(reason), "{arguments:?}: {error}");
    }
}

/// A branch rule that exists is left alone, so there is nothing to preview.
#[test]
fn a_command_that_would_change_nothing_says_so() {
    let computer = Computer::new();

    computer.answer(
        "repos/org/repo/branches/kept",
        serde_json::json!({ "name": "kept", "effective_branch_protection_name": "kept" }),
    );
    computer.answer(
        "repos/org/repo/branch_protections/kept",
        serde_json::json!({ "rule_name": "kept" }),
    );

    let output = computer.run(
        &["policy", "branch-protection", "set", "kept", "--dry-run"],
        "tea",
    );

    let error = String::from_utf8(output.stderr).unwrap();

    assert!(output.status.success(), "{error}");
    assert!(error.contains("this would change nothing"), "{error}");
}

#[test]
fn a_protected_branch_is_shown_as_part_of_a_dry_run() {
    let computer = Computer::new();

    computer.answer(
        "repos/org/repo/branches/kept",
        serde_json::json!({ "name": "kept", "effective_branch_protection_name": "kept" }),
    );
    computer.answer(
        "repos/org/repo/branch_protections/kept",
        serde_json::json!({ "rule_name": "kept" }),
    );

    let output = computer.run(
        &[
            "policy",
            "branch-protection",
            "set",
            "kept",
            "--dry-run",
            "--json",
        ],
        "tea",
    );

    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(result["dry_run"], true);
    assert_eq!(result["changed"], false);
}

#[test]
fn a_preview_does_not_show_what_can_be_a_secret() {
    let computer = Computer::new();

    let address = format!("https://me:{SECRET}@git.example.com");
    let clone = format!("{address}/org/repo");
    let with_slash = format!("https://me:pass/{SECRET}@git.example.com/org/repo");
    let without_scheme = format!("me:{SECRET}@git.example.com");
    let token_only = format!("{SECRET}@git.example.com");
    let member = format!("gitea@{address}:org/repo");
    let expansion = format!("webhook create --secret {SECRET}");
    let endpoint = format!("/user/repos?token={SECRET}&{SECRET}");
    let body = format!(r#"{{"name":"{SECRET}","keys":[{{"key":"{SECRET}"}}, "{SECRET}"]}}"#);

    for arguments in [
        vec!["config", "set", "github_token", SECRET],
        vec!["config", "set", "tokens", SECRET],
        vec!["config", "set", "host", &address],
        vec!["config", "set", "host", &without_scheme],
        vec!["config", "set", "host", &token_only],
        vec!["alias", "set", "hook", &expansion],
        vec!["repo", "clone", &clone],
        vec!["repo", "clone", &with_slash],
        vec!["issue", "create", "Title", "--repo", &clone],
        vec!["repo", "edit", "org/repo", "--homepage", &address],
        vec!["repo", "archive", &clone],
        vec!["workspace", "define", "--name", "new", "--repos", &member],
        vec!["api", "post", "--endpoint", &endpoint, "--body", &body],
        vec!["api", "put", "--endpoint", &endpoint, "--body", &body],
        vec!["api", "patch", "--endpoint", &endpoint, "--body", &body],
        vec!["api", "delete", "--endpoint", &endpoint],
    ] {
        for flags in [vec!["--dry-run"], vec!["--dry-run", "--json"]] {
            let output = computer.run(&[&arguments[..], &flags].concat(), "tea");

            let all = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );

            // These want no address and fail, and must not repeat it.
            let is_error = arguments[0] == "workspace"
                || arguments[1] == "archive"
                || arguments.contains(&"--repo");

            assert_eq!(output.status.success(), !is_error, "{arguments:?}: {all}");
            assert!(!all.contains(SECRET), "{arguments:?}: {all}");
        }
    }

    let output = computer.run(
        &[
            "api",
            "post",
            "--endpoint",
            &endpoint,
            "--body",
            &body,
            "--dry-run",
            "--json",
        ],
        "tea",
    );

    let preview: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(preview["endpoint"], "/user/repos?token=[hidden]&[hidden]");
    assert_eq!(
        preview["body"],
        serde_json::json!({ "name": "[hidden]", "keys": [{ "key": "[hidden]" }, "[hidden]"] })
    );
}

/// The aliases are read before the options are known.
#[test]
fn a_dry_run_of_an_alias_leaves_no_file_behind() {
    let computer = Computer::new();
    let files = computer.files();

    computer.run(&["co", "--dry-run"], "tea");

    assert!(computer.files() == files);
}

#[test]
fn a_dry_run_does_not_wait_for_standard_input() {
    let computer = Computer::new();

    for arguments in [
        vec!["variable", "set", "KEY", "--stdin"],
        vec!["secret", "set", "KEY", "--stdin"],
        vec![
            "webhook",
            "create",
            "--url",
            "https://a.test",
            "--events",
            "push",
            "--secret-stdin",
        ],
    ] {
        let mut child = computer
            .command(&[&arguments[..], &["--dry-run"]].concat(), "tea")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();

        // Held open, like a pipe from a program that still runs.
        let input = child.stdin.take();
        let start = std::time::Instant::now();

        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break Some(status);
            }

            if start.elapsed() > std::time::Duration::from_secs(20) {
                child.kill().unwrap();
                child.wait().unwrap();

                break None;
            }

            std::thread::sleep(std::time::Duration::from_millis(50));
        };

        drop(input);

        assert!(
            status.is_some_and(|status| status.success()),
            "{arguments:?}: {status:?}"
        );
    }
}

/// Such a password belongs into an address in another form, but people paste what they have.
#[test]
fn a_password_with_special_characters_is_hidden_as_a_whole() {
    let computer = Computer::new();

    for mark in ["/", "?", "#", "@", "\\", "/x@", "@x/"] {
        for password in [format!("{SECRET}{mark}ME"), format!("12{mark}{SECRET}")] {
            let address = format!("https://me:{password}@h.test/org/repo");
            let without_scheme = format!("me:{password}@h.test/org/repo");

            for arguments in [
                vec!["webhook", "create", "--events", "push", "--url", &address],
                vec!["repo", "clone", &address],
                vec!["repo", "clone", &without_scheme],
                vec!["config", "set", "host", &address],
                vec!["config", "set", "host", &without_scheme],
                vec!["auth", "setup-git", "--host", &address],
                vec!["workspace", "define", "--name", "new", "--repos", &address],
            ] {
                let output = computer.run(&[&arguments[..], &["--dry-run"]].concat(), "tea");

                let all = format!(
                    "{}{}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );

                assert!(!all.contains(SECRET), "{arguments:?}: {all}");
                assert!(!all.contains("me:"), "{arguments:?}: {all}");
            }
        }
    }
}

#[test]
fn a_preview_shows_texts_as_they_were_typed() {
    let computer = Computer::new();

    for title in ["ratio a:b@c and x", "see https://ann@example.com/x"] {
        for flags in [vec!["--dry-run"], vec!["--dry-run", "--json"]] {
            let output = computer.run(&[&["issue", "create", title], &flags[..]].concat(), "tea");
            let stdout = String::from_utf8(output.stdout).unwrap();

            assert!(stdout.contains(title), "{stdout}");
        }
    }
}

#[test]
fn a_renamed_label_is_shown_as_text() {
    let computer = Computer::new();

    let output = computer.run(&["label", "rename", "bug", "defect", "--dry-run"], "tea");
    let stdout = String::from_utf8(output.stdout).unwrap();

    assert!(output.status.success());
    assert!(
        stdout.contains("Would rename label 'bug' to 'defect'"),
        "{stdout}"
    );
    assert!(!stdout.contains("No label changes"), "{stdout}");
}

#[test]
fn a_dry_run_says_what_is_missing_instead_of_asking() {
    let computer = Computer::new();

    let output = computer.run(&["auth", "switch", "--dry-run"], "tea");
    let error = String::from_utf8(output.stderr).unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(error.contains("Profile name?"), "{error}");
    assert!(error.contains("a dry run does not ask"), "{error}");
}
