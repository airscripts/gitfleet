use gitfleet_core::errors::GitfleetError;
use gitfleet_core::provider::{BrowseOps, CodeOps};
use gitfleet_core::types::CodeSearchResult;

use crate::gitea::client::ProviderClient;
use crate::path::{encode_path, repo_path};

impl ProviderClient {
    /// A folder answers with a list of its entries, a file with one entry and its content.
    async fn contents(
        &self,
        repo: &str,
        path: &str,
        reference: Option<&str>,
    ) -> Result<serde_json::Value, GitfleetError> {
        let mut endpoint = repo_path(repo, &["contents"]);

        if !path.is_empty() {
            endpoint.push_str(&format!("/{}", encode_path(path)));
        }

        if let Some(reference) = reference {
            endpoint.push_str(&format!("?ref={}", urlencoding::encode(reference)));
        }

        crate::parse_json(self.get_public(&endpoint).await?).await
    }
}

#[async_trait::async_trait]
impl CodeOps for ProviderClient {
    async fn get_file_contents(
        &self,
        repo: &str,
        path: &str,
        r#ref: Option<&str>,
    ) -> Result<serde_json::Value, GitfleetError> {
        crate::decode_file_content(self.contents(repo, path, r#ref).await?)
    }

    async fn search_code(
        &self,
        query: &str,
        repo: Option<&str>,
        language: Option<&str>,
        limit: u32,
        page: Option<u32>,
    ) -> Result<Vec<CodeSearchResult>, GitfleetError> {
        self.find_code_in(query, repo, language, limit, page).await
    }
}

#[async_trait::async_trait]
impl BrowseOps for ProviderClient {
    async fn list_contents(
        &self,
        repo: &str,
        path: Option<&str>,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.contents(repo, path.unwrap_or(""), None).await
    }

    async fn file_contents(
        &self,
        repo: &str,
        path: &str,
        r#ref: Option<&str>,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.contents(repo, path, r#ref).await
    }
}
