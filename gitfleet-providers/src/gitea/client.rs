use gitfleet_core::constants::{DEFAULT_PER_PAGE, MAX_PAGINATION_ITEMS, MAX_PAGINATION_PAGES};
use gitfleet_core::errors::{AuthError, GitfleetError, TokenRequiredError, UnprocessableError};
use gitfleet_core::provider::ProviderId;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue, LINK, LOCATION};
use reqwest::{Client, Method, Response, StatusCode};
use url::Url;

use crate::gitea::Flavor;

const API_PATH: &str = "/api/v1";
const MAX_REDIRECTS: usize = 5;
const MAX_REASON_LENGTH: usize = 200;
const LIMIT_PREFIX: &str = "x-ratelimit-";

/// Servers return at most 50 entries for a page unless their owner changes that, and shorten a
/// larger page without saying so.
const PAGE_SIZE: usize = 50;

/// Speaks the REST API that Forgejo and Gitea share.
///
/// Each server documents the version it runs under `/api/swagger`. The endpoints here come from
/// <https://codeberg.org/swagger.v1.json> and <https://gitea.com/swagger.v1.json>, and the rules
/// for tokens and pages from <https://forgejo.org/docs/latest/user/api-usage/> and
/// <https://docs.gitea.com/development/api-usage>.
pub struct ProviderClient {
    http: Client,
    base_url: String,
    token: Option<String>,
    flavor: Flavor,
}

/// Some entries of a list, and how many the server has in total when it says so.
pub struct Slice<T> {
    pub items: Vec<T>,
    pub total: Option<usize>,
}

#[derive(serde::Deserialize)]
struct ServerError {
    message: String,
}

struct Page<T> {
    items: Vec<T>,
    total: Option<usize>,
    has_next_link: bool,
}

impl<T> Page<T> {
    /// Some lists have only the total, some only the link, and some neither because they are
    /// never cut into pages.
    fn has_more(&self, seen: usize) -> bool {
        !self.items.is_empty()
            && (self.has_next_link || self.total.is_some_and(|total| total > seen))
    }
}

impl ProviderClient {
    /// `server_url` is where the website is, for example `https://git.example.com/git`.
    pub fn new(flavor: Flavor, server_url: &str, token: Option<String>) -> Self {
        // Redirects are followed below, because a token must not follow one to another server.
        let http = crate::transport::client_builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_default();

        Self {
            http,
            base_url: format!("{}{API_PATH}", server_url.trim_end_matches('/')),
            token,
            flavor,
        }
    }

    pub fn flavor(&self) -> Flavor {
        self.flavor
    }

    pub fn provider(&self) -> ProviderId {
        self.flavor.id()
    }

    pub async fn get_public(&self, endpoint: &str) -> Result<Response, GitfleetError> {
        self.send(Method::GET, endpoint, None, "").await
    }

    pub async fn request(
        &self,
        method: Method,
        endpoint: &str,
        body: Option<serde_json::Value>,
    ) -> Result<Response, GitfleetError> {
        self.request_with_secret(method, endpoint, body, "").await
    }

    /// Like `request`, for a body that holds a secret, which an error must not repeat.
    pub async fn request_with_secret(
        &self,
        method: Method,
        endpoint: &str,
        body: Option<serde_json::Value>,
        secret: &str,
    ) -> Result<Response, GitfleetError> {
        self.require_token()?;

        self.send(method, endpoint, body, secret).await
    }

    pub async fn request_json<T: serde::de::DeserializeOwned>(
        &self,
        method: Method,
        endpoint: &str,
        body: Option<serde_json::Value>,
    ) -> Result<T, GitfleetError> {
        let response = self.request(method, endpoint, body).await?;

        crate::parse_json(response).await
    }

    pub async fn get_all<T: serde::de::DeserializeOwned>(
        &self,
        endpoint: &str,
    ) -> Result<Vec<T>, GitfleetError> {
        self.get_all_wrapped(endpoint, |items: Vec<T>| (items, None))
            .await
    }

    /// Like `get_all`, for an answer that holds its list inside an object. `unwrap` returns the
    /// list, and the total where the object has it.
    pub async fn get_all_wrapped<W: serde::de::DeserializeOwned, T>(
        &self,
        endpoint: &str,
        unwrap: fn(W) -> (Vec<T>, Option<usize>),
    ) -> Result<Vec<T>, GitfleetError> {
        self.require_token()?;

        let mut all_items = Vec::new();

        for number in 1..=MAX_PAGINATION_PAGES as usize {
            let page = self.get_page(endpoint, number, PAGE_SIZE, unwrap).await?;
            let has_more = page.has_more(all_items.len() + page.items.len());

            if all_items.len().saturating_add(page.items.len()) > MAX_PAGINATION_ITEMS {
                return Err(GitfleetError::new(
                    "Pagination exceeded the configured item limit.",
                ));
            }

            all_items.extend(page.items);

            if !has_more {
                return Ok(all_items);
            }
        }

        Err(GitfleetError::new(
            "Pagination exceeded the configured page limit.",
        ))
    }

    /// Returns page `page` of `limit` entries, also when the server allows only smaller pages.
    pub async fn get_slice<T: serde::de::DeserializeOwned>(
        &self,
        endpoint: &str,
        limit: u32,
        page: Option<u32>,
    ) -> Result<Slice<T>, GitfleetError> {
        self.get_wrapped_slice(endpoint, limit, page, |items: Vec<T>| (items, None))
            .await
    }

    /// Like `get_slice`, with an `unwrap` as for `get_all_wrapped`.
    pub async fn get_wrapped_slice<W: serde::de::DeserializeOwned, T>(
        &self,
        endpoint: &str,
        limit: u32,
        page: Option<u32>,
        unwrap: fn(W) -> (Vec<T>, Option<usize>),
    ) -> Result<Slice<T>, GitfleetError> {
        self.require_token()?;

        let limit = limit.clamp(1, DEFAULT_PER_PAGE) as usize;
        let start = (page.unwrap_or(1).max(1) as usize - 1) * limit;

        let mut size = limit.min(PAGE_SIZE);
        let mut number = start / size + 1;
        let mut first = self.get_page(endpoint, number, size, unwrap).await?;

        // A page can be short because the list ends or because the server allows only smaller ones,
        // and then the pages do not start where they should. The first page tells which it is.
        if first.items.len() < size {
            let start_of_list = if number == 1 {
                first
            } else {
                self.get_page(endpoint, 1, size, unwrap).await?
            };

            let allowed = start_of_list.items.len();

            if allowed < size && start_of_list.has_more(allowed) {
                size = allowed;
                number = start / size + 1;
            }

            first = if number == 1 {
                start_of_list
            } else {
                self.get_page(endpoint, number, size, unwrap).await?
            };
        }

        let total = first.total;
        let mut has_more = first.has_more((number - 1) * size + first.items.len());
        let mut items: Vec<T> = first.items.into_iter().skip(start % size).collect();

        while items.len() < limit && has_more {
            number += 1;

            let next = self.get_page(endpoint, number, size, unwrap).await?;

            has_more = next.has_more((number - 1) * size + next.items.len());
            items.extend(next.items);
        }

        items.truncate(limit);

        Ok(Slice { items, total })
    }

    async fn get_page<W: serde::de::DeserializeOwned, T>(
        &self,
        endpoint: &str,
        number: usize,
        size: usize,
        unwrap: fn(W) -> (Vec<T>, Option<usize>),
    ) -> Result<Page<T>, GitfleetError> {
        let separator = if endpoint.contains('?') { '&' } else { '?' };
        let endpoint = format!("{endpoint}{separator}page={number}&limit={size}");

        let response = self.send(Method::GET, &endpoint, None, "").await?;

        let total = response
            .headers()
            .get("x-total-count")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok());

        // The link itself holds the address that the server believes to have, which is often wrong
        // behind a proxy. Only whether there is one counts, so a token cannot follow it either.
        let has_next_link = response
            .headers()
            .get(LINK)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.contains("rel=\"next\""));

        // An empty list is null in some answers.
        let list: Option<W> = crate::parse_json(response).await?;

        let (items, total_inside) = list.map(unwrap).unwrap_or_default();

        Ok(Page {
            items,
            total: total.or(total_inside),
            has_next_link,
        })
    }

    fn require_token(&self) -> Result<(), GitfleetError> {
        if self.token.is_some() {
            return Ok(());
        }

        Err(GitfleetError::from(TokenRequiredError::new(
            "This operation requires a token with appropriate scopes.",
            vec![],
        )))
    }

    async fn send(
        &self,
        method: Method,
        endpoint: &str,
        body: Option<serde_json::Value>,
        secret: &str,
    ) -> Result<Response, GitfleetError> {
        crate::validate_relative_endpoint(endpoint)?;

        let mut url = Url::parse(&format!("{}{endpoint}", self.base_url))
            .map_err(|error| GitfleetError::new(format!("Invalid provider address: {error}")))?;

        for _ in 0..=MAX_REDIRECTS {
            let response =
                crate::transport::send_with_retries(self.provider().name(), &method, || {
                    let request = self
                        .http
                        .request(method.clone(), url.clone())
                        .headers(self.headers()?);

                    Ok(match body.as_ref() {
                        Some(body) => request.json(body),
                        None => request,
                    })
                })
                .await?;

            if response.status().is_success() {
                crate::transport::validate_response_size(&response)?;

                return Ok(response);
            }

            let Some(target) = redirect_target(&url, &method, &response)? else {
                return Err(self.refusal(response, secret).await);
            };

            url = target;
        }

        Err(GitfleetError::new("The server redirected too many times."))
    }

    /// Forgejo and Gitea give the reason only in the answer, such as a missing scope or a branch that
    /// cannot be merged.
    async fn refusal(&self, response: Response, secret: &str) -> GitfleetError {
        let error = crate::transport::refusal(&response, self.token.is_some(), LIMIT_PREFIX);

        if !matches!(
            error,
            GitfleetError::Other(_) | GitfleetError::Unprocessable(_)
        ) {
            return error;
        }

        let reason = crate::parse_json::<ServerError>(response)
            .await
            .map(|error| {
                let hidden = self
                    .token
                    .as_deref()
                    .into_iter()
                    .chain(secret.split_whitespace());

                printable_reason(&error.message, hidden)
            })
            .unwrap_or_default();

        if reason.is_empty() {
            return error;
        }

        let explained = format!("{error} ({reason})");

        match error {
            GitfleetError::Unprocessable(_) => UnprocessableError::new(explained).into(),
            _ => GitfleetError::Other(explained),
        }
    }

    fn headers(&self) -> Result<HeaderMap, GitfleetError> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

        if let Some(token) = &self.token {
            let mut value = HeaderValue::from_str(&format!("token {token}")).map_err(|error| {
                GitfleetError::from(AuthError::new(format!("Invalid token: {error}")))
            })?;

            value.set_sensitive(true);
            headers.insert(AUTHORIZATION, value);
        }

        Ok(headers)
    }
}

/// The server chooses this text, so it is kept from filling or controlling the terminal, and from
/// repeating the token or another secret.
fn printable_reason<'a>(message: &str, hidden: impl Iterator<Item = &'a str>) -> String {
    let is_invisible = |character: char| {
        character.is_control()
            || matches!(character, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };

    let mut visible: String = message
        .chars()
        .filter(|character| !is_invisible(*character) || character.is_whitespace())
        .map(|character| {
            if is_invisible(character) {
                ' '
            } else {
                character
            }
        })
        .collect();

    for secret in hidden.filter(|secret| !secret.is_empty()) {
        visible = super::redaction::redact(&visible, secret);
    }

    visible.trim().chars().take(MAX_REASON_LENGTH).collect()
}

/// Servers redirect the old name of a renamed repository to the new one. That is followed on the
/// same server only, and only where the request stays what it is.
fn redirect_target(
    current: &Url,
    method: &Method,
    response: &Response,
) -> Result<Option<Url>, GitfleetError> {
    let status = response.status();

    if !matches!(
        status,
        StatusCode::MOVED_PERMANENTLY
            | StatusCode::FOUND
            | StatusCode::SEE_OTHER
            | StatusCode::TEMPORARY_REDIRECT
            | StatusCode::PERMANENT_REDIRECT
    ) {
        return Ok(None);
    }

    let target = response
        .headers()
        .get(LOCATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| current.join(value).ok())
        .ok_or_else(|| GitfleetError::new("The server redirected without a valid address."))?;

    if target.origin() != current.origin() {
        return Err(GitfleetError::new(format!(
            "The server redirected to {}. Gitfleet does not send a token there. If the server moved, add a profile with its new address.",
            target.origin().ascii_serialization()
        )));
    }

    let keeps_method = matches!(
        status,
        StatusCode::TEMPORARY_REDIRECT | StatusCode::PERMANENT_REDIRECT
    );

    if *method != Method::GET && !keeps_method {
        return Err(GitfleetError::new(format!(
            "The server redirected to {} instead of making the change. Use the new name of the repository.",
            target.path()
        )));
    }

    Ok(Some(target))
}
