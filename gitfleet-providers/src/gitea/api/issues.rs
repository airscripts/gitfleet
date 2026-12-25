use gitfleet_core::errors::GitfleetError;
use gitfleet_core::provider::{IssueOps, ReviewOps};
use gitfleet_core::types::{IssueUser, ReactionSummary};
use reqwest::Method;

use crate::gitea::client::ProviderClient;
use crate::path::repo_path;

#[derive(serde::Deserialize)]
struct WireReaction {
    content: String,
    #[serde(default)]
    created_at: String,
    user: Option<IssueUser>,
}

impl WireReaction {
    fn summary(self) -> ReactionSummary {
        ReactionSummary {
            // These servers give reactions no ID.
            id: 0,
            content: self.content,
            user: self.user.map(|user| user.login),
            created_at: self.created_at,
        }
    }
}

fn issue_path(repo: &str, number: u64, segments: &[&str]) -> String {
    let number = number.to_string();
    let mut path = vec!["issues", &number];

    path.extend(segments);

    repo_path(repo, &path)
}

/// Pull requests are issues here, so both have the same comments.
impl ProviderClient {
    pub(super) async fn create_comment(
        &self,
        repo: &str,
        number: u64,
        body: &str,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.request_json(
            Method::POST,
            &issue_path(repo, number, &["comments"]),
            Some(serde_json::json!({ "body": body })),
        )
        .await
    }

    /// All of them come in one answer: this list has no pages.
    pub(super) async fn list_comments(
        &self,
        repo: &str,
        number: u64,
    ) -> Result<serde_json::Value, GitfleetError> {
        let comments: Option<Vec<serde_json::Value>> = self
            .request_json(Method::GET, &issue_path(repo, number, &["comments"]), None)
            .await?;

        Ok(comments.unwrap_or_default().into())
    }
}

#[async_trait::async_trait]
impl IssueOps for ProviderClient {
    async fn get_issue(&self, repo: &str, number: u64) -> Result<serde_json::Value, GitfleetError> {
        self.request_json(Method::GET, &issue_path(repo, number, &[]), None)
            .await
    }

    async fn create_issue(
        &self,
        repo: &str,
        title: &str,
        body: Option<&str>,
        labels: &[String],
        assignees: &[String],
    ) -> Result<serde_json::Value, GitfleetError> {
        let options = serde_json::json!({
            "title": title,
            "body": body.unwrap_or_default(),
            "labels": self.label_ids(repo, labels).await?,
            "assignees": assignees,
        });

        self.request_json(Method::POST, &repo_path(repo, &["issues"]), Some(options))
            .await
    }

    async fn list_issues(
        &self,
        repo: &str,
        state: &str,
        limit: u32,
        page: Option<u32>,
        labels: &[String],
        assignees: &[String],
    ) -> Result<serde_json::Value, GitfleetError> {
        let mut endpoint = format!(
            "{}?type=issues&state={}",
            repo_path(repo, &["issues"]),
            urlencoding::encode(state)
        );

        if !labels.is_empty() {
            endpoint.push_str(&format!(
                "&labels={}",
                urlencoding::encode(&labels.join(","))
            ));
        }

        match assignees {
            [] => {}
            [assignee] => {
                endpoint.push_str(&format!("&assigned_by={}", urlencoding::encode(assignee)));
            }
            _ => {
                return Err(self
                    .flavor()
                    .unsupported("a list of issues for several assignees"));
            }
        }

        let found = self
            .get_slice::<serde_json::Value>(&endpoint, limit, page)
            .await?;

        Ok(serde_json::json!({
            "total_count": found.total.unwrap_or(found.items.len()),
            "items": found.items,
        }))
    }

    async fn update_issue(
        &self,
        repo: &str,
        number: u64,
        options: serde_json::Value,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.request_json(Method::PATCH, &issue_path(repo, number, &[]), Some(options))
            .await
    }

    async fn comment_on_issue(
        &self,
        repo: &str,
        number: u64,
        body: &str,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.create_comment(repo, number, body).await
    }

    async fn list_issue_comments(
        &self,
        repo: &str,
        number: u64,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.list_comments(repo, number).await
    }
}

#[async_trait::async_trait]
impl ReviewOps for ProviderClient {
    async fn list_reactions_for_issue(
        &self,
        repo: &str,
        issue_number: u64,
    ) -> Result<Vec<ReactionSummary>, GitfleetError> {
        let reactions: Vec<WireReaction> = self
            .get_all(&issue_path(repo, issue_number, &["reactions"]))
            .await?;

        Ok(reactions.into_iter().map(WireReaction::summary).collect())
    }

    async fn create_reaction_for_issue(
        &self,
        repo: &str,
        issue_number: u64,
        content: &str,
    ) -> Result<ReactionSummary, GitfleetError> {
        let reaction: WireReaction = self
            .request_json(
                Method::POST,
                &issue_path(repo, issue_number, &["reactions"]),
                Some(serde_json::json!({ "content": content })),
            )
            .await?;

        Ok(reaction.summary())
    }

    async fn delete_reaction_for_issue(
        &self,
        _repo: &str,
        _issue_number: u64,
        _reaction_id: u64,
    ) -> Result<(), GitfleetError> {
        Err(self.flavor().unsupported("deleting a reaction by its ID"))
    }
}
