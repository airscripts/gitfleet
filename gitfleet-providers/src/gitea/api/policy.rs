use gitfleet_core::errors::{GitfleetError, UnprocessableError};
use gitfleet_core::provider::{AuthOps, PolicyOps};
use gitfleet_core::types::TagProtection;
use reqwest::Method;

use crate::gitea::client::ProviderClient;
use crate::path::repo_path;

#[derive(serde::Deserialize)]
struct WireTagProtection {
    id: u64,
    name_pattern: String,
    #[serde(default)]
    created_at: String,
}

#[derive(serde::Deserialize)]
struct WireBranch {
    #[serde(default)]
    effective_branch_protection_name: String,
}

impl WireTagProtection {
    fn normalized(self) -> TagProtection {
        TagProtection {
            identifier: self.id.to_string(),
            pattern: self.name_pattern,
            created_at: self.created_at,
        }
    }
}

impl ProviderClient {
    async fn branch_rule(
        &self,
        repo: &str,
        rule: &str,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.request_json(
            Method::GET,
            &repo_path(repo, &["branch_protections", rule]),
            None,
        )
        .await
    }
}

#[async_trait::async_trait]
impl PolicyOps for ProviderClient {
    /// A rule can also cover a branch by a pattern, such as `release/*`.
    async fn get_branch_protection(
        &self,
        repo: &str,
        branch: &str,
    ) -> Result<serde_json::Value, GitfleetError> {
        let missing = match self.branch_rule(repo, branch).await {
            Err(GitfleetError::NotFound(error)) => GitfleetError::NotFound(error),
            found => return found,
        };

        let endpoint = repo_path(repo, &["branches", branch]);

        match self
            .request_json::<WireBranch>(Method::GET, &endpoint, None)
            .await
        {
            Ok(branch) if !branch.effective_branch_protection_name.is_empty() => {
                self.branch_rule(repo, &branch.effective_branch_protection_name)
                    .await
            }
            Ok(_) | Err(GitfleetError::NotFound(_)) => Err(missing),
            Err(error) => Err(error),
        }
    }

    /// Changes no rule that exists: the command names no settings, and somebody chose those.
    async fn protect_branch(
        &self,
        repo: &str,
        branch: &str,
        input: serde_json::Value,
    ) -> Result<serde_json::Value, GitfleetError> {
        match self.branch_rule(repo, branch).await {
            Err(GitfleetError::NotFound(_)) => {}
            found => return found,
        }

        // Without `enable_push`, changes reach the branch only through a merge.
        let mut body = serde_json::json!({ "rule_name": branch });
        body[self.flavor().admin_rule_field()] = input["enforce_admins"].clone();

        self.request_json(
            Method::POST,
            &repo_path(repo, &["branch_protections"]),
            Some(body),
        )
        .await
    }

    async fn unprotect_branch(&self, repo: &str, branch: &str) -> Result<(), GitfleetError> {
        self.request(
            Method::DELETE,
            &repo_path(repo, &["branch_protections", branch]),
            None,
        )
        .await?;

        Ok(())
    }

    async fn list_tag_protection(&self, repo: &str) -> Result<Vec<TagProtection>, GitfleetError> {
        let rules: Vec<WireTagProtection> =
            self.get_all(&repo_path(repo, &["tag_protections"])).await?;

        Ok(rules
            .into_iter()
            .map(WireTagProtection::normalized)
            .collect())
    }

    /// The server wants to know who may still create such tags, and the only person that is known
    /// here is the one who asks.
    async fn create_tag_protection(
        &self,
        repo: &str,
        pattern: &str,
    ) -> Result<TagProtection, GitfleetError> {
        let login = self.get_authenticated_user().await?.user.login;

        let body = serde_json::json!({
            "name_pattern": pattern,
            "whitelist_usernames": [login],
        });

        let rule: WireTagProtection = self
            .request_json(
                Method::POST,
                &repo_path(repo, &["tag_protections"]),
                Some(body),
            )
            .await?;

        Ok(rule.normalized())
    }

    async fn delete_tag_protection(
        &self,
        repo: &str,
        identifier: &str,
    ) -> Result<(), GitfleetError> {
        let id: u64 = identifier.parse().map_err(|_| {
            GitfleetError::from(UnprocessableError::new(
                "Name the rule by its number. `gitfleet policy tag-protection list` shows it.",
            ))
        })?;

        self.request(
            Method::DELETE,
            &repo_path(repo, &["tag_protections", &id.to_string()]),
            None,
        )
        .await?;

        Ok(())
    }
}
