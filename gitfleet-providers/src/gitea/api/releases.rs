use gitfleet_core::errors::GitfleetError;
use gitfleet_core::provider::ReleaseOps;
use reqwest::Method;

use crate::gitea::client::ProviderClient;
use crate::path::repo_path;

#[derive(serde::Deserialize)]
struct ReleaseId {
    id: u64,
}

impl ProviderClient {
    /// Releases are changed by their ID. A tag wins, because a tag may look like a number.
    async fn release_path(&self, repo: &str, release: &str) -> Result<String, GitfleetError> {
        let by_tag = repo_path(repo, &["releases", "tags", release]);

        let id = match self.request_json(Method::GET, &by_tag, None).await {
            Ok(ReleaseId { id }) => id,
            Err(GitfleetError::NotFound(error)) => release
                .parse()
                .map_err(|_| GitfleetError::NotFound(error))?,
            Err(error) => return Err(error),
        };

        Ok(repo_path(repo, &["releases", &id.to_string()]))
    }
}

#[async_trait::async_trait]
impl ReleaseOps for ProviderClient {
    async fn list_releases(
        &self,
        repo: &str,
        limit: u32,
        page: Option<u32>,
    ) -> Result<serde_json::Value, GitfleetError> {
        let found = self
            .get_slice::<serde_json::Value>(&repo_path(repo, &["releases"]), limit, page)
            .await?;

        Ok(found.items.into())
    }

    async fn fetch_release_by_tag(
        &self,
        repo: &str,
        tag: &str,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.request_json(
            Method::GET,
            &repo_path(repo, &["releases", "tags", tag]),
            None,
        )
        .await
    }

    async fn create_release(
        &self,
        repo: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.request_json(Method::POST, &repo_path(repo, &["releases"]), Some(body))
            .await
    }

    async fn update_release(
        &self,
        repo: &str,
        release: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, GitfleetError> {
        let endpoint = self.release_path(repo, release).await?;

        self.request_json(Method::PATCH, &endpoint, Some(body))
            .await
    }

    async fn delete_release(&self, repo: &str, release: &str) -> Result<(), GitfleetError> {
        let endpoint = self.release_path(repo, release).await?;

        self.request(Method::DELETE, &endpoint, None).await?;

        Ok(())
    }
}
