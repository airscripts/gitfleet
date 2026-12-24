use gitfleet_core::errors::{GitfleetError, NotFoundError};
use gitfleet_core::provider::LabelOps;
use gitfleet_core::types::Label;
use reqwest::Method;

use crate::gitea::client::ProviderClient;
use crate::path::repo_path;

#[derive(serde::Deserialize)]
struct WireLabel {
    id: u64,
    name: String,
    color: String,
    #[serde(default)]
    description: String,
}

impl WireLabel {
    fn normalized(self) -> Label {
        Label {
            name: self.name,
            color: self.color.trim_start_matches('#').to_ascii_lowercase(),
            description: self.description,
            new_name: None,
        }
    }
}

fn label_body(label: &Label) -> serde_json::Value {
    serde_json::json!({
        "name": label.name,
        "color": format!("#{}", label.color.trim_start_matches('#')),
        "description": label.description,
    })
}

impl ProviderClient {
    async fn fetch_labels(&self, repo: &str) -> Result<Vec<WireLabel>, GitfleetError> {
        self.get_all(&repo_path(repo, &["labels"])).await
    }

    /// Labels are changed and assigned by their ID, while people know their name.
    ///
    /// Unlike on GitHub, `Bug` and `bug` can be two labels, so an exact name wins.
    pub(super) async fn label_ids(
        &self,
        repo: &str,
        names: &[String],
    ) -> Result<Vec<u64>, GitfleetError> {
        if names.is_empty() {
            return Ok(vec![]);
        }

        let labels = self.fetch_labels(repo).await?;

        names
            .iter()
            .map(|name| {
                labels
                    .iter()
                    .find(|label| label.name == *name)
                    .or_else(|| {
                        labels
                            .iter()
                            .find(|label| label.name.eq_ignore_ascii_case(name))
                    })
                    .map(|label| label.id)
                    .ok_or_else(|| {
                        GitfleetError::from(NotFoundError::new(format!(
                            "Label '{name}' was not found in {repo}."
                        )))
                    })
            })
            .collect()
    }

    async fn label_endpoint(&self, repo: &str, name: &str) -> Result<String, GitfleetError> {
        let ids = self.label_ids(repo, &[name.to_string()]).await?;

        Ok(repo_path(repo, &["labels", &ids[0].to_string()]))
    }
}

#[async_trait::async_trait]
impl LabelOps for ProviderClient {
    async fn list_labels(&self, repo: &str) -> Result<Vec<Label>, GitfleetError> {
        let labels = self.fetch_labels(repo).await?;

        Ok(labels.into_iter().map(WireLabel::normalized).collect())
    }

    async fn create_label(
        &self,
        label: &Label,
        repo: &str,
    ) -> Result<serde_json::Value, GitfleetError> {
        self.request_json(
            Method::POST,
            &repo_path(repo, &["labels"]),
            Some(label_body(label)),
        )
        .await
    }

    async fn update_label(
        &self,
        current_name: &str,
        label: &Label,
        repo: &str,
    ) -> Result<Label, GitfleetError> {
        let endpoint = self.label_endpoint(repo, current_name).await?;

        let updated: WireLabel = self
            .request_json(Method::PATCH, &endpoint, Some(label_body(label)))
            .await?;

        Ok(updated.normalized())
    }

    async fn delete_label(&self, name: &str, repo: &str) -> Result<(), GitfleetError> {
        let endpoint = self.label_endpoint(repo, name).await?;

        self.request(Method::DELETE, &endpoint, None).await?;

        Ok(())
    }
}
