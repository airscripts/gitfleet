use gitfleet_core::errors::{GitfleetError, UnprocessableError};
use gitfleet_core::provider::WebhookOps;
use gitfleet_core::types::WebhookSummary;
use reqwest::Method;

use crate::gitea::client::ProviderClient;
use crate::path::repo_path;

#[derive(serde::Deserialize)]
struct WireHook {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    config: WireHookConfig,
    events: Option<Vec<String>>,
    #[serde(default)]
    active: bool,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    updated_at: String,
}

#[derive(Default, serde::Deserialize)]
struct WireHookConfig {
    #[serde(default)]
    url: String,
}

impl WireHook {
    fn summary(self) -> WebhookSummary {
        WebhookSummary {
            id: self.id,
            name: if self.name.is_empty() {
                self.kind
            } else {
                self.name
            },
            url: self.config.url,
            events: self.events.unwrap_or_default(),
            active: self.active,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

fn hook_path(repo: &str, hook_id: u64, parts: &[&str]) -> String {
    let hook_id = hook_id.to_string();
    let mut path = vec!["hooks", hook_id.as_str()];

    path.extend(parts);

    repo_path(repo, &path)
}

/// The requested events that the server left out. `issues_only` and its like come back without the
/// ending.
fn unknown_events(requested: &[String], accepted: &[String]) -> Vec<String> {
    requested
        .iter()
        .filter(|event| {
            let event = event.to_lowercase();
            let event = event.strip_suffix("_only").unwrap_or(&event);

            !accepted
                .iter()
                .any(|accepted| accepted.eq_ignore_ascii_case(event))
        })
        .cloned()
        .collect()
}

#[async_trait::async_trait]
impl WebhookOps for ProviderClient {
    async fn list_webhooks(&self, repo: &str) -> Result<Vec<WebhookSummary>, GitfleetError> {
        let hooks: Vec<WireHook> = self.get_all(&repo_path(repo, &["hooks"])).await?;

        Ok(hooks.into_iter().map(WireHook::summary).collect())
    }

    async fn create_webhook(
        &self,
        repo: &str,
        input: serde_json::Value,
    ) -> Result<WebhookSummary, GitfleetError> {
        let events: Vec<String> =
            serde_json::from_value(input["events"].clone()).unwrap_or_default();
        let secret = input["config"]["secret"].as_str().unwrap_or_default();

        let body = serde_json::json!({
            "type": self.provider().name(),
            "config": input["config"],
            "events": events,
            "active": input["active"],
        });

        let response = self
            .request_with_secret(
                Method::POST,
                &repo_path(repo, &["hooks"]),
                Some(body),
                secret,
            )
            .await?;

        let hook: WireHook = crate::parse_json(response).await?;
        let hook = hook.summary();
        let unknown = unknown_events(&events, &hook.events);

        // The server ignores events that it does not know, and such a webhook would never fire.
        if !unknown.is_empty() {
            let outcome = match self.remove_webhook(repo, hook.id).await {
                Ok(()) => "No webhook was created.".to_string(),
                Err(error) => format!(
                    "Webhook {id} was created without them, and removing it failed: {error} Remove it with `gitfleet webhook delete {id} --repo {repo}`.",
                    id = hook.id
                ),
            };

            return Err(GitfleetError::from(UnprocessableError::new(format!(
                "The server does not know these webhook events: {}. {outcome}",
                unknown.join(", ")
            ))));
        }

        Ok(hook)
    }

    async fn remove_webhook(&self, repo: &str, hook_id: u64) -> Result<(), GitfleetError> {
        self.request(Method::DELETE, &hook_path(repo, hook_id, &[]), None)
            .await?;

        Ok(())
    }

    async fn test_webhook(&self, repo: &str, hook_id: u64) -> Result<(), GitfleetError> {
        self.request(Method::POST, &hook_path(repo, hook_id, &["tests"]), None)
            .await?;

        Ok(())
    }
}
