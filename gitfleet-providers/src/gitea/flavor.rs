use gitfleet_core::errors::{GitfleetError, UnsupportedCapabilityError};
use gitfleet_core::provider::ProviderId;

/// Forgejo began as a copy of Gitea and still has nearly the same API. This is the only place
/// that knows where the two differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    Forgejo,
    Gitea,
}

impl Flavor {
    pub const fn id(self) -> ProviderId {
        match self {
            Flavor::Forgejo => ProviderId::Forgejo,
            Flavor::Gitea => ProviderId::Gitea,
        }
    }

    /// The name of the merge method in a merge request.
    pub const fn merge_field(self) -> &'static str {
        match self {
            Flavor::Forgejo => "Do",
            Flavor::Gitea => "do",
        }
    }

    pub const fn base_filter(self) -> &'static str {
        match self {
            Flavor::Forgejo => "base",
            Flavor::Gitea => "base_branch",
        }
    }

    pub fn head_filter(self) -> Result<&'static str, GitfleetError> {
        match self {
            Flavor::Forgejo => Ok("head"),
            Flavor::Gitea => Err(self.unsupported("a list of changes by their source branch")),
        }
    }

    /// Gitea has it from version 29 on, Forgejo has none.
    pub fn require_code_search(self) -> Result<(), GitfleetError> {
        match self {
            Flavor::Gitea => Ok(()),
            Flavor::Forgejo => Err(self.unsupported("code search")),
        }
    }

    /// Forgejo runs a workflow by the name of its file, but has no list of them.
    pub fn require_workflow_list(self) -> Result<(), GitfleetError> {
        match self {
            Flavor::Gitea => Ok(()),
            Flavor::Forgejo => Err(self.unsupported("reading pipeline definitions")),
        }
    }

    pub fn require_repository_license(self) -> Result<(), GitfleetError> {
        match self {
            Flavor::Gitea => Ok(()),
            Flavor::Forgejo => Err(self.unsupported("the license of a repository")),
        }
    }

    /// Whether secrets have a description next to their value.
    pub const fn describes_secrets(self) -> bool {
        matches!(self, Flavor::Gitea)
    }

    /// The setting that makes a protected branch hold for administrators too.
    pub const fn admin_rule_field(self) -> &'static str {
        match self {
            Flavor::Forgejo => "apply_to_admins",
            Flavor::Gitea => "block_admin_merge_override",
        }
    }

    /// Only Forgejo sorts found issues, and only by names that include the direction, such as
    /// `latest` and `oldest`.
    pub fn issue_search_order<'a>(
        self,
        sort: Option<&'a str>,
        order: Option<&str>,
    ) -> Result<Option<&'a str>, GitfleetError> {
        let unsupported = match self {
            Flavor::Forgejo => order.is_some(),
            Flavor::Gitea => sort.is_some() || order.is_some(),
        };

        if unsupported {
            let operation = match self {
                Flavor::Forgejo => "an order for issue search",
                Flavor::Gitea => "sorting for issue search",
            };

            return Err(self.unsupported(operation));
        }

        Ok(sort)
    }

    /// For an operation that is missing inside a capability that is otherwise there.
    pub fn unsupported(self, operation: &str) -> GitfleetError {
        GitfleetError::from(UnsupportedCapabilityError::operation(self.id(), operation))
    }
}
