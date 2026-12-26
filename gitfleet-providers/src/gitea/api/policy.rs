use gitfleet_core::errors::{GitfleetError, NotFoundError, UnprocessableError};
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
    name: String,
    #[serde(default)]
    protected: bool,
    /// Empty when no rule covers the branch, and for people who may not manage rules.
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

/// A rule with one of these characters is for all branches that fit it.
fn is_pattern(rule: &str) -> bool {
    rule.contains(['*', '?', '[', '{', '\\'])
}

impl ProviderClient {
    /// The rule that the server follows for a branch. Its name can be a pattern, or differ in case.
    async fn rule_in_effect(
        &self,
        repo: &str,
        branch: &str,
    ) -> Result<Option<serde_json::Value>, GitfleetError> {
        let missing = || {
            GitfleetError::from(NotFoundError::new(format!(
                "Branch '{branch}' was not found in {repo}. Nothing was changed. For a branch that does not exist yet, use a pattern such as '{branch}*'."
            )))
        };

        let endpoint = repo_path(repo, &["branches", branch]);

        let found: WireBranch = match self.request_json(Method::GET, &endpoint, None).await {
            Err(GitfleetError::NotFound(_)) => return Err(missing()),
            found => found?,
        };

        if found.name != branch {
            return Err(missing());
        }

        let rule = found.effective_branch_protection_name;

        if !rule.is_empty() {
            return self.branch_rule(repo, &rule).await.map(Some);
        }

        if found.protected {
            return Err(GitfleetError::new(format!(
                "Branch '{branch}' is protected by a rule that this token may not see."
            )));
        }

        Ok(None)
    }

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

    /// Changes nothing for a branch that a rule covers. A new rule for that branch would come before
    /// the one with the pattern, and take away what somebody chose there.
    async fn protect_branch(
        &self,
        repo: &str,
        branch: &str,
        input: serde_json::Value,
    ) -> Result<serde_json::Value, GitfleetError> {
        let existing = if is_pattern(branch) {
            match self.branch_rule(repo, branch).await {
                Err(GitfleetError::NotFound(_)) => None,
                found => Some(found?),
            }
        } else {
            self.rule_in_effect(repo, branch).await?
        };

        if let Some(mut rule) = existing {
            rule["changed"] = false.into();

            return Ok(rule);
        }

        // Between rules that cover the same branch, the servers prefer exact names and older ones.
        let has_other_rules = is_pattern(branch)
            && !self
                .get_all::<serde_json::Value>(&repo_path(repo, &["branch_protections"]))
                .await?
                .is_empty();

        // Without `enable_push`, changes reach the branch only through a merge.
        let mut body = serde_json::json!({ "rule_name": branch });
        body[self.flavor().admin_rule_field()] = input["enforce_admins"].clone();

        let mut rule: serde_json::Value = self
            .request_json(
                Method::POST,
                &repo_path(repo, &["branch_protections"]),
                Some(body),
            )
            .await?;

        if has_other_rules {
            rule["note"] =
                "An older rule stays in effect for the branches that it covers too.".into();
        }

        Ok(rule)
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
