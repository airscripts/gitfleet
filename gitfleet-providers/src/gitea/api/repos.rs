use gitfleet_core::errors::{GitfleetError, UnprocessableError};
use gitfleet_core::provider::RepoOps;
use gitfleet_core::types::RepoSummary;
use reqwest::Method;

use crate::gitea::client::ProviderClient;
use crate::path::{encode_repo, encode_segment, repo_path};

#[derive(serde::Deserialize)]
pub(super) struct WireRepository {
    id: u64,
    name: String,
    full_name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    fork: bool,
    #[serde(default)]
    private: bool,
    #[serde(default)]
    internal: bool,
    #[serde(default)]
    archived: bool,
    #[serde(default)]
    default_branch: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    clone_url: String,
    #[serde(default)]
    website: String,
    #[serde(default)]
    language: String,
    #[serde(default)]
    stars_count: u64,
    #[serde(default)]
    open_issues_count: u64,
    owner: Option<WireOwner>,
    parent: Option<Box<WireRepository>>,
}

#[derive(serde::Deserialize)]
struct WireOwner {
    login: String,
}

impl WireRepository {
    fn summary(self) -> RepoSummary {
        RepoSummary {
            id: self.id,
            name: self.name,
            fork: self.fork,
            private: self.private,
            archived: self.archived,
            full_name: self.full_name,
            default_branch: self.default_branch,
            // Only the last change of any kind is known, not the last push.
            pushed_at: None,
        }
    }

    fn details(self) -> serde_json::Value {
        let visibility = match (self.private, self.internal) {
            (true, _) => "private",
            (false, true) => "internal",
            (false, false) => "public",
        };

        serde_json::json!({
            "id": self.id,
            "name": self.name,
            "fork": self.fork,
            "private": self.private,
            "archived": self.archived,
            "full_name": self.full_name,
            "html_url": self.html_url,
            "clone_url": self.clone_url,
            "visibility": visibility,
            "default_branch": self.default_branch,
            "pushed_at": null,
            "homepage": text_or_null(self.website),
            "owner": self.owner.map(|owner| serde_json::json!({ "login": owner.login })),
            "open_issues_count": self.open_issues_count,
            "stargazers_count": self.stars_count,
            "description": text_or_null(self.description),
            "parent": self
                .parent
                .map(|parent| serde_json::json!({ "full_name": parent.full_name })),
        })
    }

    pub(super) fn search_item(self) -> serde_json::Value {
        serde_json::json!({
            "full_name": self.full_name,
            "private": self.private,
            "stargazers_count": self.stars_count,
            "language": text_or_null(self.language),
            "html_url": self.html_url,
        })
    }
}

fn text_or_null(text: String) -> Option<String> {
    Some(text).filter(|text| !text.is_empty())
}

/// A repository is private or not. Whether a public one is only internal follows from the
/// visibility of its owner, so it cannot be asked for.
fn is_private(visibility: &str) -> Result<bool, GitfleetError> {
    match visibility {
        "private" => Ok(true),
        "public" => Ok(false),
        _ => Err(GitfleetError::from(UnprocessableError::new(format!(
            "Visibility '{visibility}' cannot be set for a repository. Use public or private."
        )))),
    }
}

fn edit_options(options: serde_json::Value) -> Result<serde_json::Value, GitfleetError> {
    let serde_json::Value::Object(mut options) = options else {
        return Err(GitfleetError::new(
            "Repository update must be a JSON object.",
        ));
    };

    if let Some(homepage) = options.remove("homepage") {
        options.insert("website".to_string(), homepage);
    }

    if let Some(visibility) = options.remove("visibility") {
        let is_private = is_private(visibility.as_str().unwrap_or_default())?;

        options.insert("private".to_string(), is_private.into());
    }

    Ok(serde_json::Value::Object(options))
}

impl ProviderClient {
    async fn list_repositories(&self, endpoint: &str) -> Result<Vec<RepoSummary>, GitfleetError> {
        let repositories: Vec<WireRepository> = self.get_all(endpoint).await?;

        Ok(repositories
            .into_iter()
            .map(WireRepository::summary)
            .collect())
    }

    async fn change_repository(
        &self,
        repo: &str,
        options: serde_json::Value,
    ) -> Result<serde_json::Value, GitfleetError> {
        let repository: WireRepository = self
            .request_json(Method::PATCH, &repo_path(repo, &[]), Some(options))
            .await?;

        Ok(repository.details())
    }
}

#[async_trait::async_trait]
impl RepoOps for ProviderClient {
    async fn list_org_repos(&self, org: &str) -> Result<Vec<RepoSummary>, GitfleetError> {
        self.list_repositories(&format!("/orgs/{}/repos", encode_segment(org)))
            .await
    }

    async fn list_user_repos(&self) -> Result<Vec<RepoSummary>, GitfleetError> {
        self.list_repositories("/user/repos").await
    }

    async fn list_user_named_repos(
        &self,
        username: &str,
    ) -> Result<Vec<RepoSummary>, GitfleetError> {
        self.list_repositories(&format!("/users/{}/repos", encode_segment(username)))
            .await
    }

    async fn get_repo(&self, repo: &str) -> Result<serde_json::Value, GitfleetError> {
        let response = self.get_public(&repo_path(repo, &[])).await?;
        let repository: WireRepository = crate::parse_json(response).await?;

        Ok(repository.details())
    }

    async fn create_repo(
        &self,
        name: &str,
        visibility: &str,
        owner: Option<&str>,
        owner_type: Option<&str>,
        description: Option<&str>,
        initialize: bool,
    ) -> Result<serde_json::Value, GitfleetError> {
        let mut body = serde_json::json!({
            "name": name,
            "private": is_private(visibility)?,
            "auto_init": initialize,
        });

        if let Some(description) = description {
            body["description"] = description.into();
        }

        let endpoint = match owner_type {
            Some("org") => format!("/orgs/{}/repos", encode_segment(owner.unwrap_or(""))),
            _ => "/user/repos".to_string(),
        };

        let repository: WireRepository = self
            .request_json(Method::POST, &endpoint, Some(body))
            .await?;

        Ok(repository.details())
    }

    async fn update_repo(
        &self,
        repo: &str,
        options: serde_json::Value,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.change_repository(repo, edit_options(options)?).await
    }

    async fn delete_repo(&self, repo: &str) -> Result<(), GitfleetError> {
        self.request(Method::DELETE, &repo_path(repo, &[]), None)
            .await?;

        Ok(())
    }

    async fn star_repo(&self, repo: &str) -> Result<(), GitfleetError> {
        let endpoint = format!("/user/starred/{}", encode_repo(repo));

        self.request(Method::PUT, &endpoint, None).await?;

        Ok(())
    }

    async fn unstar_repo(&self, repo: &str) -> Result<(), GitfleetError> {
        let endpoint = format!("/user/starred/{}", encode_repo(repo));

        self.request(Method::DELETE, &endpoint, None).await?;

        Ok(())
    }

    async fn list_forks(&self, repo: &str) -> Result<Vec<RepoSummary>, GitfleetError> {
        self.list_repositories(&repo_path(repo, &["forks"])).await
    }

    async fn fork_repo(
        &self,
        repo: &str,
        destination_owner: Option<&str>,
    ) -> Result<serde_json::Value, GitfleetError> {
        let body = match destination_owner {
            Some(owner) => serde_json::json!({ "organization": owner }),
            None => serde_json::json!({}),
        };

        let repository: WireRepository = self
            .request_json(Method::POST, &repo_path(repo, &["forks"]), Some(body))
            .await?;

        Ok(repository.details())
    }

    async fn archive_repo(&self, repo: &str) -> Result<(), GitfleetError> {
        self.change_repository(repo, serde_json::json!({ "archived": true }))
            .await?;

        Ok(())
    }

    async fn unarchive_repo(&self, repo: &str) -> Result<(), GitfleetError> {
        self.change_repository(repo, serde_json::json!({ "archived": false }))
            .await?;

        Ok(())
    }
}
