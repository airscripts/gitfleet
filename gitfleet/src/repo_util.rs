use gitfleet_core::errors::{ConfigError, GitfleetError, UnprocessableError};
use gitfleet_core::provider::ProviderContext;
use gitfleet_core::repository::RepositoryRef;

pub fn resolve_repo(repo: &Option<String>) -> Result<String, GitfleetError> {
    match repo {
        Some(r) => Ok(r.clone()),
        None => {
            let remote = gitfleet_core::git::get_remote_url(None)?;

            let parsed = gitfleet_core::repository::repository_ref_from_remote(&remote)?;
            let context = gitfleet_core::config::resolve_provider_context()?;

            require_same_server(&parsed, &context)?;

            Ok(parsed.full_name())
        }
    }
}

/// A command talks to the server of the active profile. For a folder from another one, it would
/// change whatever has the same name there.
///
/// Between GitHub and GitLab this was never refused, and scripts may rely on it.
fn require_same_server(
    repository: &RepositoryRef,
    context: &ProviderContext,
) -> Result<(), ConfigError> {
    let is_same = repository.provider == context.provider
        && repository.host.eq_ignore_ascii_case(&context.host);

    let is_checked =
        repository.provider.has_server_address() || context.provider.has_server_address();

    if is_same || !is_checked {
        return Ok(());
    }

    Err(ConfigError::new(format!(
        "This repository is on {} ({}), but the active profile '{}' is for {} ({}). Run `gitfleet auth detect` to switch, or choose a repository with --repo.",
        repository.host,
        repository.provider.name(),
        context.profile_name,
        context.host,
        context.provider.name(),
    )))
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

        require_same_server(&repository, &context)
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
    fn a_folder_of_gitlab_still_works_with_a_github_profile() {
        let gitlab = (ProviderId::GitLab, "gitlab.com");

        assert!(check(gitlab, (ProviderId::GitHub, "github.com")).is_ok());
    }
}
