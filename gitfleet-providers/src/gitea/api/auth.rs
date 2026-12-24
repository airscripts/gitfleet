use gitfleet_core::errors::GitfleetError;
use gitfleet_core::provider::AuthOps;
use gitfleet_core::types::{AuthStatus, AuthUser};
use reqwest::Method;

use crate::gitea::client::ProviderClient;

#[derive(serde::Deserialize)]
struct WireUser {
    login: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    avatar_url: String,
    #[serde(default)]
    full_name: String,
}

#[async_trait::async_trait]
impl AuthOps for ProviderClient {
    async fn get_authenticated_user(&self) -> Result<AuthStatus, GitfleetError> {
        let user: WireUser = self.request_json(Method::GET, "/user", None).await?;

        Ok(AuthStatus {
            user: AuthUser {
                login: user.login,
                html_url: user.html_url,
                avatar_url: user.avatar_url,
                name: Some(user.full_name).filter(|name| !name.is_empty()),
            },
            // The answer does not say which scopes the token has.
            scopes: vec![],
        })
    }
}
