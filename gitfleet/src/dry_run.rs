//! Decides what `--dry-run` means for each command, and shows what a command would have done.

use clap::{ArgAction, ArgMatches, Command, CommandFactory};
use gitfleet_core::dry_run::without_credentials;
use gitfleet_core::output::Renderer;
use gitfleet_core::provider::ProviderId;

use crate::Cli;
use crate::app::App;

/// Documented in `gitfleet-docs/output.md`. Clap uses 2 for wrong arguments.
pub const EXIT_CODE_WITHOUT_PREVIEW: i32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Changes nothing, so a dry run is the same as a normal one.
    Reads,

    /// Runs until its first change, which is then shown instead of made.
    Previews,

    /// Has a preview of its own.
    PreviewsItself,

    /// Has no preview that would be more than a guess.
    Refuses(&'static str),
}

/// The effect of a command, by its full name. A command that is missing here does not run with
/// `--dry-run` at all, and a test fails for it.
pub fn effect_of(command: &str) -> Option<Effect> {
    let effect = match command {
        "access org list-members"
        | "access team list"
        | "access team list-members"
        | "advisory list"
        | "advisory view"
        | "alias get"
        | "alias list"
        | "analytics clones"
        | "analytics views"
        | "api get"
        | "attestation list"
        | "auth list"
        | "auth status"
        | "auth token"
        | "browse open"
        | "change list"
        | "change view"
        | "code search"
        | "code view"
        | "completion generate"
        | "config get"
        | "deploy list"
        | "deps list"
        | "deps review"
        | "dev list"
        | "discussion list"
        | "discussion view"
        | "environment list"
        | "git-credential erase"
        | "git-credential get"
        | "git-credential store"
        | "govern list-rulesets"
        | "identity gpg-key list"
        | "identity ssh-key list"
        | "inbox list"
        | "issue list"
        | "issue view"
        | "label list"
        | "label template list"
        | "label template show"
        | "license list"
        | "license view"
        | "pipeline list-def"
        | "pipeline list-runs"
        | "pipeline view-def"
        | "pipeline view-run"
        | "planning milestone list"
        | "planning milestone view"
        | "planning project list"
        | "planning project view"
        | "policy branch-protection get"
        | "policy tag-protection list"
        | "registry list"
        | "registry view"
        | "release list"
        | "release view"
        | "repo fork list"
        | "repo list"
        | "repo view"
        | "review comment list"
        | "review reaction list"
        | "runner list"
        | "search code"
        | "search issues"
        | "search repos"
        | "secret list"
        | "secret public-key"
        | "security advisories"
        | "security codeql"
        | "security secret-scans"
        | "site get"
        | "snippet list"
        | "snippet view"
        | "template list"
        | "variable list"
        | "version"
        | "webhook list"
        | "wiki list"
        | "wiki view"
        | "workspace list" => Effect::Reads,

        "access org invite"
        | "access team create"
        | "alias delete"
        | "alias set"
        | "auth detect"
        | "auth logout"
        | "auth setup-git"
        | "auth switch"
        | "change create"
        | "completion mangen"
        | "config set"
        | "config unset"
        | "deploy create"
        | "dev create"
        | "discussion create"
        | "environment create"
        | "govern create-ruleset"
        | "identity gpg-key add"
        | "identity ssh-key add"
        | "issue create"
        | "label create"
        | "pipeline rerun"
        | "pipeline trigger"
        | "planning milestone create"
        | "planning milestone update"
        | "planning project create"
        | "policy branch-protection set"
        | "policy tag-protection create"
        | "release create"
        | "repo create"
        | "repo edit"
        | "repo fork create"
        | "repo rename"
        | "repo star"
        | "repo unarchive"
        | "repo unstar"
        | "review comment create"
        | "review reaction create"
        | "secret set"
        | "site create"
        | "snippet create"
        | "variable set"
        | "webhook create"
        | "webhook test"
        | "wiki create"
        | "wiki edit" => Effect::Previews,

        "access org remove"
        | "api delete"
        | "api patch"
        | "api post"
        | "api put"
        | "dev delete"
        | "environment delete"
        | "govern delete-ruleset"
        | "identity gpg-key delete"
        | "identity ssh-key delete"
        | "inbox mark-read"
        | "label delete"
        | "label rename"
        | "label sync"
        | "pipeline cancel"
        | "planning milestone delete"
        | "planning project delete"
        | "policy branch-protection delete"
        | "policy tag-protection delete"
        | "release delete"
        | "repo archive"
        | "repo clone"
        | "repo delete"
        | "review reaction delete"
        | "runner remove"
        | "secret delete"
        | "site delete"
        | "snippet delete"
        | "variable delete"
        | "webhook delete"
        | "wiki delete"
        | "workspace archive"
        | "workspace define"
        | "workspace remove" => Effect::PreviewsItself,

        "auth login" => Effect::Refuses("it has to ask for a token and check it first"),
        "change merge" => {
            Effect::Refuses("only the server can tell whether and how the change merges")
        }

        _ => return None,
    };

    Some(effect)
}

/// The command that a person asked for, with what is needed to describe it.
pub struct Invocation {
    path: Vec<String>,
    command: Command,
    matches: ArgMatches,
}

impl Invocation {
    pub fn new(matches: &ArgMatches) -> Self {
        let mut path = Vec::new();
        let mut command = Cli::command();
        let mut matches = matches;

        while let Some((name, inner)) = matches.subcommand() {
            let Some(next) = command.find_subcommand(name).cloned() else {
                break;
            };

            path.push(name.to_string());
            command = next;
            matches = inner;
        }

        Self {
            path,
            command,
            matches: matches.clone(),
        }
    }

    pub fn name(&self) -> String {
        self.path.join(" ")
    }

    pub fn effect(&self) -> Option<Effect> {
        effect_of(&self.name())
    }

    /// Why the command does not run with `--dry-run`, if it does not.
    pub fn refusal(&self) -> Option<String> {
        let reason = match self.effect() {
            Some(Effect::Refuses(reason)) => reason,
            Some(_) => return None,
            None => "it does not say what it changes",
        };

        Some(format!(
            "`gitfleet {}` has no preview, because {reason}. Nothing was changed. Run it without --dry-run.",
            self.name()
        ))
    }

    /// `change` is what the safety net stopped. The profile only matters to commands that use one.
    pub fn show_preview(&self, app: &App, uses_profile: bool, change: &str) {
        let action = self.path.last().map_or("", String::as_str);
        let target = self.target();
        let options = self.options();

        let mut preview = serde_json::json!({
            "dry_run": true,
            "action": action,
            "target": target,
            "change": change,
            "options": options,
        });

        if uses_profile {
            preview["profile"] = app.profile_name().into();
            preview["provider"] = app.provider_id().name().into();
            preview["host"] = app.provider_host().into();
        }

        if app.renderer().is_json() {
            app.renderer().write_result(&preview);
        } else {
            render_preview(app.renderer(), &preview);
        }
    }

    fn values(&self, id: &str) -> Option<Vec<String>> {
        let values = self.matches.try_get_raw(id).ok()??;

        Some(
            values
                .map(|value| value.to_string_lossy().into_owned())
                .collect(),
        )
    }

    fn first_value(&self, id: &str) -> Option<String> {
        self.values(id)?.into_iter().next()
    }

    fn has_argument(&self, id: &str) -> bool {
        self.command
            .get_arguments()
            .any(|argument| argument.get_id() == id)
    }

    /// Such as `org/repo issue Broken Build`, in the style of the previews for deletions.
    fn target(&self) -> String {
        if let Some(repository) = self.first_value("repository") {
            return repository;
        }

        let place = if self.has_argument("repo") {
            crate::repo_util::resolve_repo(&self.first_value("repo")).ok()
        } else {
            self.first_value("org")
                .or_else(|| self.first_value("owner"))
        };

        let kind = self.path.iter().rev().nth(1).cloned();

        let subject = self
            .command
            .get_positionals()
            .map(|argument| argument.get_id().as_str())
            .find(|id| *id != "org" && !self.is_hidden(id))
            .and_then(|id| self.first_value(id));

        [place, kind, subject]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn options(&self) -> serde_json::Map<String, serde_json::Value> {
        let mut options = serde_json::Map::new();

        for argument in self.command.get_arguments() {
            let id = argument.get_id().as_str();

            if matches!(id, "help" | "version" | "yes") {
                continue;
            }

            let Some(values) = self.values(id) else {
                continue;
            };

            let shown = if matches!(argument.get_action(), ArgAction::SetTrue) {
                if values != ["true"] {
                    continue;
                }

                true.into()
            } else if self.is_hidden(id) {
                "[hidden]".into()
            } else if self.name() == "webhook create" && id == "url" {
                server_of(&without_credentials(&values.concat())).into()
            } else if matches!(argument.get_action(), ArgAction::Append) {
                values.into()
            } else {
                values.concat().into()
            };

            options.insert(id.to_string(), shown);
        }

        options
    }

    /// The arguments that are addresses with a password or a token, and what to show instead.
    pub fn hidden_addresses(&self) -> Vec<(String, String)> {
        let mut addresses: Vec<_> = self
            .command
            .get_arguments()
            .map(|argument| argument.get_id().as_str())
            .filter(|id| self.is_address(id))
            .filter_map(|id| self.values(id))
            .flatten()
            .map(|address| {
                let shown = shown_address(&address);

                (address, shown)
            })
            .filter(|(address, shown)| address != shown)
            .collect();

        // One can be a part of another.
        addresses.sort_by_key(|(address, _)| std::cmp::Reverse(address.len()));

        addresses
    }

    fn is_address(&self, id: &str) -> bool {
        match id {
            "value" => {
                self.name() == "config set" && self.first_value("key").as_deref() == Some("host")
            }
            "homepage" | "host" | "repo" | "repos" | "repository" | "url" => true,
            _ => false,
        }
    }

    /// Whether an argument can hold a secret, or something that looks like one in a log.
    fn is_hidden(&self, id: &str) -> bool {
        match id {
            "value" if self.name() == "config set" => self
                .first_value("key")
                .is_none_or(|key| !matches!(key.as_str(), "provider" | "host")),
            // An alias can hold the options of a command, with their values.
            "expansion" => true,
            "key" => self.path.first().is_some_and(|name| name == "identity"),
            "value" | "secret" | "token" | "password" | "armored_public_key" => true,
            _ => false,
        }
    }
}

/// The repositories of a workspace can name their provider, as in `gitea@host:org/repo`.
fn shown_address(address: &str) -> String {
    let provider = address
        .split_once('@')
        .filter(|(name, _)| ProviderId::from_name(name).is_some());

    match provider {
        Some((name, rest)) => format!("{name}@{}", without_credentials(rest)),
        None => without_credentials(address),
    }
}

/// The rest of a webhook address often works like a password.
fn server_of(url: &str) -> String {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();

    if scheme.is_empty() {
        return host.to_string();
    }

    format!("{scheme}://{host}")
}

fn render_preview(renderer: &Renderer, preview: &serde_json::Value) {
    let text = |value: &serde_json::Value| match value {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Array(values) => values
            .iter()
            .filter_map(|value| value.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        other => other.to_string(),
    };

    let action = text(&preview["action"]);
    let target = text(&preview["target"]);

    renderer.render_box(&format!("Would {action} {target}"), "warning");

    let mut entries = vec![("change", text(&preview["change"]))];

    for name in ["profile", "host"] {
        if let Some(value) = preview.get(name) {
            entries.push((name, text(value)));
        }
    }

    if let Some(options) = preview["options"].as_object() {
        entries.extend(
            options
                .iter()
                .map(|(name, value)| (name.as_str(), text(value))),
        );
    }

    renderer.render_key_values(&entries);
}

/// The full names of all commands that do something, in the order of the help.
#[cfg(test)]
fn all_commands() -> Vec<String> {
    fn collect(command: &Command, path: &str, names: &mut Vec<String>) {
        for subcommand in command.get_subcommands() {
            let name = format!("{path} {}", subcommand.get_name());
            let name = name.trim_start();

            if subcommand.has_subcommands() {
                collect(subcommand, name, names);
            } else {
                names.push(name.to_string());
            }
        }
    }

    let mut names = Vec::new();
    collect(&Cli::command(), "", &mut names);

    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invocation(arguments: &[&str]) -> Invocation {
        let arguments = std::iter::once("gitfleet").chain(arguments.iter().copied());

        Invocation::new(&Cli::command().get_matches_from(arguments))
    }

    #[test]
    fn every_command_says_what_a_dry_run_does() {
        let missing: Vec<_> = all_commands()
            .into_iter()
            .filter(|name| effect_of(name).is_none())
            .collect();

        assert!(
            missing.is_empty(),
            "add these commands to `effect_of`: {missing:?}"
        );
    }

    #[test]
    fn a_command_without_a_preview_says_why() {
        let refusal = invocation(&["change", "merge", "5"]).refusal().unwrap();

        assert!(refusal.contains("gitfleet change merge"), "{refusal}");
        assert!(refusal.contains("Nothing was changed"), "{refusal}");
        assert!(invocation(&["issue", "list"]).refusal().is_none());
    }

    #[test]
    fn a_target_names_the_place_and_the_subject() {
        for (arguments, target) in [
            (
                vec!["issue", "create", "Broken", "--repo", "org/repo"],
                "org/repo issue Broken",
            ),
            (vec!["repo", "rename", "org/repo", "new"], "org/repo"),
            (vec!["repo", "create", "new"], "repo new"),
            (
                vec!["access", "team", "create", "org", "web"],
                "org team web",
            ),
            (vec!["identity", "gpg-key", "add", "armored"], "gpg-key"),
        ] {
            assert_eq!(invocation(&arguments).target(), target);
        }
    }

    #[test]
    fn addresses_lose_their_credentials() {
        for (arguments, shown) in [
            (
                vec!["repo", "clone", "https://hunter2@a.test/b/c"],
                "https://a.test/b/c",
            ),
            (vec!["config", "set", "host", "hunter2@a.test"], "a.test"),
            (
                vec![
                    "workspace",
                    "define",
                    "--name",
                    "x",
                    "--repos",
                    "gitea@me:hunter2@a.test:b/c",
                ],
                "gitea@a.test:b/c",
            ),
        ] {
            let addresses = invocation(&arguments).hidden_addresses();

            assert_eq!(addresses.len(), 1);
            assert_eq!(addresses[0].1, shown);
        }

        for arguments in [
            vec!["issue", "create", "https://hunter2@a.test"],
            vec![
                "workspace",
                "define",
                "--name",
                "x",
                "--repos",
                "gitea@a.test:b/c",
            ],
            vec!["config", "set", "other", "hunter2@a.test"],
        ] {
            assert!(invocation(&arguments).hidden_addresses().is_empty());
        }
    }

    #[test]
    fn options_do_not_show_what_can_be_a_secret() {
        for arguments in [
            vec!["secret", "set", "KEY", "hunter2"],
            vec!["variable", "set", "KEY", "hunter2"],
            vec!["config", "set", "token", "hunter2"],
            vec!["config", "set", "anything", "hunter2"],
            vec!["alias", "set", "hook", "webhook create --secret hunter2"],
            vec!["identity", "ssh-key", "add", "laptop", "hunter2"],
            vec!["identity", "gpg-key", "add", "hunter2"],
            vec![
                "webhook",
                "create",
                "--url",
                "https://a",
                "--secret",
                "hunter2",
            ],
            vec![
                "webhook",
                "create",
                "--url",
                "https://me:hunter2@a.test/hunter2",
            ],
        ] {
            let options = serde_json::to_string(&invocation(&arguments).options()).unwrap();

            assert!(!options.contains("hunter2"), "{options}");
        }

        let options = invocation(&["config", "set", "provider", "gitlab"]).options();

        assert_eq!(options["value"], "gitlab");
    }
}
