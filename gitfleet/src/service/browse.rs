use gitfleet_core::errors::GitfleetError;
use gitfleet_core::output::Renderer;
use gitfleet_core::provider::{GitProvider, ProviderId};

pub async fn open(
    provider: &dyn GitProvider,
    renderer: &Renderer,
    host: &str,
    repo: &str,
    path: Option<&str>,
) -> Result<(), GitfleetError> {
    let url = page_url(provider.id(), host, repo, path);

    if renderer.is_json() {
        renderer.write_result(&serde_json::json!({ "url": url }));
    } else {
        renderer.write_value(&url);
    }

    Ok(())
}

fn page_url(provider: ProviderId, host: &str, repo: &str, path: Option<&str>) -> String {
    let base = format!("{}/{repo}", gitfleet_core::server::web_url(host));

    let Some(path) = path else {
        return base;
    };

    let file_route = match provider {
        ProviderId::GitHub | ProviderId::GitLab => "blob/main",
        ProviderId::Forgejo | ProviderId::Gitea => "src/branch/main",
    };

    format!("{base}/{file_route}/{path}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_has_the_address_of_its_provider() {
        assert_eq!(
            page_url(
                ProviderId::GitHub,
                "github.com",
                "org/repo",
                Some("README.md")
            ),
            "https://github.com/org/repo/blob/main/README.md"
        );
        assert_eq!(
            page_url(
                ProviderId::Gitea,
                "http://127.0.0.1:3000/git",
                "org/repo",
                Some("README.md")
            ),
            "http://127.0.0.1:3000/git/org/repo/src/branch/main/README.md"
        );
    }
}
