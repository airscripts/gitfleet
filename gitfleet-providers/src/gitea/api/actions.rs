use gitfleet_core::errors::{GitfleetError, UnprocessableError};
use gitfleet_core::provider::PipelineOps;
use reqwest::Method;

use crate::gitea::client::ProviderClient;
use crate::path::repo_path;

#[derive(serde::Deserialize)]
struct WireWorkflows {
    #[serde(default)]
    workflows: Option<Vec<serde_json::Value>>,
}

#[derive(serde::Deserialize)]
struct WireRuns {
    #[serde(default)]
    workflow_runs: Option<Vec<serde_json::Value>>,
    total_count: Option<usize>,
}

fn run_path(repo: &str, run_id: u64, parts: &[&str]) -> String {
    let run_id = run_id.to_string();
    let mut path = vec!["actions", "runs", run_id.as_str()];

    path.extend(parts);

    repo_path(repo, &path)
}

/// Gives a run the names that GitHub uses. Gitea has most of them, and Forgejo has its own.
fn normalize_run(mut run: serde_json::Value) -> serde_json::Value {
    let Some(fields) = run.as_object_mut() else {
        return run;
    };

    // Forgejo repeats the whole event as text here, which is most of the answer.
    fields.remove("event_payload");

    for (name, original) in [
        ("name", "display_title"),
        ("name", "title"),
        ("head_branch", "prettyref"),
        ("head_sha", "commit_sha"),
    ] {
        if let Some(value) = fields.get(original).cloned() {
            fields.entry(name).or_insert(value);
        }
    }

    let (status, conclusion) = match fields.get("status").and_then(|status| status.as_str()) {
        Some("running") => ("in_progress", None),
        Some("waiting" | "blocked" | "unknown") => ("queued", None),
        Some(outcome @ ("success" | "failure" | "cancelled" | "skipped")) => {
            ("completed", Some(outcome.to_string()))
        }
        _ => return run,
    };

    fields.insert("status".to_string(), status.into());
    fields.insert("conclusion".to_string(), conclusion.into());

    run
}

#[async_trait::async_trait]
impl PipelineOps for ProviderClient {
    async fn list_workflows(
        &self,
        repo: &str,
        limit: u32,
        page: Option<u32>,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.flavor().require_workflow_list()?;

        let found: WireWorkflows = self
            .request_json(
                Method::GET,
                &repo_path(repo, &["actions", "workflows"]),
                None,
            )
            .await?;

        // The server answers with all of them, whatever page is asked for.
        let workflows = found.workflows.unwrap_or_default();
        let total = workflows.len();
        let skipped = (page.unwrap_or(1).max(1) as usize - 1).saturating_mul(limit as usize);

        let workflows: Vec<_> = workflows
            .into_iter()
            .skip(skipped)
            .take(limit as usize)
            .collect();

        Ok(serde_json::json!({ "total_count": total, "workflows": workflows }))
    }

    async fn get_workflow(
        &self,
        repo: &str,
        workflow_id: &str,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.flavor().require_workflow_list()?;

        self.request_json(
            Method::GET,
            &repo_path(repo, &["actions", "workflows", workflow_id]),
            None,
        )
        .await
    }

    async fn dispatch_pipeline(
        &self,
        repo: &str,
        definition_id: Option<&str>,
        r#ref: &str,
        inputs: Option<serde_json::Value>,
    ) -> Result<(), GitfleetError> {
        let workflow = definition_id.ok_or_else(|| {
            GitfleetError::from(UnprocessableError::new(
                "Name the workflow file to run, such as ci.yml.",
            ))
        })?;

        let mut body = serde_json::json!({ "ref": r#ref });

        if let Some(inputs) = inputs {
            body["inputs"] = inputs;
        }

        self.request(
            Method::POST,
            &repo_path(repo, &["actions", "workflows", workflow, "dispatches"]),
            Some(body),
        )
        .await?;

        Ok(())
    }

    async fn list_runs(
        &self,
        repo: &str,
        filters: &str,
        limit: u32,
        page: Option<u32>,
    ) -> Result<serde_json::Value, GitfleetError> {
        let mut endpoint = repo_path(repo, &["actions", "runs"]);

        if !filters.is_empty() {
            endpoint.push('?');
            endpoint.push_str(filters);
        }

        let found = self
            .get_wrapped_slice(&endpoint, limit, page, |found: WireRuns| {
                (found.workflow_runs.unwrap_or_default(), found.total_count)
            })
            .await?;

        let runs: Vec<_> = found.items.into_iter().map(normalize_run).collect();

        Ok(serde_json::json!({
            "total_count": found.total.unwrap_or(runs.len()),
            "workflow_runs": runs,
        }))
    }

    async fn get_run(&self, repo: &str, run_id: u64) -> Result<serde_json::Value, GitfleetError> {
        self.request_json(Method::GET, &run_path(repo, run_id, &[]), None)
            .await
            .map(normalize_run)
    }

    async fn cancel_run(&self, repo: &str, run_id: u64) -> Result<(), GitfleetError> {
        self.request(Method::POST, &run_path(repo, run_id, &["cancel"]), None)
            .await?;

        Ok(())
    }

    async fn rerun(&self, repo: &str, run_id: u64) -> Result<(), GitfleetError> {
        self.request(Method::POST, &run_path(repo, run_id, &["rerun"]), None)
            .await?;

        Ok(())
    }

    async fn delete_run(&self, repo: &str, run_id: u64) -> Result<(), GitfleetError> {
        self.request(Method::DELETE, &run_path(repo, run_id, &[]), None)
            .await?;

        Ok(())
    }
}
