use gitfleet_core::errors::{GitfleetError, NotFoundError};
use gitfleet_core::provider::RegistryOps;
use gitfleet_core::types::PackageSummary;

use crate::gitea::client::ProviderClient;
use crate::path::encode_segment;

#[derive(serde::Deserialize)]
struct WirePackage {
    id: u64,
    name: String,
    #[serde(rename = "type")]
    kind: String,
    owner: Option<WireOwner>,
    repository: Option<WireRepositoryName>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    created_at: String,
}

#[derive(serde::Deserialize)]
struct WireOwner {
    login: String,
}

#[derive(serde::Deserialize)]
struct WireRepositoryName {
    full_name: String,
}

impl WirePackage {
    fn summary(self) -> PackageSummary {
        PackageSummary {
            id: self.id,
            name: self.name,
            package_type: self.kind,
            visibility: String::new(),
            url: String::new(),
            html_url: self.html_url,
            created_at: self.created_at,
            updated_at: String::new(),
            owner: self.owner.map(|owner| owner.login).unwrap_or_default(),
            repository: self
                .repository
                .map(|repository| repository.full_name)
                .unwrap_or_default(),
        }
    }
}

fn packages_path(owner: &str, filters: &[(&str, &str)]) -> String {
    let query: Vec<String> = filters
        .iter()
        .map(|(name, value)| format!("{name}={}", urlencoding::encode(value)))
        .collect();

    let mut path = format!("/packages/{}", encode_segment(owner));

    if !query.is_empty() {
        path.push_str(&format!("?{}", query.join("&")));
    }

    path
}

#[async_trait::async_trait]
impl RegistryOps for ProviderClient {
    /// The server lists each version of a package on its own.
    async fn list_packages(
        &self,
        owner: &str,
        package_type: Option<&str>,
        limit: u32,
        page: Option<u32>,
    ) -> Result<Vec<PackageSummary>, GitfleetError> {
        let filters: Vec<_> = package_type
            .map(|kind| ("type", kind))
            .into_iter()
            .collect();

        let found = self
            .get_slice::<WirePackage>(&packages_path(owner, &filters), limit, page)
            .await?;

        Ok(found.items.into_iter().map(WirePackage::summary).collect())
    }

    /// Returns the newest version, and the names of all others with it.
    async fn get_package(
        &self,
        owner: &str,
        package_type: &str,
        package_name: &str,
    ) -> Result<serde_json::Value, GitfleetError> {
        let filters = [("type", package_type), ("q", package_name)];

        let mut versions: Vec<serde_json::Value> =
            self.get_all(&packages_path(owner, &filters)).await?;

        // The search also finds names that only contain this one.
        versions.retain(|package| {
            package["type"] == package_type && package["name"].as_str() == Some(package_name)
        });

        versions.sort_by_key(|package| std::cmp::Reverse(package["id"].as_u64()));

        let names: Vec<_> = versions
            .iter()
            .map(|package| package["version"].clone())
            .collect();

        let mut newest = versions
            .into_iter()
            .next()
            .ok_or_else(|| GitfleetError::from(NotFoundError::new("Package not found.")))?;

        newest["package_type"] = package_type.into();
        newest["versions"] = names.into();

        Ok(newest)
    }
}
