use gitfleet_core::errors::GitfleetError;
use gitfleet_core::provider::ChangeOps;
use gitfleet_core::types::{
    LabelEntry, PullRequest, PullRequestBase, PullRequestHead, PullRequestRepo, PullRequestUser,
};
use reqwest::Method;

use crate::gitea::client::ProviderClient;
use crate::path::repo_path;

/// There is no field for a draft: a title that starts like this is one, unless the owner of the
/// server chose other words.
const DRAFT_PREFIX: &str = "WIP: ";

/// The words that both servers know without further configuration, in any case.
const DRAFT_MARKS: [&str; 2] = ["WIP:", "[WIP]"];

fn marks_draft(title: &str) -> bool {
    let title = title.to_ascii_uppercase();

    DRAFT_MARKS.iter().any(|mark| title.starts_with(mark))
}

#[derive(serde::Deserialize)]
struct WirePull {
    number: u64,
    title: String,
    state: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    merged: bool,
    mergeable: Option<bool>,
    html_url: Option<String>,
    created_at: Option<String>,
    updated_at: Option<String>,
    merged_at: Option<String>,
    body: Option<String>,
    merge_commit_sha: Option<String>,
    #[serde(default)]
    allow_maintainer_edit: bool,
    user: Option<PullRequestUser>,
    labels: Option<Vec<LabelEntry>>,
    requested_reviewers: Option<Vec<PullRequestUser>>,
    head: WireBranch,
    base: WireBranch,
}

#[derive(serde::Deserialize)]
struct WireBranch {
    #[serde(rename = "ref")]
    name: String,
    sha: Option<String>,
    repo: Option<PullRequestRepo>,
}

impl WirePull {
    fn normalized(self) -> PullRequest {
        PullRequest {
            title: self.title,
            state: self.state,
            number: self.number,
            merged: self.merged,
            draft: Some(self.draft),
            html_url: self.html_url,
            created_at: self.created_at,
            updated_at: self.updated_at,
            body: self.body,
            // Only whether it can be merged is known, not why it cannot.
            mergeable_state: None,
            merged_at: self.merged_at,
            mergeable: self.mergeable,
            user: self.user,
            maintainer_can_modify: self.allow_maintainer_edit,
            merge_commit_sha: self.merge_commit_sha,
            labels: self.labels,
            requested_reviewers: self.requested_reviewers,
            head: PullRequestHead {
                r#ref: self.head.name,
                sha: self.head.sha,
                repo: self.head.repo,
            },
            base: PullRequestBase {
                r#ref: self.base.name,
                repo: self.base.repo,
            },
        }
    }
}

fn change_path(repo: &str, number: u64) -> String {
    repo_path(repo, &["pulls", &number.to_string()])
}

#[async_trait::async_trait]
impl ChangeOps for ProviderClient {
    async fn list_changes(
        &self,
        repo: &str,
        state: &str,
        limit: u32,
        page: Option<u32>,
        base: Option<&str>,
        head: Option<&str>,
    ) -> Result<Vec<PullRequest>, GitfleetError> {
        let mut endpoint = format!(
            "{}?state={}",
            repo_path(repo, &["pulls"]),
            urlencoding::encode(state)
        );

        if let Some(base) = base {
            endpoint.push_str(&format!(
                "&{}={}",
                self.flavor().base_filter(),
                urlencoding::encode(base)
            ));
        }

        if let Some(head) = head {
            endpoint.push_str(&format!(
                "&{}={}",
                self.flavor().head_filter()?,
                urlencoding::encode(head)
            ));
        }

        let found = self.get_slice::<WirePull>(&endpoint, limit, page).await?;

        Ok(found.items.into_iter().map(WirePull::normalized).collect())
    }

    async fn get_change(&self, repo: &str, number: u64) -> Result<PullRequest, GitfleetError> {
        let change: WirePull = self
            .request_json(Method::GET, &change_path(repo, number), None)
            .await?;

        Ok(change.normalized())
    }

    async fn create_change(
        &self,
        repo: &str,
        title: &str,
        head: &str,
        base: &str,
        body: Option<&str>,
        draft: bool,
    ) -> Result<PullRequest, GitfleetError> {
        // The servers look for the words at the very start.
        let title = title.trim();
        let title = if draft && !marks_draft(title) {
            format!("{DRAFT_PREFIX}{title}")
        } else {
            title.to_string()
        };

        let options = serde_json::json!({
            "title": title,
            "head": head,
            "base": base,
            "body": body.unwrap_or_default(),
        });

        let change: WirePull = self
            .request_json(Method::POST, &repo_path(repo, &["pulls"]), Some(options))
            .await?;

        Ok(change.normalized())
    }

    async fn update_change(
        &self,
        repo: &str,
        number: u64,
        options: serde_json::Value,
    ) -> Result<PullRequest, GitfleetError> {
        let change: WirePull = self
            .request_json(Method::PATCH, &change_path(repo, number), Some(options))
            .await?;

        Ok(change.normalized())
    }

    async fn merge_change(
        &self,
        repo: &str,
        number: u64,
        method: &str,
    ) -> Result<serde_json::Value, GitfleetError> {
        let change = self.get_change(repo, number).await?;

        // With the commit, the server refuses when somebody pushed since it was looked at.
        let options = serde_json::json!({
            self.flavor().merge_field(): method,
            "head_commit_id": change.head.sha,
        });

        let endpoint = format!("{}/merge", change_path(repo, number));

        // It answers without content, so there is nothing to read here.
        self.request(Method::POST, &endpoint, Some(options)).await?;

        Ok(serde_json::json!({ "merged": true }))
    }

    async fn comment_on_change(
        &self,
        repo: &str,
        number: u64,
        body: &str,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.create_comment(repo, number, body).await
    }

    async fn list_change_comments(
        &self,
        repo: &str,
        number: u64,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.list_comments(repo, number).await
    }

    async fn lock_change(&self, repo: &str, number: u64) -> Result<(), GitfleetError> {
        let endpoint = repo_path(repo, &["issues", &number.to_string(), "lock"]);

        self.request(Method::PUT, &endpoint, Some(serde_json::json!({})))
            .await?;

        Ok(())
    }

    async fn unlock_change(&self, repo: &str, number: u64) -> Result<(), GitfleetError> {
        let endpoint = repo_path(repo, &["issues", &number.to_string(), "lock"]);

        self.request(Method::DELETE, &endpoint, None).await?;

        Ok(())
    }
}
