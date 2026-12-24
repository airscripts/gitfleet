use gitfleet_core::errors::{GitfleetError, UnprocessableError};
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

/// A rule that `protect_branch` makes lets nobody push, allows no force push, and lets maintainers
/// merge and unprotect.
const MERGE_LEVEL: u64 = 40;
const UNPROTECT_LEVEL: u64 = 40;

/// What a new rule would open for the branches of `rule`. It cannot open pushes and force pushes,
/// because it allows neither.
fn weakened_settings(rule: &serde_json::Value) -> Vec<&'static str> {
    let mut settings = Vec::new();

    if !allows(&rule["merge_access_levels"], MERGE_LEVEL) {
        settings.push("who can merge");
    }

    // Without a level of its own, a rule can be removed by maintainers.
    let unprotect = &rule["unprotect_access_levels"];
    let has_own_level = unprotect
        .as_array()
        .is_some_and(|levels| !levels.is_empty());

    if has_own_level && !allows(unprotect, UNPROTECT_LEVEL) {
        settings.push("who can unprotect");
    }

    if rule["code_owner_approval_required"] == true {
        settings.push("code owner approval");
    }

    settings
}

/// Whether everybody with a role may do something. An entry can also be for one person, group, or
/// key, and 0 stands for nobody.
fn allows(levels: &serde_json::Value, role: u64) -> bool {
    let is_for_a_role = |level: &serde_json::Value| {
        ["user_id", "group_id", "deploy_key_id", "member_role_id"]
            .iter()
            .all(|field| level[*field].is_null())
    };

    levels.as_array().into_iter().flatten().any(|level| {
        is_for_a_role(level)
            && level["access_level"]
                .as_u64()
                .is_some_and(|needed| needed > 0 && needed <= role)
    })
}

/// Whether a branch can have a name that fits both.
fn overlap(one: &str, other: &str) -> bool {
    let one: Vec<char> = one.chars().collect();
    let other: Vec<char> = other.chars().collect();

    // `fits[j]` is about the rest of `one` and `other[j..]`, from the end to the start.
    let mut fits = vec![false; other.len() + 1];
    fits[other.len()] = true;

    for j in (0..other.len()).rev() {
        fits[j] = other[j] == '*' && fits[j + 1];
    }

    for &character in one.iter().rev() {
        let next = fits.clone();
        fits[other.len()] = character == '*' && next[other.len()];

        for j in (0..other.len()).rev() {
            fits[j] = if character == '*' || other[j] == '*' {
                next[j] || fits[j + 1]
            } else {
                character == other[j] && next[j + 1]
            };
        }
    }

    fits[0]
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
    /// of several rules win, so a new one next to another could open a branch. A pattern that
    /// would weaken another rule is an error for that reason.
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

        if let Some(index) = position {
            return Ok(Some(rules.swap_remove(index)));
        }

        let stricter: Vec<_> = rules
            .iter()
            .filter_map(|rule| Some((rule["name"].as_str()?, weakened_settings(rule))))
            .filter(|(name, settings)| !settings.is_empty() && overlap(name, branch))
            .map(|(name, settings)| format!("'{name}' ({})", settings.join(", ")))
            .collect();

        if stricter.is_empty() {
            return Ok(None);
        }

        Err(GitfleetError::from(UnprocessableError::new(format!(
            "'{branch}' can cover the same branches as a stricter rule, and GitLab follows the weakest one: {}. Nothing was changed. Protect the other branches by their names, or change the rules in the settings of the repository.",
            stricter.join(", ")
        ))))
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
            "merge_access_level": MERGE_LEVEL,
            "unprotect_access_level": UNPROTECT_LEVEL,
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
    fn patterns_overlap_when_one_name_fits_both() {
        for (one, other) in [
            ("release/*", "release/1"),
            ("rel*", "release/*"),
            ("*-stable", "1-*"),
            ("*", "main"),
            ("a*c", "ab*"),
            ("*a*", "*b*"),
            ("é*", "*é"),
        ] {
            assert!(overlap(one, other), "{one} {other}");
            assert!(overlap(other, one), "{other} {one}");
        }

        for (one, other) in [
            ("release/*", "main"),
            ("release/*", "release"),
            ("*-stable", "*-done"),
            ("a*", "b*"),
            ("main", "MAIN"),
        ] {
            assert!(!overlap(one, other), "{one} {other}");
            assert!(!overlap(other, one), "{other} {one}");
        }

        assert!(!overlap(&"*a".repeat(200), &"*b".repeat(200)));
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
