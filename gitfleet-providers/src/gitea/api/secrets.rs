use gitfleet_core::errors::GitfleetError;
use gitfleet_core::provider::{SecretOps, VariableOps};
use gitfleet_core::types::{
    PublicKeyResponse, RepoSecret, RepoVariable, SecretListResponse, VariableListResponse,
};
use reqwest::Method;

use crate::gitea::client::ProviderClient;
use crate::path::repo_path;

#[derive(serde::Deserialize)]
struct WireSecret {
    name: String,
    #[serde(default)]
    created_at: String,
    description: Option<String>,
}

#[derive(serde::Deserialize)]
struct WireVariable {
    name: String,
    description: Option<String>,
}

fn secret_path(owner: &str, repo: &str, parts: &[&str]) -> String {
    action_path(owner, repo, "secrets", parts)
}

fn variable_path(owner: &str, repo: &str, parts: &[&str]) -> String {
    action_path(owner, repo, "variables", parts)
}

fn action_path(owner: &str, repo: &str, kind: &str, parts: &[&str]) -> String {
    let mut path = vec!["actions", kind];

    path.extend(parts);

    repo_path(&format!("{owner}/{repo}"), &path)
}

/// Gitea empties the description of an entry when a change does not repeat it.
fn keep_description(body: &mut serde_json::Value, description: Option<String>) {
    if let Some(description) = description.filter(|description| !description.is_empty()) {
        body["description"] = description.into();
    }
}

#[async_trait::async_trait]
impl SecretOps for ProviderClient {
    async fn list_repo_secrets(
        &self,
        owner: &str,
        repo: &str,
    ) -> Result<SecretListResponse<RepoSecret>, GitfleetError> {
        let secrets: Vec<WireSecret> = self.get_all(&secret_path(owner, repo, &[])).await?;

        Ok(SecretListResponse {
            total_count: secrets.len() as u64,
            secrets: secrets
                .into_iter()
                .map(|secret| RepoSecret {
                    name: secret.name,
                    created_at: secret.created_at,
                    updated_at: String::new(),
                })
                .collect(),
        })
    }

    async fn get_repo_public_key(
        &self,
        _owner: &str,
        _repo: &str,
    ) -> Result<PublicKeyResponse, GitfleetError> {
        Err(self.flavor().unsupported("a public key for secrets"))
    }

    async fn set_repo_secret(
        &self,
        _owner: &str,
        _repo: &str,
        _name: &str,
        _encrypted_value: &str,
        _key_id: &str,
    ) -> Result<(), GitfleetError> {
        Err(self.flavor().unsupported("an encrypted secret"))
    }

    /// These servers take the value as it is, protected by the connection, and encrypt it
    /// themselves.
    async fn store_repo_secret(
        &self,
        owner: &str,
        repo: &str,
        name: &str,
        value: &str,
    ) -> Result<(), GitfleetError> {
        let mut body = serde_json::json!({ "data": value });

        if self.flavor().describes_secrets() {
            let secrets: Vec<WireSecret> = self.get_all(&secret_path(owner, repo, &[])).await?;

            // The server writes all names in capitals.
            let current = secrets
                .into_iter()
                .find(|secret| secret.name.eq_ignore_ascii_case(name));

            keep_description(&mut body, current.and_then(|secret| secret.description));
        }

        self.request_with_secret(
            Method::PUT,
            &secret_path(owner, repo, &[name]),
            Some(body),
            value,
        )
        .await?;

        Ok(())
    }

    async fn delete_repo_secret(
        &self,
        owner: &str,
        repo: &str,
        name: &str,
    ) -> Result<(), GitfleetError> {
        self.request(Method::DELETE, &secret_path(owner, repo, &[name]), None)
            .await?;

        Ok(())
    }
}

#[async_trait::async_trait]
impl VariableOps for ProviderClient {
    /// People keep in variables what belongs in secrets, so the values stay out of the output.
    async fn list_repo_variables(
        &self,
        owner: &str,
        repo: &str,
    ) -> Result<VariableListResponse<RepoVariable>, GitfleetError> {
        let variables: Vec<WireVariable> = self.get_all(&variable_path(owner, repo, &[])).await?;

        Ok(VariableListResponse {
            total_count: variables.len() as u64,
            variables: variables
                .into_iter()
                .map(|variable| RepoVariable {
                    name: variable.name,
                    created_at: String::new(),
                    updated_at: String::new(),
                    value: None,
                })
                .collect(),
        })
    }

    async fn set_repo_variable(
        &self,
        owner: &str,
        repo: &str,
        name: &str,
        value: &str,
    ) -> Result<(), GitfleetError> {
        let endpoint = variable_path(owner, repo, &[name]);
        let mut body = serde_json::json!({ "value": value });

        let method = match self
            .request_json::<WireVariable>(Method::GET, &endpoint, None)
            .await
        {
            Ok(current) => {
                keep_description(&mut body, current.description);

                Method::PUT
            }
            Err(GitfleetError::NotFound(_)) => Method::POST,
            Err(error) => return Err(error),
        };

        self.request_with_secret(method, &endpoint, Some(body), value)
            .await?;

        Ok(())
    }

    async fn delete_repo_variable(
        &self,
        owner: &str,
        repo: &str,
        name: &str,
    ) -> Result<(), GitfleetError> {
        self.request(Method::DELETE, &variable_path(owner, repo, &[name]), None)
            .await?;

        Ok(())
    }
}
