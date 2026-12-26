use gitfleet_core::errors::GitfleetError;
use gitfleet_core::provider::RunnerOps;
use gitfleet_core::types::RunnerSummary;
use reqwest::Method;

use crate::gitea::client::ProviderClient;
use crate::path::repo_path;

/// Forgejo answers with the list itself, Gitea with an object around it.
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum WireRunners {
    List(Vec<WireRunner>),
    Wrapped {
        runners: Option<Vec<WireRunner>>,
        total_count: Option<usize>,
    },
}

#[derive(serde::Deserialize)]
struct WireRunner {
    id: u64,
    name: String,
    #[serde(default)]
    status: String,
    busy: Option<bool>,
    labels: Option<Vec<WireRunnerLabel>>,
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum WireRunnerLabel {
    Name(String),
    Label { name: String },
}

impl WireRunner {
    fn summary(self) -> RunnerSummary {
        // Forgejo tells in one word whether a runner is there and whether it works.
        let (status, is_active) = match self.status.as_str() {
            "idle" => ("online", false),
            "active" => ("online", true),
            other => (other, false),
        };

        RunnerSummary {
            id: self.id,
            name: self.name,
            os: String::new(),
            status: status.to_string(),
            busy: self.busy.unwrap_or(is_active),
            labels: self
                .labels
                .unwrap_or_default()
                .into_iter()
                .map(|label| match label {
                    WireRunnerLabel::Name(name) | WireRunnerLabel::Label { name } => name,
                })
                .collect(),
        }
    }
}

#[async_trait::async_trait]
impl RunnerOps for ProviderClient {
    async fn list_runners(&self, repo: &str) -> Result<Vec<RunnerSummary>, GitfleetError> {
        let runners = self
            .get_all_wrapped(
                &repo_path(repo, &["actions", "runners"]),
                |found: WireRunners| match found {
                    WireRunners::List(runners) => (runners, None),
                    WireRunners::Wrapped {
                        runners,
                        total_count,
                    } => (runners.unwrap_or_default(), total_count),
                },
            )
            .await?;

        Ok(runners.into_iter().map(WireRunner::summary).collect())
    }

    async fn remove_runner(&self, repo: &str, runner_id: u64) -> Result<(), GitfleetError> {
        let endpoint = repo_path(repo, &["actions", "runners", &runner_id.to_string()]);

        self.request(Method::DELETE, &endpoint, None).await?;

        Ok(())
    }
}
