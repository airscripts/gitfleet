//! What every provider client does the same way: timeouts, retries, size limits, and the
//! translation of a refusal into an error.

use std::time::Duration;

use gitfleet_core::constants::{
    ERROR_NOT_FOUND, ERROR_RATE_LIMIT_AUTHENTICATED, ERROR_RATE_LIMIT_UNAUTHENTICATED,
    ERROR_UNAUTHORIZED, ERROR_UNEXPECTED, ERROR_UNPROCESSABLE, HTTP_TIMEOUT_SECONDS,
    MAX_HTTP_RESPONSE_BYTES, STATUS_FORBIDDEN, STATUS_NOT_FOUND, STATUS_RATE_LIMITED,
    STATUS_UNAUTHORIZED, STATUS_UNPROCESSABLE,
};
use gitfleet_core::errors::{
    AuthError, GitfleetError, NotFoundError, RateLimitError, TokenRequiredError, UnprocessableError,
};
use reqwest::{Client, ClientBuilder, Method, Request, RequestBuilder, Response};

const USER_AGENT: &str = concat!("gitfleet/", env!("CARGO_PKG_VERSION"));

pub fn client_builder() -> ClientBuilder {
    let timeout = Duration::from_secs(HTTP_TIMEOUT_SECONDS);

    Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(timeout)
        .timeout(timeout)
}

/// Sends a request until it gets an answer that a repeat would not change. That answer may still
/// be a refusal.
pub async fn send_with_retries(
    provider: &'static str,
    method: &Method,
    request: impl Fn() -> Result<RequestBuilder, GitfleetError>,
) -> Result<Response, GitfleetError> {
    if gitfleet_core::dry_run::is_on() {
        guard_change(&build(&request()?)?)?;
    }

    let mut attempt = 1;

    loop {
        let (delay, status) = match request()?.send().await {
            Ok(response) => {
                let status = response.status().as_u16();

                let delay = (!response.status().is_success())
                    .then(|| {
                        crate::retry::delay_for(
                            method,
                            Some(status),
                            Some(response.headers()),
                            attempt,
                        )
                    })
                    .flatten();

                let Some(delay) = delay else {
                    return Ok(response);
                };

                (delay, Some(status))
            }

            Err(error) => {
                let Some(delay) = crate::retry::delay_for(method, None, None, attempt) else {
                    return Err(GitfleetError::new(format!(
                        "Network request failed: {error}"
                    )));
                };

                (delay, None)
            }
        };

        tracing::warn!(
            provider,
            method = %method,
            ?status,
            attempt,
            ?delay,
            "retrying transient provider failure"
        );

        tokio::time::sleep(delay).await;
        attempt += 1;
    }
}

fn build(request: &RequestBuilder) -> Result<Request, GitfleetError> {
    request
        .try_clone()
        .and_then(|request| request.build().ok())
        .ok_or_else(|| GitfleetError::new("The request could not be checked for --dry-run."))
}

/// Lets only requests through that read. The address of a request can hold a secret in its query,
/// so only its path is shown.
fn guard_change(request: &Request) -> Result<(), GitfleetError> {
    if is_read(request) {
        return Ok(());
    }

    gitfleet_core::dry_run::guard(|| format!("{} {}", request.method(), request.url().path()))?;

    Ok(())
}

fn is_read(request: &Request) -> bool {
    if matches!(*request.method(), Method::GET | Method::HEAD) {
        return true;
    }

    *request.method() == Method::POST
        && matches!(request.url().path(), "/graphql" | "/api/graphql")
        && request
            .body()
            .and_then(|body| body.as_bytes())
            .is_some_and(is_graphql_query)
}

/// GraphQL also reads with POST. Whatever is not clearly a query counts as a change.
fn is_graphql_query(body: &[u8]) -> bool {
    let body: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    let document = body["query"].as_str().unwrap_or_default().trim_start();

    (document.starts_with("query") || document.starts_with('{'))
        && !document.contains("mutation")
        && !document.contains("subscription")
}

pub fn validate_response_size(response: &Response) -> Result<(), GitfleetError> {
    if response
        .content_length()
        .is_some_and(|length| length > MAX_HTTP_RESPONSE_BYTES as u64)
    {
        return Err(GitfleetError::new(
            "Provider response exceeded the configured size limit.",
        ));
    }

    Ok(())
}

/// `limit_prefix` is what the provider puts before `limit`, `remaining`, and `reset` in the names
/// of its rate limit headers.
pub fn refusal(response: &Response, has_token: bool, limit_prefix: &str) -> GitfleetError {
    let status = response.status().as_u16();

    if status == STATUS_UNAUTHORIZED && !has_token {
        return GitfleetError::from(TokenRequiredError::new(
            "This operation requires a token with appropriate scopes.",
            vec![],
        ));
    }

    let remaining = header_number::<u32>(response, &format!("{limit_prefix}remaining"));

    if status == STATUS_RATE_LIMITED || (status == STATUS_FORBIDDEN && remaining == Some(0)) {
        let limit = header_number(response, &format!("{limit_prefix}limit")).unwrap_or(0);
        let reset = header_number(response, &format!("{limit_prefix}reset")).unwrap_or(0);

        let reset_at = time::OffsetDateTime::from_unix_timestamp(reset)
            .unwrap_or(time::OffsetDateTime::UNIX_EPOCH);

        let message = if has_token {
            ERROR_RATE_LIMIT_AUTHENTICATED
        } else {
            ERROR_RATE_LIMIT_UNAUTHENTICATED
        };

        return GitfleetError::from(RateLimitError::new(
            message,
            reset_at,
            remaining.unwrap_or(0),
            limit,
        ));
    }

    match status {
        STATUS_UNAUTHORIZED => GitfleetError::from(AuthError::new(ERROR_UNAUTHORIZED)),
        STATUS_NOT_FOUND => GitfleetError::from(NotFoundError::new(ERROR_NOT_FOUND)),
        STATUS_UNPROCESSABLE => GitfleetError::from(UnprocessableError::new(ERROR_UNPROCESSABLE)),
        _ => GitfleetError::new(format!("{ERROR_UNEXPECTED}: {status}")),
    }
}

fn header_number<T: std::str::FromStr>(response: &Response, name: &str) -> Option<T> {
    response.headers().get(name)?.to_str().ok()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GITHUB_LIMITS: &str = "x-ratelimit-";
    const GITLAB_LIMITS: &str = "ratelimit-";

    fn answer(status: u16, headers: &[(&str, &str)]) -> Response {
        let mut builder = http::Response::builder().status(status);

        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }

        Response::from(builder.body(String::new()).unwrap())
    }

    #[test]
    fn only_requests_that_read_pass_a_dry_run() {
        let passes = |method: Method, path: &str, body: serde_json::Value| {
            let request = Client::new()
                .request(method, format!("https://git.example.com{path}"))
                .json(&body)
                .build()
                .unwrap();

            is_read(&request)
        };

        let query = |text: &str| serde_json::json!({ "query": text });

        assert!(passes(Method::GET, "/repos", serde_json::Value::Null));
        assert!(passes(Method::HEAD, "/repos", serde_json::Value::Null));
        assert!(passes(
            Method::POST,
            "/graphql",
            query("\n query($a: ID!) { a }")
        ));
        assert!(passes(
            Method::POST,
            "/api/graphql",
            query("{ viewer { login } }")
        ));

        for method in [Method::POST, Method::PUT, Method::PATCH, Method::DELETE] {
            assert!(!passes(method, "/repos", query("query { a }")));
        }

        for text in [
            "mutation { a }",
            "query A { a } mutation B { b }",
            "fragment F on A { a } mutation { b }",
            "",
        ] {
            assert!(!passes(Method::POST, "/graphql", query(text)), "{text}");
        }

        assert!(!passes(Method::PUT, "/graphql", query("query { a }")));
        assert!(!passes(
            Method::POST,
            "/repos/graphql",
            query("query { a }")
        ));
        assert!(!passes(Method::POST, "/graphql", serde_json::json!([])));
    }

    #[test]
    fn a_refusal_keeps_its_kind() {
        let kind = |status, has_token| refusal(&answer(status, &[]), has_token, GITHUB_LIMITS);

        assert!(matches!(kind(401, false), GitfleetError::TokenRequired(_)));
        assert!(matches!(kind(401, true), GitfleetError::Auth(_)));
        assert!(matches!(kind(404, true), GitfleetError::NotFound(_)));
        assert!(matches!(kind(422, true), GitfleetError::Unprocessable(_)));
        assert!(matches!(kind(429, true), GitfleetError::RateLimit(_)));

        assert_eq!(kind(500, true).to_string(), "Unexpected status code.: 500");
        assert_eq!(kind(403, true).to_string(), "Unexpected status code.: 403");
    }

    #[test]
    fn a_rate_limit_is_read_from_the_headers_of_the_provider() {
        for prefix in [GITHUB_LIMITS, GITLAB_LIMITS] {
            let headers = [
                (format!("{prefix}remaining"), "0"),
                (format!("{prefix}limit"), "5000"),
                (format!("{prefix}reset"), "1700000000"),
            ];
            let headers: Vec<(&str, &str)> = headers
                .iter()
                .map(|(name, value)| (name.as_str(), *value))
                .collect();

            for status in [403, 429] {
                let error = refusal(&answer(status, &headers), true, prefix);

                let GitfleetError::RateLimit(limit) = error else {
                    panic!("{status} is not a rate limit: {error}");
                };

                assert_eq!(limit.limit, 5000);
                assert_eq!(limit.remaining, 0);
                assert_eq!(limit.reset_at.unix_timestamp(), 1_700_000_000);
            }
        }
    }

    #[test]
    fn a_refusal_with_quota_left_is_not_a_rate_limit() {
        let response = answer(403, &[("x-ratelimit-remaining", "10")]);

        let error = refusal(&response, true, GITHUB_LIMITS);

        assert!(matches!(error, GitfleetError::Other(_)), "{error}");
    }

    #[test]
    fn a_rate_limit_without_a_token_suggests_a_login() {
        let error = refusal(&answer(429, &[]), false, GITHUB_LIMITS);

        assert!(error.to_string().contains("gitfleet auth login"), "{error}");
    }
}
