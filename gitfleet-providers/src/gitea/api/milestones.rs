use gitfleet_core::errors::{GitfleetError, UnsupportedCapabilityError};
use gitfleet_core::provider::{PlanningOps, ProviderCapability};
use gitfleet_core::types::{Milestone, MilestoneState, ProjectSummary};
use reqwest::Method;

use crate::gitea::client::ProviderClient;
use crate::path::repo_path;

/// The length of a date without a time, such as 2026-01-31.
const DATE_LENGTH: usize = 10;

#[derive(serde::Deserialize)]
struct WireMilestone {
    id: u64,
    title: String,
    #[serde(default)]
    state: String,
    due_on: Option<String>,
    #[serde(default)]
    open_issues: u64,
    #[serde(default)]
    closed_issues: u64,
}

impl WireMilestone {
    fn normalized(self) -> Milestone {
        Milestone {
            id: self.id,
            // These servers count milestones for all repositories together, and use that as number.
            number: self.id,
            title: self.title,
            state: if self.state == "closed" {
                MilestoneState::Closed
            } else {
                MilestoneState::Open
            },
            due_on: self.due_on,
            open_issues: self.open_issues,
            closed_issues: self.closed_issues,
            // The answer has no addresses.
            url: String::new(),
            html_url: String::new(),
        }
    }
}

/// A due date needs a time here, and a day is over at its end.
fn with_due_time(mut input: serde_json::Value) -> serde_json::Value {
    let date = input
        .get("due_on")
        .and_then(serde_json::Value::as_str)
        .filter(|date| date.len() == DATE_LENGTH)
        .map(|date| format!("{date}T23:59:59Z"));

    if let Some(date) = date {
        input["due_on"] = date.into();
    }

    input
}

impl ProviderClient {
    async fn milestone(
        &self,
        method: Method,
        endpoint: &str,
        body: Option<serde_json::Value>,
    ) -> Result<Milestone, GitfleetError> {
        let milestone: WireMilestone = self.request_json(method, endpoint, body).await?;

        Ok(milestone.normalized())
    }

    fn no_projects(&self) -> GitfleetError {
        GitfleetError::from(UnsupportedCapabilityError::new(
            self.provider(),
            ProviderCapability::Projects,
        ))
    }
}

fn milestone_path(repo: &str, number: u64) -> String {
    repo_path(repo, &["milestones", &number.to_string()])
}

#[async_trait::async_trait]
impl PlanningOps for ProviderClient {
    async fn list_milestones(
        &self,
        repo: &str,
        state: Option<&str>,
        limit: u32,
    ) -> Result<Vec<Milestone>, GitfleetError> {
        let mut endpoint = repo_path(repo, &["milestones"]);

        if let Some(state) = state {
            endpoint.push_str(&format!("?state={}", urlencoding::encode(state)));
        }

        let found = self
            .get_slice::<WireMilestone>(&endpoint, limit, None)
            .await?;

        Ok(found
            .items
            .into_iter()
            .map(WireMilestone::normalized)
            .collect())
    }

    async fn create_milestone(
        &self,
        repo: &str,
        title: &str,
        description: Option<&str>,
    ) -> Result<Milestone, GitfleetError> {
        let options = serde_json::json!({
            "title": title,
            "description": description.unwrap_or_default(),
        });

        self.milestone(
            Method::POST,
            &repo_path(repo, &["milestones"]),
            Some(options),
        )
        .await
    }

    async fn get_milestone(&self, repo: &str, number: u64) -> Result<Milestone, GitfleetError> {
        self.milestone(Method::GET, &milestone_path(repo, number), None)
            .await
    }

    async fn update_milestone(
        &self,
        repo: &str,
        number: u64,
        input: serde_json::Value,
    ) -> Result<Milestone, GitfleetError> {
        self.milestone(
            Method::PATCH,
            &milestone_path(repo, number),
            Some(with_due_time(input)),
        )
        .await
    }

    async fn delete_milestone(&self, repo: &str, number: u64) -> Result<(), GitfleetError> {
        self.request(Method::DELETE, &milestone_path(repo, number), None)
            .await?;

        Ok(())
    }

    async fn list_projects(
        &self,
        _owner: &str,
        _limit: u32,
        _page: Option<u32>,
    ) -> Result<Vec<ProjectSummary>, GitfleetError> {
        Err(self.no_projects())
    }

    async fn get_project(&self, _project_id: &str) -> Result<serde_json::Value, GitfleetError> {
        Err(self.no_projects())
    }

    async fn create_project(
        &self,
        _owner: &str,
        _title: &str,
        _body: Option<&str>,
    ) -> Result<ProjectSummary, GitfleetError> {
        Err(self.no_projects())
    }

    async fn delete_project(&self, _project_id: &str) -> Result<(), GitfleetError> {
        Err(self.no_projects())
    }
}
