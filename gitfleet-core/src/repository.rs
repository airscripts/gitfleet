use serde::{Deserialize, Serialize};

use crate::constants::HOST_PROVIDERS;
use crate::errors::ConfigError;
use crate::provider::ProviderId;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountRef {
    pub provider: ProviderId,
    pub host: String,
    pub profile: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepositoryRef {
    pub provider: ProviderId,
    pub host: String,
    pub namespace: String,
    pub name: String,
}

impl RepositoryRef {
    pub fn full_name(&self) -> String {
        format!("{}/{}", self.namespace, self.name)
    }

    pub fn qualified(&self) -> String {
        format!("{}@{}:{}", self.provider, self.host, self.full_name())
    }
}

/// The address of a Git remote, taken apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteUrl {
    pub is_ssh: bool,
    pub hostname: String,
    pub port: Option<u16>,
    pub path: String,
}

/// Finds the provider of a remote through the profiles first and the public hosts second. A name
/// that merely looks like that of a provider proves nothing, so it is not used.
pub fn repository_ref_from_remote(remote_url: &str) -> Result<RepositoryRef, ConfigError> {
    let remote = RemoteUrl::parse(remote_url)?;

    let (provider, host, path) = match crate::config::find_profile_for_remote(&remote)? {
        Some(found) => (found.provider, found.host, found.repository_path),
        None => {
            let provider = provider_of_host(&remote.hostname)
                .ok_or_else(|| unknown_host_error(&remote.hostname))?;

            (provider, remote.hostname, remote.path)
        }
    };

    let path = path.trim_start_matches('/');

    let path = path.strip_suffix(".git").unwrap_or(path);
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    if segments.len() < 2 {
        return Err(ConfigError::new(format!(
            "Invalid repository remote: {remote_url}"
        )));
    }

    let name = segments
        .last()
        .expect("at least two segments guaranteed by length check")
        .to_string();

    let namespace = segments[..segments.len() - 1].join("/");

    if namespace.is_empty() || name.is_empty() {
        return Err(ConfigError::new(format!(
            "Invalid repository remote: {remote_url}"
        )));
    }

    Ok(RepositoryRef {
        provider,
        host,
        namespace,
        name,
    })
}

pub fn known_provider(hostname: &str) -> Option<ProviderId> {
    HOST_PROVIDERS
        .iter()
        .find(|(host, _)| host.eq_ignore_ascii_case(hostname))
        .map(|(_, provider)| *provider)
}

fn provider_of_host(hostname: &str) -> Option<ProviderId> {
    known_provider(hostname)
        .or_else(|| crate::config::provider_of_profile_host(hostname))
        .or_else(|| {
            let context = crate::config::resolve_provider_context().ok()?;

            context
                .host
                .eq_ignore_ascii_case(hostname)
                .then_some(context.provider)
        })
}

fn unknown_host_error(hostname: &str) -> ConfigError {
    let providers: Vec<&str> = ProviderId::ALL
        .iter()
        .map(|provider| provider.name())
        .collect();

    ConfigError::new(format!(
        "Unsupported git provider host: {hostname}. If a supported provider runs there, add a profile for it: gitfleet auth login --provider <{}> --host {hostname}",
        providers.join("|")
    ))
}

impl RemoteUrl {
    pub fn parse(remote_url: &str) -> Result<Self, ConfigError> {
        let has_scheme = remote_url.contains("://");

        if !has_scheme && let Some((hostname, path)) = regex_captures_scp(remote_url) {
            return Ok(Self {
                is_ssh: true,
                hostname,
                port: None,
                path,
            });
        }

        // The address may carry a password, so it is not repeated in the error.
        let invalid = || ConfigError::new("Invalid git remote URL.");

        let url = if has_scheme {
            url::Url::parse(remote_url)
        } else {
            url::Url::parse(&format!("https://{remote_url}"))
        }
        .map_err(|_| invalid())?;

        Ok(Self {
            is_ssh: url.scheme() == "ssh",
            hostname: url.host_str().ok_or_else(invalid)?.to_string(),
            port: url.port(),
            path: url.path().to_string(),
        })
    }
}

fn regex_captures_scp(remote_url: &str) -> Option<(String, String)> {
    let re = regex::Regex::new(r"^([^@\s]+)@([^:/\s]+):(.+)$").ok()?;

    let caps = re.captures(remote_url)?;
    let user = caps.get(1)?.as_str().to_string();

    let host = caps.get(2)?.as_str().to_string();
    let path = caps.get(3)?.as_str().to_string();
    drop(user);
    Some((host, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs with these profiles, as name, provider, and host, and without those of the machine.
    fn with_profiles(profiles: &[(&str, &str, &str)], test: impl FnOnce()) {
        let dir = tempfile::tempdir().unwrap();
        let original_home = std::env::var_os("GITFLEET_HOME");
        let original_profile = std::env::var_os("GITFLEET_PROFILE");

        // SAFETY: The tests that use this serialize environment mutation with `serial_test`.
        unsafe { std::env::set_var("GITFLEET_HOME", dir.path()) };
        // SAFETY: The tests that use this serialize environment mutation with `serial_test`.
        unsafe { std::env::remove_var("GITFLEET_PROFILE") };

        for (name, provider, host) in profiles {
            let profile = crate::types::Profile {
                token: Some("token".to_string()),
                host: Some(host.to_string()),
                provider: Some(provider.to_string()),
                extra: Default::default(),
            };

            crate::config::add_profile(name, profile).unwrap();
        }

        test();

        for (name, original) in [
            ("GITFLEET_HOME", original_home),
            ("GITFLEET_PROFILE", original_profile),
        ] {
            match original {
                // SAFETY: As above.
                Some(value) => unsafe { std::env::set_var(name, value) },
                // SAFETY: As above.
                None => unsafe { std::env::remove_var(name) },
            }
        }
    }

    #[test]
    #[serial_test::serial]
    fn test_parse_https_remote() {
        with_profiles(&[], || {
            let result = repository_ref_from_remote("https://github.com/airscripts/gitfleet.git");

            assert!(result.is_ok());

            let repo = result.unwrap();

            assert_eq!(repo.provider, ProviderId::GitHub);

            assert_eq!(repo.host, "github.com");
            assert_eq!(repo.namespace, "airscripts");

            assert_eq!(repo.name, "gitfleet");
        });
    }

    #[test]
    #[serial_test::serial]
    fn test_parse_scp_remote() {
        with_profiles(&[], || {
            let result = repository_ref_from_remote("git@github.com:airscripts/gitfleet.git");

            assert!(result.is_ok());

            let repo = result.unwrap();

            assert_eq!(repo.provider, ProviderId::GitHub);

            assert_eq!(repo.host, "github.com");
            assert_eq!(repo.namespace, "airscripts");

            assert_eq!(repo.name, "gitfleet");
        });
    }

    #[test]
    #[serial_test::serial]
    fn test_parse_without_git_suffix() {
        with_profiles(&[], || {
            let result = repository_ref_from_remote("https://github.com/airscripts/gitfleet");

            assert!(result.is_ok());

            let repo = result.unwrap();

            assert_eq!(repo.name, "gitfleet");
        });
    }

    #[test]
    fn test_invalid_remote() {
        assert!(RemoteUrl::parse("https://").is_err());
    }

    #[test]
    #[serial_test::serial]
    fn test_parse_configured_enterprise_remote() {
        with_profiles(&[("enterprise", "github", "github.example.com")], || {
            let result =
                repository_ref_from_remote("https://github.example.com/enterprise/project.git")
                    .unwrap();

            assert_eq!(result.provider, ProviderId::GitHub);
            assert_eq!(result.host, "github.example.com");
            assert_eq!(result.full_name(), "enterprise/project");
        });
    }

    #[test]
    #[serial_test::serial]
    fn a_server_under_a_path_keeps_that_path_out_of_the_name() {
        let profiles = [("home", "forgejo", "http://git.example.com:3000/git")];

        with_profiles(&profiles, || {
            for remote in [
                "http://git.example.com:3000/git/org/repo.git",
                "git@git.example.com:org/repo.git",
                "ssh://git@git.example.com:2222/org/repo.git",
            ] {
                let found = repository_ref_from_remote(remote).unwrap();

                assert_eq!(found.provider, ProviderId::Forgejo, "{remote}");
                assert_eq!(found.host, "http://git.example.com:3000/git", "{remote}");
                assert_eq!(found.full_name(), "org/repo", "{remote}");
            }
        });
    }

    #[test]
    #[serial_test::serial]
    fn the_public_servers_are_known_without_a_profile() {
        with_profiles(&[], || {
            let provider = |remote| repository_ref_from_remote(remote).unwrap().provider;

            assert_eq!(
                provider("https://codeberg.org/org/repo.git"),
                ProviderId::Forgejo
            );
            assert_eq!(provider("git@gitea.com:org/repo.git"), ProviderId::Gitea);
        });
    }

    #[test]
    #[serial_test::serial]
    fn an_unknown_server_is_not_guessed_from_its_name() {
        with_profiles(&[("home", "gitea", "git.example.com:8443")], || {
            for remote in [
                "https://gitea.example.com/org/repo.git",
                "https://codeberg.org.example.com/org/repo.git",
                "https://git.example.com/org/repo.git",
            ] {
                let error = repository_ref_from_remote(remote).unwrap_err().to_string();

                assert!(
                    error.starts_with("Unsupported git provider host:"),
                    "{error}"
                );
                assert!(error.contains("gitfleet auth login --provider"), "{error}");
            }
        });
    }

    #[test]
    #[serial_test::serial]
    fn two_servers_on_one_hostname_are_told_apart_or_asked_for() {
        let profiles = [
            ("away", "github", "github.com"),
            ("old", "gitea", "git.example.com"),
            ("new", "forgejo", "git.example.com:8443"),
        ];

        with_profiles(&profiles, || {
            let by_port =
                repository_ref_from_remote("https://git.example.com:8443/org/repo").unwrap();

            assert_eq!(by_port.provider, ProviderId::Forgejo);

            let ssh = "git@git.example.com:org/repo.git";
            let error = repository_ref_from_remote(ssh).unwrap_err().to_string();

            assert!(error.contains("new, old"), "{error}");

            crate::config::set_active_profile("old").unwrap();

            let selected = repository_ref_from_remote(ssh).unwrap();

            assert_eq!(selected.provider, ProviderId::Gitea);
        });
    }

    #[test]
    fn a_broken_remote_does_not_repeat_its_password() {
        let error = RemoteUrl::parse("https://user:secret@:port/org/repo").unwrap_err();

        assert!(!error.to_string().contains("secret"));
    }
}
