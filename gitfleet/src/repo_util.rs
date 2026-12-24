use gitfleet_core::errors::{ConfigError, GitfleetError, UnprocessableError};
use gitfleet_core::provider::ProviderContext;
use gitfleet_core::repository::{RemoteUrl, RepositoryRef};

pub fn resolve_repo(repo: &Option<String>) -> Result<String, GitfleetError> {
    match repo {
        Some(r) => Ok(r.clone()),
        None => {
            let remote = gitfleet_core::git::get_remote_url(None)?;

            let parsed = gitfleet_core::repository::repository_ref_from_remote(&remote)?;
            let context = gitfleet_core::config::resolve_provider_context()?;

            let remote = RemoteUrl::parse(&remote)?;
            let profiles = Profiles {
                has_any: !gitfleet_core::config::list_profiles()?.is_empty(),
                has_matching: gitfleet_core::config::find_profile_for_remote(&remote)?.is_some(),
            };

            require_same_server(&parsed, &context, profiles)?;

            Ok(parsed.full_name())
        }
    }
}

/// Which profiles there are for a remote, because that decides what helps when it is refused.
#[derive(Clone, Copy)]
struct Profiles {
    has_any: bool,
    has_matching: bool,
}

/// A command talks to the server of the active profile. For a folder from another one, it would
/// change whatever has the same name there: a secret would be uploaded to it, or a release
/// deleted from it. That holds between GitHub and GitLab too, where a mirror of the same
/// name is common.
fn require_same_server(
    repository: &RepositoryRef,
    context: &ProviderContext,
    profiles: Profiles,
) -> Result<(), ConfigError> {
    let is_same = repository.provider == context.provider
        && repository.host.eq_ignore_ascii_case(&context.host);

    if is_same {
        return Ok(());
    }

    Err(ConfigError::new(format!(
        "This repository is on {} ({}), but the active profile '{}' is for {} ({}). {}, or use --repo for a repository on {}.",
        repository.host,
        repository.provider.name(),
        context.profile_name,
        context.host,
        context.provider.name(),
        way_to_switch(repository, profiles),
        context.host,
    )))
}

fn way_to_switch(repository: &RepositoryRef, profiles: Profiles) -> String {
    if profiles.has_matching {
        return "Run `gitfleet auth detect` to switch".to_string();
    }

    let provider = repository.provider;
    let login = format!(
        "gitfleet auth login --provider {} --host {} --profile {}",
        provider.name(),
        repository.host,
        repository.host,
    );

    if profiles.has_any {
        return format!("Add a profile with `{login}` and switch with `gitfleet auth detect`");
    }

    format!(
        "Add a profile with `{login}`, or run `gitfleet config set provider {}` to take the token from {}",
        provider.name(),
        provider.token_variable(),
    )
}

pub fn split_repo(repo: &str) -> Result<(&str, &str), GitfleetError> {
    repo.split_once('/').ok_or_else(|| {
        GitfleetError::from(UnprocessableError::new(
            "Repository must be in owner/repo format",
        ))
    })
}

#[cfg(test)]
mod tests {
    use gitfleet_core::provider::{ProviderId, TokenSource};

    use super::*;

    fn check(
        repository: (ProviderId, &str),
        active: (ProviderId, &str),
    ) -> Result<(), ConfigError> {
        let repository = RepositoryRef {
            provider: repository.0,
            host: repository.1.to_string(),
            namespace: "org".to_string(),
            name: "repo".to_string(),
        };

        let context = ProviderContext {
            profile_name: "work".to_string(),
            provider: active.0,
            host: active.1.to_string(),
            token: None,
            token_source: TokenSource::None,
            capabilities: vec![],
        };

        let profiles = Profiles {
            has_any: true,
            has_matching: true,
        };

        require_same_server(&repository, &context, profiles)
    }

    #[test]
    fn the_advice_fits_the_profiles_that_exist() {
        let advice = |has_any, has_matching| {
            let repository = RepositoryRef {
                provider: ProviderId::Forgejo,
                host: "codeberg.org".to_string(),
                namespace: "org".to_string(),
                name: "repo".to_string(),
            };

            way_to_switch(
                &repository,
                Profiles {
                    has_any,
                    has_matching,
                },
            )
        };

        let login = "gitfleet auth login --provider forgejo --host codeberg.org";

        assert!(!advice(true, true).contains("auth login"));

        assert!(advice(true, false).contains(login));
        assert!(advice(true, false).contains("auth detect"));
        assert!(!advice(true, false).contains("config set"));

        assert!(advice(false, false).contains(login));
        assert!(advice(false, false).contains("gitfleet config set provider forgejo"));
        assert!(advice(false, false).contains("GITFLEET_FORGEJO_TOKEN"));
        assert!(!advice(false, false).contains("auth detect"));
    }

    #[test]
    fn a_folder_of_another_server_is_refused() {
        let codeberg = (ProviderId::Forgejo, "codeberg.org");

        assert!(check(codeberg, codeberg).is_ok());

        for active in [
            (ProviderId::GitHub, "github.com"),
            (ProviderId::Forgejo, "git.example.com"),
        ] {
            let error = check(codeberg, active).unwrap_err().to_string();

            assert!(error.contains("codeberg.org (forgejo)"), "{error}");
            assert!(error.contains("gitfleet auth detect"), "{error}");
            assert!(check(active, codeberg).is_err());
        }
    }

    #[test]
    fn a_folder_of_gitlab_is_refused_with_a_github_profile() {
        let gitlab = (ProviderId::GitLab, "gitlab.com");
        let github = (ProviderId::GitHub, "github.com");

        let error = check(gitlab, github).unwrap_err().to_string();

        assert!(error.contains("gitlab.com (gitlab)"), "{error}");
        assert!(error.contains("--repo"), "{error}");
        assert!(check(github, gitlab).is_err());
        assert!(check(github, (ProviderId::GitHub, "GitHub.com")).is_ok());
    }
}
