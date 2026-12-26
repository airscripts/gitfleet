use gitfleet_core::provider::{
    AccessOps, AuthOps, BrowseOps, ChangeOps, CodeOps, GitProvider, IdentityOps, IssueOps,
    LabelOps, LicenseOps, NotificationOps, PipelineOps, PlanningOps, PolicyOps, ProviderCapability,
    ProviderContext, ProviderId, RawApiOps, RegistryOps, ReleaseOps, RepoOps, ReviewOps, RunnerOps,
    SearchOps, SecretOps, TemplateOps, VariableOps, WebhookOps, WikiOps,
};

use crate::gitea::Flavor;
use crate::gitea::client::ProviderClient;

static CAPABILITIES: &[ProviderCapability] = &[
    ProviderCapability::Repositories,
    ProviderCapability::Changes,
    ProviderCapability::Reviews,
    ProviderCapability::Issues,
    ProviderCapability::Milestones,
    ProviderCapability::Releases,
    ProviderCapability::Identity,
    ProviderCapability::Search,
    ProviderCapability::Code,
    ProviderCapability::Labels,
    ProviderCapability::Browsing,
    ProviderCapability::Pipelines,
    ProviderCapability::Runners,
    ProviderCapability::Secrets,
    ProviderCapability::Variables,
    ProviderCapability::Webhooks,
    ProviderCapability::Access,
    ProviderCapability::RepositoryPolicies,
    ProviderCapability::TagProtection,
    ProviderCapability::Notifications,
    ProviderCapability::Wiki,
    ProviderCapability::Registry,
    ProviderCapability::Templates,
    ProviderCapability::Licenses,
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

    fn change_ops(&self) -> Option<&dyn ChangeOps> {
        Some(&self.client)
    }

    fn review_ops(&self) -> Option<&dyn ReviewOps> {
        Some(&self.client)
    }

    fn issue_ops(&self) -> Option<&dyn IssueOps> {
        Some(&self.client)
    }

    fn planning_ops(&self) -> Option<&dyn PlanningOps> {
        Some(&self.client)
    }

    fn release_ops(&self) -> Option<&dyn ReleaseOps> {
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

    fn pipeline_ops(&self) -> Option<&dyn PipelineOps> {
        Some(&self.client)
    }

    fn wiki_ops(&self) -> Option<&dyn WikiOps> {
        Some(&self.client)
    }

    fn registry_ops(&self) -> Option<&dyn RegistryOps> {
        Some(&self.client)
    }

    fn runner_ops(&self) -> Option<&dyn RunnerOps> {
        Some(&self.client)
    }

    fn webhook_ops(&self) -> Option<&dyn WebhookOps> {
        Some(&self.client)
    }

    fn access_ops(&self) -> Option<&dyn AccessOps> {
        Some(&self.client)
    }

    fn policy_ops(&self) -> Option<&dyn PolicyOps> {
        Some(&self.client)
    }

    fn notification_ops(&self) -> Option<&dyn NotificationOps> {
        Some(&self.client)
    }

    fn template_ops(&self) -> Option<&dyn TemplateOps> {
        Some(&self.client)
    }

    fn secret_ops(&self) -> Option<&dyn SecretOps> {
        Some(&self.client)
    }

    fn variable_ops(&self) -> Option<&dyn VariableOps> {
        Some(&self.client)
    }

    fn license_ops(&self) -> Option<&dyn LicenseOps> {
        Some(&self.client)
    }

    fn raw_api_ops(&self) -> Option<&dyn RawApiOps> {
        Some(&self.client)
    }
}
