use base64::Engine;

use gitfleet_core::constants::{
    MAX_HTTP_RESPONSE_BYTES, MAX_PAGINATION_ITEMS, MAX_PAGINATION_PAGES,
};
use gitfleet_core::errors::GitfleetError;

pub mod gitea;
pub mod github;
pub mod gitlab;
pub mod registry;

mod path;
mod retry;
mod transport;

pub use gitea::GiteaProvider;
pub use github::GitHubProvider;
pub use gitlab::GitLabProvider;
pub use registry::ProviderRegistry;

pub(crate) fn decode_file_content(
    mut data: serde_json::Value,
) -> Result<serde_json::Value, GitfleetError> {
    let is_base64 = data
        .get("encoding")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|encoding| encoding.eq_ignore_ascii_case("base64"));

    if !is_base64 {
        return Ok(data);
    }

    let Some(content) = data.get("content").and_then(serde_json::Value::as_str) else {
        return Ok(data);
    };

    let compact = content
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect::<String>();
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(compact)
        .map_err(|error| GitfleetError::new(format!("Failed to decode file content: {error}")))?;
    let decoded = String::from_utf8(decoded)
        .map_err(|error| GitfleetError::new(format!("File content is not valid UTF-8: {error}")))?;

    if let Some(object) = data.as_object_mut() {
        object.insert("content".to_string(), serde_json::Value::String(decoded));
        object.insert(
            "encoding".to_string(),
            serde_json::Value::String("utf-8".to_string()),
        );
    }

    Ok(data)
}

#[cfg(test)]
mod content_tests {
    use super::*;

    #[test]
    fn decodes_base64_file_content() {
        let data = serde_json::json!({"content": "aGVsbG8=", "encoding": "base64"});
        let decoded = decode_file_content(data).unwrap();

        assert_eq!(decoded["content"], "hello");
        assert_eq!(decoded["encoding"], "utf-8");
    }

    #[test]
    fn preserves_plain_file_content() {
        let data = serde_json::json!({"content": "hello", "encoding": "text"});
        let decoded = decode_file_content(data.clone()).unwrap();

        assert_eq!(decoded, data);
    }
}

pub(crate) fn validate_relative_endpoint(endpoint: &str) -> Result<(), GitfleetError> {
    if !endpoint.starts_with('/')
        || endpoint.contains("://")
        || endpoint.contains('#')
        || endpoint.chars().any(char::is_control)
    {
        return Err(GitfleetError::new(
            "Provider endpoint must be a relative path beginning with '/'.",
        ));
    }

    let path = endpoint.split('?').next().unwrap_or(endpoint);

    // URLs treat a backslash in the path as a slash, so it would separate segments unseen.
    if path.split('/').any(|segment| {
        segment == "."
            || segment == ".."
            || segment.contains('\\')
            || segment.to_ascii_lowercase().contains("%2e")
    }) {
        return Err(GitfleetError::new(
            "Provider endpoint must not contain path traversal segments.",
        ));
    }

    Ok(())
}

pub(crate) async fn parse_json<T: serde::de::DeserializeOwned>(
    response: reqwest::Response,
) -> Result<T, GitfleetError> {
    let body = read_response_bytes(response).await?;

    serde_json::from_slice(&body)
        .map_err(|error| GitfleetError::new(format!("Failed to parse provider response: {error}")))
}

/// The most that a list reads. More would take very long, and use up the requests of an hour.
pub(crate) fn too_many_entries() -> GitfleetError {
    GitfleetError::new(format!(
        "This list has more than {MAX_PAGINATION_ITEMS} entries or {MAX_PAGINATION_PAGES} pages. \
         Read it page by page with gitfleet api."
    ))
}

/// Adds the entries of a page to the pages before it, and says how many it has.
pub(crate) fn add_page(
    whole: &mut Option<serde_json::Value>,
    mut page: serde_json::Value,
) -> Result<usize, GitfleetError> {
    let count = list_in(&mut page).map_or(0, |list| list.len());

    match whole.as_mut() {
        None => *whole = Some(page),

        Some(whole) => match (list_in(whole), list_in(&mut page)) {
            (Some(all), Some(more)) => all.append(more),
            (None, Some(_)) => {
                return Err(GitfleetError::new(
                    "The pages of this list do not fit together.",
                ));
            }
            _ => {}
        },
    }

    Ok(count)
}

fn list_in(answer: &mut serde_json::Value) -> Option<&mut Vec<serde_json::Value>> {
    match answer {
        serde_json::Value::Array(list) => Some(list),
        serde_json::Value::Object(fields) => {
            fields.values_mut().find_map(|field| field.as_array_mut())
        }
        _ => None,
    }
}

/// Parses the answer to a change. A provider may answer a successful change with no body
/// at all, and reporting that as a failure invites a second run of a change that worked.
pub(crate) async fn parse_json_or_done(
    response: reqwest::Response,
) -> Result<serde_json::Value, GitfleetError> {
    let body = read_response_bytes(response).await?;

    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(serde_json::json!({"status": "done"}));
    }

    serde_json::from_slice(&body)
        .map_err(|error| GitfleetError::new(format!("Failed to parse provider response: {error}")))
}

pub(crate) async fn parse_graphql(
    response: reqwest::Response,
    operation: &str,
) -> Result<serde_json::Value, GitfleetError> {
    let value: serde_json::Value = parse_json(response).await?;

    validate_graphql_response(value, operation)
}

fn validate_graphql_response(
    value: serde_json::Value,
    operation: &str,
) -> Result<serde_json::Value, GitfleetError> {
    let Some(errors) = value.get("errors") else {
        return Ok(value);
    };

    let messages = errors.as_array().ok_or_else(|| {
        GitfleetError::new(format!(
            "GitHub GraphQL {operation} returned an invalid errors payload."
        ))
    })?;

    if messages.is_empty() {
        return Ok(value);
    }

    let details = messages
        .iter()
        .take(5)
        .filter_map(|error| error.get("message").and_then(serde_json::Value::as_str))
        .map(|message| message.chars().take(500).collect::<String>())
        .collect::<Vec<_>>()
        .join("; ");

    let details = if details.is_empty() {
        "The provider did not include an error message.".to_string()
    } else {
        details
    };

    Err(GitfleetError::new(format!(
        "GitHub GraphQL {operation} failed: {details}"
    )))
}

async fn read_response_bytes(mut response: reqwest::Response) -> Result<Vec<u8>, GitfleetError> {
    if response
        .content_length()
        .is_some_and(|length| length > MAX_HTTP_RESPONSE_BYTES as u64)
    {
        return Err(GitfleetError::new(format!(
            "Provider response exceeds the {} MiB limit.",
            MAX_HTTP_RESPONSE_BYTES / (1024 * 1024)
        )));
    }

    let mut body = Vec::with_capacity(
        response
            .content_length()
            .map(|length| length as usize)
            .unwrap_or_default()
            .min(MAX_HTTP_RESPONSE_BYTES),
    );

    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| GitfleetError::new(format!("Failed to read provider response: {error}")))?
    {
        if chunk.len() > MAX_HTTP_RESPONSE_BYTES.saturating_sub(body.len()) {
            return Err(GitfleetError::new(format!(
                "Provider response exceeds the {} MiB limit.",
                MAX_HTTP_RESPONSE_BYTES / (1024 * 1024)
            )));
        }

        body.extend_from_slice(&chunk);
    }

    Ok(body)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{add_page, validate_graphql_response, validate_relative_endpoint};

    #[test]
    fn pages_become_one_list_in_their_order() {
        let mut whole = None;

        for page in [
            json!({"total_count": 3, "runners": [1, 2]}),
            json!({"runners": []}),
            json!({"runners": [3]}),
        ] {
            add_page(&mut whole, page).unwrap();
        }

        assert_eq!(whole, Some(json!({"total_count": 3, "runners": [1, 2, 3]})));
    }

    #[test]
    fn entries_without_a_place_are_an_error() {
        let mut whole = None;

        add_page(&mut whole, json!({"runners": null})).unwrap();

        assert!(add_page(&mut whole, json!({"runners": [1]})).is_err());
    }

    #[test]
    fn test_validate_relative_endpoint_accepts_provider_paths() {
        assert!(validate_relative_endpoint("/repos/org/repo?per_page=100").is_ok());
        assert!(validate_relative_endpoint("//mark_todos_as_done").is_ok());
    }

    #[test]
    fn test_validate_relative_endpoint_rejects_path_traversal() {
        for endpoint in [
            "/../admin",
            "/api/%2e%2e/admin",
            "/api/%2E./admin",
            "/api/.%2e/admin",
            "/..\\..\\..\\admin",
            "/api\\admin",
            "/%2e%2e\\admin",
        ] {
            assert!(validate_relative_endpoint(endpoint).is_err(), "{endpoint}");
        }

        assert!(validate_relative_endpoint("/search?q=a\\b..%2e").is_ok());
    }

    #[test]
    fn test_validate_graphql_response_accepts_data() {
        let response = serde_json::json!({"data": {"viewer": {"login": "octocat"}}});

        assert!(validate_graphql_response(response, "viewer query").is_ok());
    }

    #[test]
    fn test_validate_graphql_response_rejects_errors() {
        let response = serde_json::json!({
            "data": null,
            "errors": [{"message": "Resource not accessible"}]
        });

        let error = validate_graphql_response(response, "project deletion").unwrap_err();

        assert!(error.to_string().contains("project deletion failed"));
        assert!(error.to_string().contains("Resource not accessible"));
    }

    #[test]
    fn test_validate_graphql_response_rejects_malformed_errors() {
        let response = serde_json::json!({"errors": "invalid"});

        let error = validate_graphql_response(response, "query").unwrap_err();

        assert!(error.to_string().contains("invalid errors payload"));
    }
}
