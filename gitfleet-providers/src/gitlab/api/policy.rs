use gitfleet_core::errors::GitfleetError;
use gitfleet_core::types::TagProtection;

use crate::gitlab::client::ProviderClient;

fn encode_path(project: &str) -> String {
    urlencoding::encode(project).to_string()
}

/// The names of protected branches can have `*` for any text.
fn covers(rule: &str, branch: &str) -> bool {
    let Some((start, rest)) = rule.split_once('*') else {
        return rule == branch;
    };

    let Some(branch) = branch.strip_prefix(start) else {
        return false;
    };

    branch
        .char_indices()
        .map(|(index, _)| index)
        .chain([branch.len()])
        .any(|index| covers(rest, &branch[index..]))
}

pub struct PolicyApi;

impl PolicyApi {
    pub async fn get_branch_protection(
        client: &ProviderClient,
        project: &str,
        branch: &str,
    ) -> Result<serde_json::Value, GitfleetError> {
        let encoded = encode_path(project);

        let enc_branch = urlencoding::encode(branch);
        let endpoint = format!("/projects/{encoded}/protected_branches/{enc_branch}");

        let response = client
            .request_token_required(reqwest::Method::GET, &endpoint, None, None, None)
            .await?;

        let data: serde_json::Value = crate::parse_json(response)
            .await
            .map_err(|e| GitfleetError::new(format!("Failed to get branch protection: {e}")))?;

        Ok(data)
    }

    /// The rule of the branch, or else one with a pattern that covers it. GitLab lets the weakest
    /// of several rules win, so a new one next to a pattern could open the branch.
    pub async fn existing_protection(
        client: &ProviderClient,
        project: &str,
        branch: &str,
    ) -> Result<Option<serde_json::Value>, GitfleetError> {
        let endpoint = format!("/projects/{}/protected_branches", encode_path(project));

        let mut rules: Vec<serde_json::Value> = client.get_paginated(&endpoint, None, None).await?;

        let is_exact = |rule: &serde_json::Value| rule["name"] == branch;
        let is_covering = |rule: &serde_json::Value| {
            rule["name"]
                .as_str()
                .is_some_and(|name| covers(name, branch))
        };

        let position = rules
            .iter()
            .position(is_exact)
            .or_else(|| rules.iter().position(is_covering));

        Ok(position.map(|index| rules.swap_remove(index)))
    }

    pub async fn protect_branch(
        client: &ProviderClient,
        project: &str,
        branch: &str,
        input: serde_json::Value,
    ) -> Result<serde_json::Value, GitfleetError> {
        let encoded = encode_path(project);

        let endpoint = format!("/projects/{encoded}/protected_branches");
        let _ = input;
        let body = serde_json::json!({
            "name": branch,
            "push_access_level": 0,
            "merge_access_level": 40,
            "unprotect_access_level": 40,
        });

        let response = client
            .request_token_required(reqwest::Method::POST, &endpoint, Some(body), None, None)
            .await?;

        let data: serde_json::Value = crate::parse_json(response)
            .await
            .map_err(|e| GitfleetError::new(format!("Failed to protect branch: {e}")))?;

        Ok(data)
    }

    pub async fn unprotect_branch(
        client: &ProviderClient,
        project: &str,
        branch: &str,
    ) -> Result<(), GitfleetError> {
        let encoded = encode_path(project);

        let enc_branch = urlencoding::encode(branch);
        let endpoint = format!("/projects/{encoded}/protected_branches/{enc_branch}");

        client
            .request_token_required(reqwest::Method::DELETE, &endpoint, None, None, None)
            .await?;

        Ok(())
    }

    pub async fn list_tag_protection(
        client: &ProviderClient,
        project: &str,
    ) -> Result<Vec<TagProtection>, GitfleetError> {
        let encoded = encode_path(project);

        let endpoint = format!("/projects/{encoded}/protected_tags");

        let response = client
            .request_token_required(reqwest::Method::GET, &endpoint, None, None, None)
            .await?;

        let data: Vec<serde_json::Value> = crate::parse_json(response)
            .await
            .map_err(|e| GitfleetError::new(format!("Failed to list tag protection: {e}")))?;

        Ok(data.iter().map(normalize_tag_protection).collect())
    }

    pub async fn create_tag_protection(
        client: &ProviderClient,
        project: &str,
        pattern: &str,
    ) -> Result<TagProtection, GitfleetError> {
        let encoded = encode_path(project);

        let endpoint = format!("/projects/{encoded}/protected_tags");

        let body = serde_json::json!({ "name": pattern });

        let response = client
            .request_token_required(reqwest::Method::POST, &endpoint, Some(body), None, None)
            .await?;

        let data: serde_json::Value = crate::parse_json(response)
            .await
            .map_err(|e| GitfleetError::new(format!("Failed to create tag protection: {e}")))?;

        Ok(normalize_tag_protection(&data))
    }

    pub async fn delete_tag_protection(
        client: &ProviderClient,
        project: &str,
        tag_name: &str,
    ) -> Result<(), GitfleetError> {
        let encoded = encode_path(project);

        let enc_tag = urlencoding::encode(tag_name);
        let endpoint = format!("/projects/{encoded}/protected_tags/{enc_tag}");

        client
            .request_token_required(reqwest::Method::DELETE, &endpoint, None, None, None)
            .await?;

        Ok(())
    }
}

fn normalize_tag_protection(raw: &serde_json::Value) -> TagProtection {
    TagProtection {
        identifier: raw
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        pattern: raw
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        created_at: raw
            .get("created_at")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_tag_protection_full() {
        let json = serde_json::json!({
            "id": 10,
            "name": "v*",
            "created_at": "2024-01-01T00:00:00Z"
        });

        let result = normalize_tag_protection(&json);

        assert_eq!(result.identifier, "v*");

        assert_eq!(result.pattern, "v*");
        assert_eq!(result.created_at, "2024-01-01T00:00:00Z");
    }

    #[test]
    fn test_normalize_tag_protection_minimal() {
        let json = serde_json::json!({});

        let result = normalize_tag_protection(&json);

        assert_eq!(result.identifier, "");

        assert_eq!(result.pattern, "");
    }

    #[test]
    fn test_encode_path() {
        assert_eq!(encode_path("org/repo"), "org%2Frepo");
    }

    #[test]
    fn a_pattern_covers_the_branches_that_gitlab_means() {
        for (rule, branch) in [
            ("main", "main"),
            ("release/*", "release/1"),
            ("*-stable", "1-stable"),
            ("*", "main"),
            ("r*/*-x", "release/é-x"),
        ] {
            assert!(covers(rule, branch), "{rule} {branch}");
        }

        for (rule, branch) in [
            ("main", "MAIN"),
            ("release/*", "release"),
            ("*-stable", "1-stable-2"),
            ("main", "main2"),
        ] {
            assert!(!covers(rule, branch), "{rule} {branch}");
        }
    }
}
