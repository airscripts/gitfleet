use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gitfleet_core::errors::{GitfleetError, NotFoundError, UnprocessableError};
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

#[derive(Clone, Copy, PartialEq)]
enum Purpose {
    Read,
    Change,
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

    /// Finds a page by its exact title, or else by the path that `wiki list` shows. The server also
    /// answers for a similar name, such as `a b` for `a-b`, and that would be the wrong page.
    ///
    /// The path of one page can be the title of another. After that one is gone, a repeated change
    /// would reach the first, so a change takes a path only where the title is not enough.
    async fn wiki_page(
        &self,
        repo: &str,
        page: &str,
        purpose: Purpose,
    ) -> Result<WirePageContent, GitfleetError> {
        let pages = self.wiki_pages(repo).await?;

        let with_title: Vec<_> = pages.iter().filter(|listed| listed.title == page).collect();

        let found = match with_title.as_slice() {
            [] => pages.iter().find(|listed| listed.sub_url == page),
            [found] => Some(*found),
            candidates => {
                let paths: Vec<_> = candidates
                    .iter()
                    .map(|candidate| candidate.sub_url.as_str())
                    .collect();

                return Err(GitfleetError::from(UnprocessableError::new(format!(
                    "Several wiki pages have the title '{page}'. Name one by its path: {}.",
                    paths.join(", ")
                ))));
            }
        };

        let found = found.ok_or_else(|| {
            GitfleetError::from(NotFoundError::new(format!(
                "Wiki page '{page}' was not found."
            )))
        })?;

        let has_own_title = pages
            .iter()
            .filter(|listed| listed.title == found.title)
            .count()
            == 1;

        if purpose == Purpose::Change && found.title != page && has_own_title {
            return Err(GitfleetError::from(UnprocessableError::new(format!(
                "'{page}' is the path of the wiki page '{}'. Use its title to change it.",
                found.title
            ))));
        }

        self.request_json(Method::GET, &found.endpoint(repo)?, None)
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
        self.wiki_page(repo, page, Purpose::Read)
            .await?
            .normalized()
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
        let current = self.wiki_page(repo, page, Purpose::Change).await?.page;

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
        let current = self.wiki_page(repo, page, Purpose::Change).await?.page;

        self.request(Method::DELETE, &current.endpoint(repo)?, None)
            .await?;

        Ok(())
    }
}
