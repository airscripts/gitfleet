use gitfleet_core::errors::GitfleetError;

use crate::github::client::ProviderClient;
use crate::path::repo_path;

pub struct StatusApi;

impl StatusApi {
    pub async fn get_combined_status(
        client: &ProviderClient,
        repo: &str,
        r#ref: &str,
    ) -> Result<serde_json::Value, GitfleetError> {
        let endpoint = repo_path(repo, &["commits", r#ref, "status"]);

        let data: serde_json::Value = client.get_whole(&endpoint).await?;

        Ok(data)
    }

    pub async fn list_statuses(
        client: &ProviderClient,
        repo: &str,
        r#ref: &str,
    ) -> Result<serde_json::Value, GitfleetError> {
        let endpoint = repo_path(repo, &["statuses", r#ref]);

        let data: serde_json::Value = client.get_whole(&endpoint).await?;

        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_status_combined_endpoint() {
        let repo = "owner/repo";
        let r#ref = "abc123";
        let endpoint = repo_path(repo, &["commits", r#ref, "status"]);

        assert_eq!(endpoint, "/repos/owner/repo/commits/abc123/status");
    }

    #[test]
    fn test_status_list_endpoint() {
        let repo = "owner/repo";
        let r#ref = "main";
        let endpoint = repo_path(repo, &["statuses", r#ref]);

        assert_eq!(endpoint, "/repos/owner/repo/statuses/main");
    }
}
