use gitfleet_core::provider::{
    AuthOps, BrowseOps, CodeOps, GitProvider, IdentityOps, LabelOps, ProviderCapability,
    ProviderContext, ProviderId, RawApiOps, RepoOps, SearchOps,
};

use crate::gitea::Flavor;
use crate::gitea::client::ProviderClient;

static CAPABILITIES: &[ProviderCapability] = &[
    ProviderCapability::Repositories,
    ProviderCapability::Identity,
    ProviderCapability::Search,
    ProviderCapability::Code,
    ProviderCapability::Labels,
    ProviderCapability::Browsing,
    ProviderCapability::RawApi,
];

/// Forgejo or Gitea, depending on the flavor.
pub struct GiteaProvider {
    client: ProviderClient,
}

impl GiteaProvider {
    pub fn new(flavor: Flavor) -> Self {
        Self::with_host(flavor, flavor.id().default_host())
    }

    pub fn with_host(flavor: Flavor, host: &str) -> Self {
        Self::with_server_url(flavor, &gitfleet_core::server::web_url(host), None)
    }

    pub fn with_context(flavor: Flavor, context: &ProviderContext) -> Self {
        Self::with_server_url(
            flavor,
            &gitfleet_core::server::web_url(&context.host),
            context.token.clone(),
        )
    }

    pub fn with_server_url(flavor: Flavor, server_url: &str, token: Option<String>) -> Self {
        Self {
            client: ProviderClient::new(flavor, server_url, token),
        }
    }
}

impl GitProvider for GiteaProvider {
    fn id(&self) -> ProviderId {
        self.client.provider()
    }

    fn default_host(&self) -> &'static str {
        self.id().default_host()
    }

    fn capabilities(&self) -> &[ProviderCapability] {
        CAPABILITIES
    }

    fn auth_ops(&self) -> Option<&dyn AuthOps> {
        Some(&self.client)
    }

    fn repo_ops(&self) -> Option<&dyn RepoOps> {
        Some(&self.client)
    }

    fn identity_ops(&self) -> Option<&dyn IdentityOps> {
        Some(&self.client)
    }

    fn search_ops(&self) -> Option<&dyn SearchOps> {
        Some(&self.client)
    }

    fn code_ops(&self) -> Option<&dyn CodeOps> {
        Some(&self.client)
    }

    fn label_ops(&self) -> Option<&dyn LabelOps> {
        Some(&self.client)
    }

    fn browse_ops(&self) -> Option<&dyn BrowseOps> {
        Some(&self.client)
    }

    fn raw_api_ops(&self) -> Option<&dyn RawApiOps> {
        Some(&self.client)
    }
}
