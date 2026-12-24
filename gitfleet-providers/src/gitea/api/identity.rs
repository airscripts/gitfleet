use gitfleet_core::errors::GitfleetError;
use gitfleet_core::provider::IdentityOps;
use gitfleet_core::types::{GpgKeySummary, SshKeySummary};
use reqwest::Method;

use crate::gitea::client::ProviderClient;

#[derive(serde::Deserialize)]
struct WireGpgKey {
    id: u64,
    key_id: String,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    emails: Option<Vec<WireGpgEmail>>,
}

#[derive(serde::Deserialize)]
struct WireGpgEmail {
    email: String,
}

impl WireGpgKey {
    /// These keys have no name of their own, so the first address in them stands in for it.
    fn summary(self) -> GpgKeySummary {
        let name = self
            .emails
            .unwrap_or_default()
            .into_iter()
            .next()
            .map(|entry| entry.email)
            .unwrap_or_else(|| self.key_id.clone());

        GpgKeySummary {
            id: self.id,
            name,
            key_id: self.key_id,
            created_at: self.created_at.unwrap_or_default(),
        }
    }
}

#[async_trait::async_trait]
impl IdentityOps for ProviderClient {
    async fn list_ssh_keys(&self) -> Result<Vec<SshKeySummary>, GitfleetError> {
        self.get_all("/user/keys").await
    }

    async fn add_ssh_key(&self, title: &str, key: &str) -> Result<SshKeySummary, GitfleetError> {
        let body = serde_json::json!({ "title": title, "key": key });

        self.request_json(Method::POST, "/user/keys", Some(body))
            .await
    }

    async fn delete_ssh_key(&self, key_id: u64) -> Result<(), GitfleetError> {
        self.request(Method::DELETE, &format!("/user/keys/{key_id}"), None)
            .await?;

        Ok(())
    }

    async fn list_gpg_keys(&self) -> Result<Vec<GpgKeySummary>, GitfleetError> {
        let keys: Vec<WireGpgKey> = self.get_all("/user/gpg_keys").await?;

        Ok(keys.into_iter().map(WireGpgKey::summary).collect())
    }

    async fn add_gpg_key(&self, armored_key: &str) -> Result<GpgKeySummary, GitfleetError> {
        let body = serde_json::json!({ "armored_public_key": armored_key });

        let key: WireGpgKey = self
            .request_json(Method::POST, "/user/gpg_keys", Some(body))
            .await?;

        Ok(key.summary())
    }

    async fn delete_gpg_key(&self, key_id: u64) -> Result<(), GitfleetError> {
        self.request(Method::DELETE, &format!("/user/gpg_keys/{key_id}"), None)
            .await?;

        Ok(())
    }
}
