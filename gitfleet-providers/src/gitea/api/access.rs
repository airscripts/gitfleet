use gitfleet_core::errors::{GitfleetError, NotFoundError, UnprocessableError};
use gitfleet_core::provider::AccessOps;
use reqwest::Method;

use crate::gitea::client::ProviderClient;
use crate::path::{encode_segment, repo_path};

/// What a new team may read in the repositories that it gets. It starts with none.
const TEAM_UNITS: [&str; 5] = [
    "repo.code",
    "repo.issues",
    "repo.pulls",
    "repo.releases",
    "repo.wiki",
];

fn org_path(org: &str, parts: &[&str]) -> String {
    let mut path = format!("/orgs/{}", encode_segment(org));

    for part in parts {
        path.push_str(&format!("/{}", encode_segment(part)));
    }

    path
}

/// Commands show and take a slug, and here a team is known by its name.
fn with_slug(mut team: serde_json::Value) -> serde_json::Value {
    team["slug"] = team["name"].clone();

    team
}

fn repository_permission(permission: &str) -> Result<&'static str, GitfleetError> {
    match permission {
        "read" | "pull" => Ok("read"),
        "write" | "push" => Ok("write"),
        "admin" => Ok("admin"),
        other => Err(GitfleetError::from(UnprocessableError::new(format!(
            "Permission '{other}' is not supported. Use read, write, or admin."
        )))),
    }
}

impl ProviderClient {
    async fn teams(&self, org: &str) -> Result<Vec<serde_json::Value>, GitfleetError> {
        let teams: Vec<serde_json::Value> = self.get_all(&org_path(org, &["teams"])).await?;

        Ok(teams.into_iter().map(with_slug).collect())
    }
}

#[async_trait::async_trait]
impl AccessOps for ProviderClient {
    /// Members come in through a team, and there is no invitation to the organization itself.
    async fn invite_org_member(
        &self,
        _org: &str,
        _username: &str,
        _role: &str,
    ) -> Result<(), GitfleetError> {
        Err(self
            .flavor()
            .unsupported("an invitation to an organization, only to its teams"))
    }

    async fn invite_collaborator(
        &self,
        owner: &str,
        repo: &str,
        username: &str,
        permission: &str,
    ) -> Result<(), GitfleetError> {
        let body = serde_json::json!({ "permission": repository_permission(permission)? });

        self.request(
            Method::PUT,
            &repo_path(&format!("{owner}/{repo}"), &["collaborators", username]),
            Some(body),
        )
        .await?;

        Ok(())
    }

    async fn list_org_members(&self, org: &str) -> Result<serde_json::Value, GitfleetError> {
        let mut members: Vec<serde_json::Value> =
            self.get_all(&org_path(org, &["members"])).await?;

        for member in &mut members {
            if member["type"].is_null() {
                member["type"] = "User".into();
            }
        }

        Ok(members.into())
    }

    /// The server also agrees to remove people who are no members, so that is checked first.
    async fn remove_org_member(&self, org: &str, username: &str) -> Result<(), GitfleetError> {
        let endpoint = org_path(org, &["members", username]);

        self.request(Method::GET, &endpoint, None).await?;
        self.request(Method::DELETE, &endpoint, None).await?;

        Ok(())
    }

    async fn list_teams(&self, org: &str) -> Result<serde_json::Value, GitfleetError> {
        Ok(self.teams(org).await?.into())
    }

    async fn create_team(&self, org: &str, name: &str) -> Result<serde_json::Value, GitfleetError> {
        let units: serde_json::Map<_, _> = TEAM_UNITS
            .iter()
            .map(|unit| (unit.to_string(), "read".into()))
            .collect();

        let body = serde_json::json!({
            "name": name,
            "permission": "read",
            "units_map": units,
        });

        self.request_json(Method::POST, &org_path(org, &["teams"]), Some(body))
            .await
            .map(with_slug)
    }

    async fn list_team_members(
        &self,
        org: &str,
        team_slug: &str,
    ) -> Result<serde_json::Value, GitfleetError> {
        let teams = self.teams(org).await?;

        // The names of teams are unique without regard to case.
        let id = teams
            .iter()
            .find(|team| {
                team["name"]
                    .as_str()
                    .is_some_and(|name| name.to_lowercase() == team_slug.to_lowercase())
            })
            .and_then(|team| team["id"].as_u64())
            .ok_or_else(|| {
                GitfleetError::from(NotFoundError::new(format!(
                    "Team '{team_slug}' was not found."
                )))
            })?;

        let members: Vec<serde_json::Value> = self.get_all(&format!("/teams/{id}/members")).await?;

        Ok(members.into())
    }
}
