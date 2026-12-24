use std::path::Path;

use clap::{Subcommand, ValueEnum};
use gitfleet_core::errors::{ConfigError, GitfleetError, TokenRequiredError};
use gitfleet_core::provider::{ProviderContext, ProviderId, TokenSource};
use gitfleet_core::repository::RemoteUrl;
use gitfleet_core::server::ServerAddress;
use gitfleet_core::types::AuthStatus;
use gitfleet_providers::ProviderRegistry;

use crate::app::App;

const MASK_SHOWS_AT_MOST: usize = 12;
const MASK_SUFFIX_LENGTH: usize = 4;

// Never more than a quarter of the token: a fixed twelve characters would give away most
// of a short one.
fn mask_token(token: &str) -> String {
    let characters: Vec<char> = token.chars().collect();
    let shown = (characters.len() / 4).min(MASK_SHOWS_AT_MOST);

    if shown <= MASK_SUFFIX_LENGTH {
        return "*".repeat(characters.len());
    }

    let prefix_length = shown - MASK_SUFFIX_LENGTH;
    let suffix_start = characters.len() - MASK_SUFFIX_LENGTH;

    let prefix: String = characters[..prefix_length].iter().collect();
    let suffix: String = characters[suffix_start..].iter().collect();

    format!("{prefix}...{suffix}")
}

fn shell_quote(value: &Path) -> String {
    let value = value.to_string_lossy();

    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Other hosts of Forgejo and Gitea have to be named with `--provider`: a token is not sent
/// somewhere because of a guess.
fn provider_of_login(host: Option<&str>) -> ProviderId {
    let Some(host) = host else {
        return ProviderId::GitHub;
    };

    let known = ServerAddress::parse(host)
        .ok()
        .and_then(|address| gitfleet_core::repository::known_provider(address.hostname()));

    match known {
        Some(provider) => provider,
        None if host.contains("gitlab") => ProviderId::GitLab,
        None => ProviderId::GitHub,
    }
}

/// Git asks for a login with the scheme, the hostname, and the port, so the path is left out.
fn setup_git_server(
    host: Option<&str>,
    default_host: &str,
) -> Result<ServerAddress, GitfleetError> {
    ServerAddress::parse(host.unwrap_or(default_host)).map_err(GitfleetError::from)
}

fn token_source_label(source: TokenSource) -> &'static str {
    match source {
        TokenSource::Environment => "environment",
        TokenSource::Profile => "profile",
        TokenSource::None => "none",
    }
}

async fn validate_auth_context(
    profile_name: &str,
    provider: ProviderId,
    host: &str,
    token: &str,
) -> Result<AuthStatus, GitfleetError> {
    let context = ProviderContext {
        profile_name: profile_name.to_string(),
        provider,
        host: host.to_string(),
        token: Some(token.to_string()),
        token_source: TokenSource::Profile,
        capabilities: Vec::new(),
    };

    let registry = ProviderRegistry::with_context(&context);
    let provider = registry.get(provider)?;
    let auth = provider
        .auth_ops()
        .ok_or_else(|| GitfleetError::new("Provider does not support authentication status."))?;

    auth.get_authenticated_user().await
}

async fn validate_active_auth(app: &App) -> Result<AuthStatus, GitfleetError> {
    let auth = app
        .provider()?
        .auth_ops()
        .ok_or_else(|| GitfleetError::new("Provider does not support authentication status."))?;

    auth.get_authenticated_user().await
}

#[derive(Clone, Debug, ValueEnum)]
pub enum ProviderArg {
    #[value(name = "github")]
    GitHub,

    #[value(name = "gitlab")]
    GitLab,

    #[value(name = "forgejo")]
    Forgejo,

    #[value(name = "gitea")]
    Gitea,
}

impl ProviderArg {
    fn id(&self) -> ProviderId {
        match self {
            Self::GitHub => ProviderId::GitHub,
            Self::GitLab => ProviderId::GitLab,
            Self::Forgejo => ProviderId::Forgejo,
            Self::Gitea => ProviderId::Gitea,
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum AuthCommand {
    #[command(about = "Authenticate with a provider token.")]
    Login {
        #[arg(long)]
        host: Option<String>,

        #[arg(long, value_enum)]
        provider: Option<ProviderArg>,

        #[arg(long, default_value = "default")]
        profile: String,
    },

    #[command(about = "Remove stored credentials.")]
    Logout {
        #[arg(long)]
        yes: bool,

        #[arg(long)]
        profile: Option<String>,
    },

    #[command(about = "Show authentication status.")]
    Status {
        #[arg(long)]
        show_token: bool,

        #[arg(long)]
        capabilities: bool,
    },

    #[command(about = "Print the current token.")]
    Token {
        #[arg(long)]
        raw: bool,
    },

    #[command(about = "List all configured profiles.")]
    List,

    #[command(about = "Switch the active profile.")]
    Switch { name: Option<String> },

    #[command(about = "Detect the profile for the current repository.")]
    Detect,

    #[command(about = "Configure git to use gitfleet as credential helper.")]
    SetupGit {
        #[arg(long)]
        host: Option<String>,
    },
}

pub async fn run(cmd: AuthCommand, app: &App) -> Result<(), GitfleetError> {
    match cmd {
        AuthCommand::Login {
            host,
            provider,
            profile,
        } => {
            let provider = provider
                .map(|provider| provider.id())
                .unwrap_or_else(|| provider_of_login(host.as_deref()));

            let host = gitfleet_core::config::normalize_provider_host(
                provider,
                host.as_deref().unwrap_or(provider.default_host()),
            )?;

            let provider_name = provider.name();

            let token = gitfleet_core::prompt::prompt_password("Enter provider token:")?;
            let token = token.trim().to_string();

            if token.is_empty() {
                return Err(GitfleetError::from(TokenRequiredError::new(
                    gitfleet_core::constants::ERROR_AUTH_NO_TOKEN,
                    vec![],
                )));
            }

            let status = validate_auth_context(&profile, provider, &host, &token).await?;

            gitfleet_core::config::add_profile(
                &profile,
                gitfleet_core::types::Profile {
                    token: Some(token),
                    host: Some(host.clone()),
                    provider: Some(provider_name.to_string()),
                    extra: Default::default(),
                },
            )?;

            if app.renderer().is_json() {
                app.renderer().write_result(&serde_json::json!({
                    "profile": profile,
                    "provider": provider_name,
                    "host": host,
                    "saved": true,
                    "user": status.user,
                    "scopes": status.scopes,
                }));
            } else {
                app.renderer().write_blank_line();
                app.renderer().render_indented_summary(
                    "Authentication Validated",
                    &[
                        ("Profile", profile),
                        ("Provider", provider_name.to_string()),
                        ("Host", host),
                        ("User", status.user.login),
                        ("Saved", "true".to_string()),
                    ],
                    2,
                );
            }

            Ok(())
        }

        AuthCommand::Logout { yes, profile } => {
            let target = profile
                .as_deref()
                .map(|name| format!("profile '{name}'"))
                .unwrap_or_else(|| "all stored credentials".to_string());

            gitfleet_core::prompt::confirm_destructive(
                &format!("Remove {target}?"),
                app.renderer().mode(),
                app.renderer().yes() || yes,
            )?;

            if let Some(profile) = profile {
                gitfleet_core::config::remove_profile(&profile)?;
            } else {
                gitfleet_core::config::clear_credentials()?;
            }

            app.renderer()
                .render_success_box("Credentials removed", &target);

            Ok(())
        }

        AuthCommand::Status {
            show_token,
            capabilities,
        } => {
            let profiles = gitfleet_core::config::list_profiles()?;

            let active_validation = if app.has_token() {
                validate_active_auth(app).await.map(Some)
            } else {
                Err(GitfleetError::from(TokenRequiredError::new(
                    gitfleet_core::constants::ERROR_AUTH_NO_TOKEN,
                    vec![],
                )))
            };

            let validation_ok = active_validation.is_ok();
            let validation_error = active_validation.as_ref().err().map(ToString::to_string);
            let authenticated_user = active_validation
                .as_ref()
                .ok()
                .and_then(|status| status.as_ref())
                .map(|status| status.user.clone());
            let authenticated_scopes = active_validation
                .as_ref()
                .ok()
                .and_then(|status| status.as_ref())
                .map(|status| status.scopes.clone())
                .unwrap_or_default();

            if capabilities {
                let capability_names: Vec<String> =
                    app.capabilities().iter().map(ToString::to_string).collect();

                let status = serde_json::json!({
                    "profile": app.profile_name(),
                    "provider": app.provider_id().to_string(),
                    "host": app.provider_host(),
                    "token_source": token_source_label(app.token_source()),
                    "token_configured": app.has_token(),
                    "valid": validation_ok,
                    "user": authenticated_user,
                    "scopes": authenticated_scopes,
                    "error": validation_error,
                    "capabilities": capability_names,
                });

                if app.renderer().is_json() {
                    app.renderer().write_result(&status);
                } else {
                    let rows: Vec<serde_json::Value> = status["capabilities"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                        .into_iter()
                        .map(|capability| {
                            serde_json::json!({
                                "CAPABILITY": capability,
                            })
                        })
                        .collect();

                    app.renderer().render_summary(
                        "Active Provider",
                        &[
                            ("Profile", app.profile_name().to_string()),
                            ("Provider", app.provider_id().to_string()),
                            ("Host", app.provider_host().to_string()),
                            (
                                "Token Source",
                                token_source_label(app.token_source()).to_string(),
                            ),
                            ("Token Configured", app.has_token().to_string()),
                            ("Valid", validation_ok.to_string()),
                            (
                                "User",
                                status["user"]["login"]
                                    .as_str()
                                    .unwrap_or("(not authenticated)")
                                    .to_string(),
                            ),
                        ],
                    );
                    app.renderer().render_table_titled(
                        &rows,
                        Some("No capabilities reported."),
                        Some("Capabilities"),
                        Some(&["CAPABILITY"]),
                    );
                }

                if let Err(error) = active_validation {
                    return Err(error);
                }

                return Ok(());
            }

            if app.renderer().is_json() {
                let json_profiles: Vec<serde_json::Value> = profiles
                    .iter()
                    .map(|p| {
                        let token_display = if show_token && p.has_token {
                            let t = gitfleet_core::config::get_profile(&p.name)
                                .ok()
                                .flatten()
                                .and_then(|profile| profile.token)
                                .unwrap_or_default();

                            Some(mask_token(&t))
                        } else {
                            None
                        };

                        serde_json::json!({
                            "name": p.name,
                            "active": p.active,
                            "has_token": p.has_token,
                            "token": token_display,
                        })
                    })
                    .collect();

                let json = serde_json::json!({
                    "active": {
                        "profile": app.profile_name(),
                        "provider": app.provider_id().to_string(),
                        "host": app.provider_host(),
                        "token_source": token_source_label(app.token_source()),
                        "token_configured": app.has_token(),
                        "valid": validation_ok,
                        "user": authenticated_user,
                        "scopes": authenticated_scopes,
                        "error": validation_error,
                    },
                    "profiles": json_profiles,
                });

                app.renderer().write_result(&json);
            } else {
                let rows: Vec<serde_json::Value> = profiles
                    .iter()
                    .map(|p| {
                        if show_token {
                            let token_display = if p.has_token {
                                let t = gitfleet_core::config::get_profile(&p.name)
                                    .ok()
                                    .flatten()
                                    .and_then(|profile| profile.token)
                                    .unwrap_or_default();

                                mask_token(&t)
                            } else {
                                "-".to_string()
                            };

                            serde_json::json!({
                                "NAME": p.name,
                                "ACTIVE": p.active,
                                "HAS TOKEN": p.has_token,
                                "TOKEN": token_display,
                            })
                        } else {
                            serde_json::json!({
                                "NAME": p.name,
                                "ACTIVE": p.active,
                                "HAS TOKEN": p.has_token,
                            })
                        }
                    })
                    .collect();

                let columns = if show_token {
                    Some(&["NAME", "ACTIVE", "HAS TOKEN", "TOKEN"][..])
                } else {
                    Some(&["NAME", "ACTIVE", "HAS TOKEN"][..])
                };

                app.renderer().render_indented_summary(
                    "Active Authentication",
                    &[
                        ("Profile", app.profile_name().to_string()),
                        ("Provider", app.provider_id().to_string()),
                        ("Host", app.provider_host().to_string()),
                        (
                            "Token Source",
                            token_source_label(app.token_source()).to_string(),
                        ),
                        ("Token Configured", app.has_token().to_string()),
                        ("Valid", validation_ok.to_string()),
                        (
                            "User",
                            authenticated_user
                                .as_ref()
                                .map(|user| user.login.clone())
                                .unwrap_or_else(|| "(not authenticated)".to_string()),
                        ),
                    ],
                    2,
                );

                app.renderer().render_table_titled(
                    &rows,
                    Some("No profiles found."),
                    Some("Profiles"),
                    columns,
                );

                if active_validation.is_err() {
                    app.renderer().write_blank_line();
                }
            }

            active_validation.map(|_| ())
        }

        AuthCommand::Token { raw } => {
            let token = gitfleet_core::config::get_token()?;

            if raw {
                app.renderer().write_value(&token);
            } else {
                app.renderer().write_value(&mask_token(&token));
            }

            Ok(())
        }

        AuthCommand::List => {
            let profiles = gitfleet_core::config::list_profiles()?;

            if app.renderer().is_json() {
                app.renderer()
                    .write_result(&serde_json::to_value(&profiles).unwrap_or_default());
            } else {
                let rows: Vec<serde_json::Value> = profiles
                    .iter()
                    .map(|p| {
                        serde_json::json!({
                            "NAME": p.name,
                            "ACTIVE": p.active,
                            "HAS TOKEN": p.has_token,
                        })
                    })
                    .collect();

                app.renderer().render_table_titled(
                    &rows,
                    Some("No profiles found."),
                    Some("Profiles"),
                    Some(&["NAME", "ACTIVE", "HAS TOKEN"]),
                );
            }

            Ok(())
        }

        AuthCommand::Switch { name } => {
            let profile_name = match name {
                Some(n) => n,
                None => gitfleet_core::prompt::prompt_text("Profile name?")?,
            };

            gitfleet_core::config::set_active_profile(&profile_name)?;

            app.renderer()
                .write_value(&format!("Switched to profile '{profile_name}'."));

            Ok(())
        }

        AuthCommand::Detect => {
            let remote_url = gitfleet_core::git::get_remote_url(None)?;
            let host = gitfleet_core::git::get_remote_host(&remote_url)?;
            let remote = RemoteUrl::parse(&remote_url)?;

            let profile = match gitfleet_core::config::find_profile_for_remote(&remote)? {
                Some(found) => found.name,
                None => gitfleet_core::config::find_profile_by_hostname(&host)
                    .map(|(name, _)| name)
                    .ok_or_else(|| {
                        ConfigError::new(format!("No profile configured for host \"{host}\"."))
                    })?,
            };

            gitfleet_core::config::set_active_profile(&profile)?;

            app.renderer()
                .write_value(&format!("Switched to profile '{profile}' for {host}."));

            Ok(())
        }

        AuthCommand::SetupGit { host } => {
            let server = setup_git_server(host.as_deref(), app.provider_host())?;
            let host_str = server.to_string();

            let token = gitfleet_core::config::get_token_for_host(&host_str);

            if token.is_none() {
                return Err(GitfleetError::from(TokenRequiredError::new(
                    "No token found. Run `gitfleet auth login` first.",
                    vec![],
                )));
            }

            let exe = std::env::current_exe().map_err(|e| {
                GitfleetError::new(format!("Failed to determine gitfleet executable path: {e}"))
            })?;

            let helper = format!("!{} git-credential", shell_quote(&exe));

            let scope = format!("credential.{}.helper", server.origin());

            gitfleet_core::dry_run::guard(|| format!("git config --global {scope} {helper}"))?;

            let status = std::process::Command::new("git")
                .args(["config", "--global", &scope, &helper])
                .status()
                .map_err(|e| GitfleetError::new(format!("Failed to run git config: {e}")))?;

            if !status.success() {
                return Err(GitfleetError::new(
                    "Failed to configure git credential helper.",
                ));
            }

            app.renderer().render_success_box(
                "Git configured",
                &format!("Credential helper set for {host_str}."),
            );

            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use gitfleet_core::provider::ProviderId;

    use super::{mask_token, provider_of_login, setup_git_server, shell_quote};

    #[test]
    fn mask_token_keeps_the_ends_of_a_long_token() {
        let token = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";

        assert_eq!(mask_token(token), "ghp_ab...6789");
        assert_eq!(mask_token(&"a".repeat(200)), "aaaaaaaa...aaaa");
    }

    #[test]
    fn mask_token_handles_multibyte_characters() {
        let masked = mask_token("токен-с-юникодом-и-ещё-длиннее");

        assert_eq!(masked, "ток...ннее");
    }

    #[test]
    fn mask_token_shows_at_most_a_quarter() {
        for length in 0..=64 {
            let token = "x".repeat(length);
            let shown = mask_token(&token).matches('x').count();

            assert!(shown * 4 <= length, "{shown} of {length}");
        }
    }

    #[test]
    fn mask_token_redacts_short_tokens_completely() {
        assert_eq!(mask_token("short"), "*****");
        assert_eq!(mask_token("abcdefghijklmnop"), "*".repeat(16));
        assert_eq!(mask_token(""), "");
    }

    #[test]
    fn shell_quote_protects_paths_for_git_helpers() {
        let quoted = shell_quote(std::path::Path::new("/tmp/git fleet/it's"));

        assert_eq!(quoted, "'/tmp/git fleet/it'\\''s'");
    }

    #[test]
    fn setup_git_asks_for_the_server_without_its_path() {
        let origin = |host| setup_git_server(host, "gitlab.com").unwrap().origin();

        assert_eq!(origin(Some(" GitHub.COM/")), "https://github.com");
        assert_eq!(origin(None), "https://gitlab.com");
        assert_eq!(
            origin(Some("http://git.example.com:3000/git")),
            "http://git.example.com:3000"
        );
    }

    #[test]
    fn a_login_only_assumes_forgejo_and_gitea_for_their_public_servers() {
        let cases = [
            (None, ProviderId::GitHub),
            (Some("codeberg.org"), ProviderId::Forgejo),
            (Some("https://Gitea.com/"), ProviderId::Gitea),
            (Some("gitlab.example.com"), ProviderId::GitLab),
            (Some("gitea.example.com"), ProviderId::GitHub),
            (Some("codeberg.org.example.com"), ProviderId::GitHub),
        ];

        for (host, expected) in cases {
            assert_eq!(provider_of_login(host), expected, "{host:?}");
        }
    }
}
