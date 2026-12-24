use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gitfleet_core::errors::GitfleetError;
use gitfleet_core::provider::WikiOps;
use gitfleet_core::types::{WikiPage, WikiPageContent};
use reqwest::Method;

use crate::gitea::client::ProviderClient;
use crate::path::repo_path;

#[derive(Clone, serde::Deserialize)]
struct WirePage {
    title: String,
    /// The name in addresses, already encoded for them.
    sub_url: String,
}

#[derive(serde::Deserialize)]
struct WirePageContent {
    #[serde(flatten)]
    page: WirePage,
    #[serde(default)]
    content_base64: String,
}

impl WirePage {
    fn normalized(self) -> WikiPage {
        WikiPage {
            path: self.sub_url.clone(),
            title: self.title,
            format: "markdown".to_string(),
            filename: format!("{}.md", self.sub_url),
        }
    }

    /// The server chooses this name, so it must not lead anywhere else.
    fn endpoint(&self, repo: &str) -> Result<String, GitfleetError> {
        let is_one_segment = !self.sub_url.is_empty()
            && self.sub_url.bytes().all(|byte| {
                byte.is_ascii_alphanumeric()
                    || matches!(byte, b'%' | b'+' | b'-' | b'.' | b'_' | b'~')
            });

        if !is_one_segment {
            return Err(GitfleetError::new(
                "The server gave the wiki page an address that cannot be used.",
            ));
        }

        Ok(format!(
            "{}/{}",
            repo_path(repo, &["wiki", "page"]),
            self.sub_url
        ))
    }
}

impl WirePageContent {
    fn normalized(self) -> Result<WikiPageContent, GitfleetError> {
        let content = STANDARD
            .decode(self.content_base64)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .ok_or_else(|| GitfleetError::new("The wiki page is not readable as text."))?;

        Ok(WikiPageContent {
            page: self.page.normalized(),
            content,
        })
    }
}

impl ProviderClient {
    async fn wiki_pages(&self, repo: &str) -> Result<Vec<WirePage>, GitfleetError> {
        self.get_all(&repo_path(repo, &["wiki", "pages"])).await
    }

    /// Finds a page by its title or by the path that `wiki list` shows.
    async fn wiki_page(&self, repo: &str, page: &str) -> Result<WirePageContent, GitfleetError> {
        let direct = repo_path(repo, &["wiki", "page", page]);

        let missing = match self.request_json(Method::GET, &direct, None).await {
            Err(GitfleetError::NotFound(error)) => GitfleetError::NotFound(error),
            found => return found,
        };

        let listed = self
            .wiki_pages(repo)
            .await?
            .into_iter()
            .find(|listed| listed.sub_url == page || listed.title == page)
            .ok_or(missing)?;

        self.request_json(Method::GET, &listed.endpoint(repo)?, None)
            .await
    }
}

#[async_trait::async_trait]
impl WikiOps for ProviderClient {
    async fn list_wiki_pages(&self, repo: &str) -> Result<Vec<WikiPage>, GitfleetError> {
        let pages = match self.wiki_pages(repo).await {
            // A wiki without pages is not found either, unlike a repository that exists.
            Err(GitfleetError::NotFound(_)) => {
                self.request(Method::GET, &repo_path(repo, &[]), None)
                    .await?;

                Vec::new()
            }
            found => found?,
        };

        Ok(pages.into_iter().map(WirePage::normalized).collect())
    }

    async fn get_wiki_page(
        &self,
        repo: &str,
        page: &str,
    ) -> Result<WikiPageContent, GitfleetError> {
        self.wiki_page(repo, page).await?.normalized()
    }

    async fn create_wiki_page(
        &self,
        repo: &str,
        title: &str,
        content: &str,
    ) -> Result<WikiPageContent, GitfleetError> {
        let body = serde_json::json!({
            "title": title,
            "content_base64": STANDARD.encode(content),
        });

        let created: WirePageContent = self
            .request_json(Method::POST, &repo_path(repo, &["wiki", "new"]), Some(body))
            .await?;

        created.normalized()
    }

    /// Without the title, Forgejo renames the page to `unnamed`, and it creates a page that does
    /// not exist. So the page is read first.
    async fn update_wiki_page(
        &self,
        repo: &str,
        page: &str,
        content: &str,
    ) -> Result<WikiPageContent, GitfleetError> {
        let current = self.wiki_page(repo, page).await?.page;

        let body = serde_json::json!({
            "title": current.title,
            "content_base64": STANDARD.encode(content),
        });

        let updated: WirePageContent = self
            .request_json(Method::PATCH, &current.endpoint(repo)?, Some(body))
            .await?;

        updated.normalized()
    }

    async fn delete_wiki_page(&self, repo: &str, page: &str) -> Result<(), GitfleetError> {
        let current = self.wiki_page(repo, page).await?.page;

        self.request(Method::DELETE, &current.endpoint(repo)?, None)
            .await?;

        Ok(())
    }
}
