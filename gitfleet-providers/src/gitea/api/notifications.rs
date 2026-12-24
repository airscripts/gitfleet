use gitfleet_core::errors::GitfleetError;
use gitfleet_core::provider::NotificationOps;
use gitfleet_core::types::Notification;
use reqwest::Method;

use crate::gitea::client::ProviderClient;
use crate::path::repo_path;

#[derive(serde::Deserialize)]
struct WireNotification {
    id: u64,
    repository: Option<WireRepositoryName>,
    subject: Option<WireSubject>,
    #[serde(default)]
    unread: bool,
    #[serde(default)]
    updated_at: String,
}

#[derive(serde::Deserialize)]
struct WireRepositoryName {
    full_name: String,
}

#[derive(Default, serde::Deserialize)]
struct WireSubject {
    #[serde(default)]
    title: String,
    #[serde(default, rename = "type")]
    kind: String,
}

impl WireNotification {
    fn normalized(self) -> Notification {
        let subject = self.subject.unwrap_or_default();

        Notification {
            id: self.id.to_string(),
            repository: self
                .repository
                .map(|repository| repository.full_name)
                .unwrap_or_default(),
            subject_title: subject.title,
            subject_type: subject.kind,
            // The server does not say why.
            reason: String::new(),
            unread: self.unread,
            updated_at: self.updated_at,
        }
    }
}

#[async_trait::async_trait]
impl NotificationOps for ProviderClient {
    async fn list_notifications(
        &self,
        all: bool,
        participating: bool,
        repo: Option<&str>,
    ) -> Result<Vec<Notification>, GitfleetError> {
        if participating {
            return Err(self
                .flavor()
                .unsupported("a list of only the notifications that you take part in"));
        }

        let path = match repo {
            Some(repo) => repo_path(repo, &["notifications"]),
            None => "/notifications".to_string(),
        };

        let notifications: Vec<WireNotification> =
            self.get_all(&format!("{path}?all={all}")).await?;

        Ok(notifications
            .into_iter()
            .map(WireNotification::normalized)
            .collect())
    }

    /// The server marks only those that are unread, so pinned ones stay pinned.
    async fn mark_notifications_read(&self) -> Result<(), GitfleetError> {
        self.request(Method::PUT, "/notifications?to-status=read", None)
            .await?;

        Ok(())
    }
}
