use gitfleet_core::errors::{GitfleetError, NotFoundError};
use gitfleet_core::provider::SearchOps;
use gitfleet_core::types::{CodeSearchResult, SearchResult};
use reqwest::Method;

use super::repos::WireRepository;
use crate::gitea::client::ProviderClient;
use crate::path::repo_path;

#[derive(serde::Deserialize)]
struct FoundRepositories {
    data: Vec<WireRepository>,
}

#[derive(serde::Deserialize)]
struct FoundCode {
    #[serde(default)]
    total_count: u64,
    #[serde(default)]
    incomplete_results: bool,
    items: Vec<FoundFile>,
}

#[derive(serde::Deserialize)]
struct FoundFile {
    path: String,
    #[serde(default)]
    html_url: String,
    repository: FoundIn,
}

#[derive(serde::Deserialize)]
struct FoundIn {
    full_name: String,
}

fn query_string(parameters: &[(&str, Option<&str>)]) -> String {
    parameters
        .iter()
        .filter_map(|(name, value)| Some(format!("{name}={}", urlencoding::encode((*value)?))))
        .collect::<Vec<_>>()
        .join("&")
}

impl ProviderClient {
    async fn find_code(
        &self,
        endpoint: &str,
        query: &str,
        limit: u32,
        page: Option<u32>,
    ) -> Result<FoundCode, GitfleetError> {
        self.flavor().require_code_search()?;

        let endpoint = format!(
            "{endpoint}?{}&page={}&limit={limit}",
            query_string(&[("q", Some(query))]),
            page.unwrap_or(1)
        );

        self.request_json(Method::GET, &endpoint, None)
            .await
            .map_err(|error| match error {
                GitfleetError::NotFound(_) => GitfleetError::from(NotFoundError::new(
                    "Resource not found. Code search needs an existing repository and Gitea 29 or newer.",
                )),
                error => error,
            })
    }

    pub(super) async fn find_code_in(
        &self,
        query: &str,
        repo: Option<&str>,
        language: Option<&str>,
        limit: u32,
        page: Option<u32>,
    ) -> Result<Vec<CodeSearchResult>, GitfleetError> {
        // The search of one repository knows no language, the one of the whole server does.
        let (endpoint, query) = match (repo, language) {
            (Some(repo), None) => (repo_path(repo, &["code", "search"]), query.to_string()),
            _ => {
                let mut query = query.to_string();

                if let Some(repo) = repo {
                    query.push_str(&format!(" repo:{repo}"));
                }

                if let Some(language) = language {
                    query.push_str(&format!(" language:{language}"));
                }

                ("/search/code".to_string(), query)
            }
        };

        let found = self.find_code(&endpoint, &query, limit, page).await?;

        Ok(found
            .items
            .into_iter()
            .map(|file| CodeSearchResult {
                file: file.path,
                repo: file.repository.full_name,
                url: file.html_url,
            })
            .collect())
    }
}

#[async_trait::async_trait]
impl SearchOps for ProviderClient {
    async fn search_issues(
        &self,
        query: &str,
        sort: Option<&str>,
        order: Option<&str>,
        limit: u32,
        page: Option<u32>,
    ) -> Result<SearchResult<serde_json::Value>, GitfleetError> {
        let sort = self.flavor().issue_search_order(sort, order)?;

        let endpoint = format!(
            "/repos/issues/search?{}",
            query_string(&[
                ("q", Some(query)),
                ("type", Some("issues")),
                ("state", Some("all")),
                ("sort", sort),
            ])
        );

        let found = self.get_slice(&endpoint, limit, page).await?;

        Ok(SearchResult {
            total_count: found.total.unwrap_or(found.items.len()) as u64,
            incomplete_results: false,
            items: found.items,
        })
    }

    async fn search_repos(
        &self,
        query: &str,
        sort: Option<&str>,
        order: Option<&str>,
        limit: u32,
        page: Option<u32>,
    ) -> Result<SearchResult<serde_json::Value>, GitfleetError> {
        let endpoint = format!(
            "/repos/search?{}",
            query_string(&[("q", Some(query)), ("sort", sort), ("order", order)])
        );

        let found = self
            .get_wrapped_slice(&endpoint, limit, page, |found: FoundRepositories| {
                (found.data, None)
            })
            .await?;

        Ok(SearchResult {
            total_count: found.total.unwrap_or(found.items.len()) as u64,
            incomplete_results: false,
            items: found
                .items
                .into_iter()
                .map(WireRepository::search_item)
                .collect(),
        })
    }

    async fn search_code(
        &self,
        query: &str,
        limit: u32,
        page: Option<u32>,
    ) -> Result<SearchResult<serde_json::Value>, GitfleetError> {
        let found = self.find_code("/search/code", query, limit, page).await?;

        Ok(SearchResult {
            total_count: found.total_count,
            incomplete_results: found.incomplete_results,
            items: found
                .items
                .into_iter()
                .map(|file| {
                    serde_json::json!({
                        "path": file.path,
                        "repository": { "full_name": file.repository.full_name },
                        "html_url": file.html_url,
                    })
                })
                .collect(),
        })
    }
}
