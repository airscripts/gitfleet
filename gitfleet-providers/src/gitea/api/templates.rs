use gitfleet_core::errors::GitfleetError;
use gitfleet_core::provider::{LicenseOps, TemplateOps};
use gitfleet_core::types::{IssueTemplate, LicenseDetail, LicenseSummary};
use reqwest::Method;

use crate::gitea::client::ProviderClient;
use crate::path::{encode_segment, repo_path};

#[derive(serde::Deserialize)]
struct WireTemplate {
    name: String,
    file_name: String,
    about: Option<String>,
    title: Option<String>,
    content: Option<String>,
    labels: Option<Vec<String>>,
    assignees: Option<Vec<String>>,
}

#[derive(serde::Deserialize)]
struct WireLicense {
    key: String,
    name: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    implementation: String,
    #[serde(default)]
    body: String,
}

#[async_trait::async_trait]
impl TemplateOps for ProviderClient {
    async fn list_issue_templates(&self, repo: &str) -> Result<Vec<IssueTemplate>, GitfleetError> {
        let templates: Option<Vec<WireTemplate>> = self
            .request_json(Method::GET, &repo_path(repo, &["issue_templates"]), None)
            .await?;

        Ok(templates
            .unwrap_or_default()
            .into_iter()
            .map(|template| IssueTemplate {
                name: template.name,
                filename: template
                    .file_name
                    .rsplit('/')
                    .next()
                    .unwrap_or_default()
                    .to_string(),
                path: template.file_name,
                body: template.content,
                about: template.about,
                title: template.title,
                labels: template.labels,
                assignees: template.assignees,
            })
            .collect())
    }
}

/// The keys of these servers are SPDX identifiers.
#[async_trait::async_trait]
impl LicenseOps for ProviderClient {
    async fn list_licenses(&self) -> Result<Vec<LicenseSummary>, GitfleetError> {
        let licenses: Vec<WireLicense> = self.request_json(Method::GET, "/licenses", None).await?;

        Ok(licenses
            .into_iter()
            .map(|license| LicenseSummary {
                spdx_id: license.key.clone(),
                key: license.key,
                name: license.name,
                url: license.url,
            })
            .collect())
    }

    async fn get_license(&self, key: &str) -> Result<LicenseDetail, GitfleetError> {
        let license: WireLicense = self
            .request_json(
                Method::GET,
                &format!("/licenses/{}", encode_segment(key)),
                None,
            )
            .await?;

        Ok(LicenseDetail {
            spdx_id: license.key.clone(),
            key: license.key,
            name: license.name,
            url: license.url,
            description: String::new(),
            implementation: license.implementation,
            permissions: Vec::new(),
            conditions: Vec::new(),
            limitations: Vec::new(),
            body: license.body,
        })
    }

    async fn repo_license(&self, repo: &str) -> Result<serde_json::Value, GitfleetError> {
        self.flavor().require_repository_license()?;

        self.request_json(Method::GET, &repo_path(repo, &["licenses"]), None)
            .await
    }
}
