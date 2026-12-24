use gitfleet_core::errors::GitfleetError;
use gitfleet_core::provider::RawApiOps;
use reqwest::{Method, StatusCode};

use crate::gitea::client::ProviderClient;

impl ProviderClient {
    /// Many changes answer without content, not only deletions.
    async fn raw(
        &self,
        method: Method,
        endpoint: &str,
        body: Option<serde_json::Value>,
    ) -> Result<serde_json::Value, GitfleetError> {
        let is_deletion = method == Method::DELETE;
        let response = self.request(method, endpoint, body).await?;

        if response.status() == StatusCode::NO_CONTENT {
            let status = if is_deletion { "deleted" } else { "done" };

            return Ok(serde_json::json!({ "status": status }));
        }

        crate::parse_json(response).await
    }
}

#[async_trait::async_trait]
impl RawApiOps for ProviderClient {
    async fn raw_get(&self, endpoint: &str) -> Result<serde_json::Value, GitfleetError> {
        self.raw(Method::GET, endpoint, None).await
    }

    async fn raw_post(
        &self,
        endpoint: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.raw(Method::POST, endpoint, Some(body)).await
    }

    async fn raw_put(
        &self,
        endpoint: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.raw(Method::PUT, endpoint, Some(body)).await
    }

    async fn raw_patch(
        &self,
        endpoint: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.raw(Method::PATCH, endpoint, Some(body)).await
    }

    async fn raw_delete(&self, endpoint: &str) -> Result<serde_json::Value, GitfleetError> {
        self.raw(Method::DELETE, endpoint, None).await
    }
}
