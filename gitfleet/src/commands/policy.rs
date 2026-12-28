use clap::Subcommand;
use gitfleet_core::errors::{GitfleetError, UnsupportedCapabilityError};
use gitfleet_core::provider::ProviderCapability;

use crate::app::App;

#[derive(Subcommand, Debug)]
pub enum PolicyCommand {
    #[command(about = "Branch protection commands.")]
    BranchProtection {
        #[command(subcommand)]
        subcommand: BranchProtectionSubcommand,
    },

    #[command(about = "Tag protection commands.")]
    TagProtection {
        #[command(subcommand)]
        subcommand: TagProtectionSubcommand,
    },
}

#[derive(Subcommand, Debug)]
pub enum BranchProtectionSubcommand {
    #[command(about = "Get branch protection.")]
    Get {
        branch: String,
        #[arg(long)]
        repo: Option<String>,
    },

    #[command(about = "Set branch protection.")]
    Set {
        branch: String,
        #[arg(long)]
        repo: Option<String>,
    },

    #[command(about = "Delete branch protection.")]
    Delete {
        branch: String,
        #[arg(long)]
        repo: Option<String>,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum TagProtectionSubcommand {
    #[command(about = "List tag protection rules.")]
    List {
        #[arg(long)]
        repo: Option<String>,
    },

    #[command(about = "Create a tag protection rule.")]
    Create {
        pattern: String,
        #[arg(long)]
        repo: Option<String>,
    },

    #[command(about = "Delete a tag protection rule.")]
    Delete {
        identifier: String,
        #[arg(long)]
        repo: Option<String>,
        #[arg(long)]
        yes: bool,
    },
}

pub async fn run(cmd: PolicyCommand, app: &App) -> Result<(), GitfleetError> {
    match cmd {
        PolicyCommand::BranchProtection { subcommand } => {
            run_branch_protection(subcommand, app).await
        }

        PolicyCommand::TagProtection { subcommand } => run_tag_protection(subcommand, app).await,
    }
}

async fn run_branch_protection(
    cmd: BranchProtectionSubcommand,
    app: &App,
) -> Result<(), GitfleetError> {
    let p = app.provider()?;

    match cmd {
        BranchProtectionSubcommand::Get { branch, repo } => {
            let repo_str = crate::repo_util::resolve_repo(&repo)?;

            let ops = p.policy_ops().ok_or_else(|| {
                GitfleetError::from(UnsupportedCapabilityError::new(
                    p.id(),
                    ProviderCapability::RepositoryPolicies,
                ))
            })?;

            let data = ops.get_branch_protection(&repo_str, &branch).await?;

            if app.renderer().is_json() {
                app.renderer().write_result(&data);
            } else {
                app.renderer().render_summary(
                    "Branch Protection",
                    &[("Branch", branch), ("Enabled", "true".to_string())],
                );
            }

            Ok(())
        }

        BranchProtectionSubcommand::Set { branch, repo } => {
            let repo_str = crate::repo_util::resolve_repo(&repo)?;

            let ops = p.policy_ops().ok_or_else(|| {
                GitfleetError::from(UnsupportedCapabilityError::new(
                    p.id(),
                    ProviderCapability::RepositoryPolicies,
                ))
            })?;

            let input = serde_json::json!({
                "required_status_checks": null,
                "enforce_admins": true,
                "required_pull_request_reviews": null,
                "restrictions": null,
            });

            let data = ops.protect_branch(&repo_str, &branch, input).await?;

            if app.renderer().is_json() {
                app.renderer().write_result(&data);
            } else if data["changed"] == false {
                app.renderer().render_info_box(
                    "Branch protection left unchanged",
                    &format!("A rule covers '{branch}' already. Nothing was changed."),
                );
                app.renderer().render_key_values(&rule_settings(&data));
            } else {
                app.renderer().render_success_box(
                    "Branch protection set",
                    &format!("Protection enabled for branch '{branch}'"),
                );

                if let Some(note) = data["note"].as_str() {
                    app.renderer()
                        .write_value(&gitfleet_core::output::plain(note));
                }
            }

            Ok(())
        }

        BranchProtectionSubcommand::Delete { branch, repo, yes } => {
            let repo_str = crate::repo_util::resolve_repo(&repo)?;

            if app.dry_run() {
                app.preview(
                    serde_json::json!({
                        "dry_run": true,
                        "action": "delete",
                        "target": format!("{repo_str} branch protection {branch}"),
                    }),
                    format!("Would delete branch protection for '{branch}' from {repo_str}"),
                );
            }

            gitfleet_core::prompt::confirm_destructive(
                &format!("Delete branch protection for '{branch}'?"),
                app.renderer().mode(),
                app.renderer().yes() || yes,
            )?;

            let ops = p.policy_ops().ok_or_else(|| {
                GitfleetError::from(UnsupportedCapabilityError::new(
                    p.id(),
                    ProviderCapability::RepositoryPolicies,
                ))
            })?;

            ops.unprotect_branch(&repo_str, &branch).await?;

            app.renderer().render_success_box(
                "Branch protection removed",
                &format!("Protection removed for branch '{branch}'"),
            );

            Ok(())
        }
    }
}

/// What a rule that is there already enforces, in the words of its server. The name of a rule can be
/// a pattern that covers more branches.
fn rule_settings(rule: &serde_json::Value) -> Vec<(&'static str, String)> {
    if rule.get("rule_name").is_some() {
        gitea_rule_settings(rule)
    } else if rule.get("name").is_some() {
        gitlab_rule_settings(rule)
    } else {
        github_protection_settings(rule)
    }
}

fn gitea_rule_settings(rule: &serde_json::Value) -> Vec<(&'static str, String)> {
    let direct_pushes = match (&rule["enable_push"], &rule["enable_push_whitelist"]) {
        (serde_json::Value::Bool(true), serde_json::Value::Bool(true)) => "Some people",
        (serde_json::Value::Bool(true), _) => "Everybody who can write",
        _ => "Nobody",
    };

    let holds_for_administrators = ["apply_to_admins", "block_admin_merge_override"]
        .iter()
        .any(|field| rule[*field] == true);

    vec![
        ("Rule", text(&rule["rule_name"])),
        (
            "Required Approvals",
            rule["required_approvals"].as_u64().unwrap_or(0).to_string(),
        ),
        ("Direct Pushes", direct_pushes.to_string()),
        (
            "Holds For Administrators",
            yes_or_no(holds_for_administrators),
        ),
    ]
}

fn gitlab_rule_settings(rule: &serde_json::Value) -> Vec<(&'static str, String)> {
    let allowed = |field: &str| {
        let levels: Vec<_> = rule[field]
            .as_array()
            .into_iter()
            .flatten()
            .map(|level| text(&level["access_level_description"]))
            .collect();

        if levels.is_empty() {
            "Not shown".to_string()
        } else {
            levels.join(", ")
        }
    };

    vec![
        ("Rule", text(&rule["name"])),
        ("Allowed To Push", allowed("push_access_levels")),
        ("Allowed To Merge", allowed("merge_access_levels")),
        ("Force Pushes", yes_or_no(rule["allow_force_push"] == true)),
    ]
}

fn github_protection_settings(protection: &serde_json::Value) -> Vec<(&'static str, String)> {
    let reviews = &protection["required_pull_request_reviews"];

    let approvals = reviews["required_approving_review_count"]
        .as_u64()
        .unwrap_or(0);

    vec![
        (
            "Changes Need A Pull Request",
            yes_or_no(reviews.is_object()),
        ),
        ("Required Approvals", approvals.to_string()),
        (
            "Required Checks",
            yes_or_no(protection["required_status_checks"].is_object()),
        ),
        (
            "Pushes Are Restricted",
            yes_or_no(protection["restrictions"].is_object()),
        ),
        (
            "Holds For Administrators",
            yes_or_no(protection["enforce_admins"]["enabled"] == true),
        ),
    ]
}

/// The words of a server cannot hide or recolor the settings around them.
fn text(value: &serde_json::Value) -> String {
    gitfleet_core::output::plain(value.as_str().unwrap_or_default())
}

fn yes_or_no(value: bool) -> String {
    if value { "Yes" } else { "No" }.to_string()
}

async fn run_tag_protection(cmd: TagProtectionSubcommand, app: &App) -> Result<(), GitfleetError> {
    let p = app.provider()?;

    match cmd {
        TagProtectionSubcommand::List { repo } => {
            let repo_str = crate::repo_util::resolve_repo(&repo)?;

            let ops = p.policy_ops().ok_or_else(|| {
                GitfleetError::from(UnsupportedCapabilityError::new(
                    p.id(),
                    ProviderCapability::RepositoryPolicies,
                ))
            })?;

            let rules = ops.list_tag_protection(&repo_str).await?;

            if app.renderer().is_json() {
                let json = serde_json::to_value(&rules)
                    .map_err(|e| GitfleetError::new(format!("Failed to serialize: {e}")))?;

                app.renderer().write_result(&json);
            } else {
                let rows: Vec<serde_json::Value> = rules
                    .iter()
                    .map(|r| {
                        serde_json::json!({
                            "IDENTIFIER": r.identifier,
                            "PATTERN": r.pattern,
                            "CREATED": r.created_at,
                        })
                    })
                    .collect();

                app.renderer().render_table_titled(
                    &rows,
                    Some("No tag protection rules found."),
                    Some("Tag Protection Rules"),
                    Some(&["IDENTIFIER", "PATTERN", "CREATED"]),
                );
            }

            Ok(())
        }

        TagProtectionSubcommand::Create { pattern, repo } => {
            let repo_str = crate::repo_util::resolve_repo(&repo)?;

            let ops = p.policy_ops().ok_or_else(|| {
                GitfleetError::from(UnsupportedCapabilityError::new(
                    p.id(),
                    ProviderCapability::RepositoryPolicies,
                ))
            })?;

            let result = ops.create_tag_protection(&repo_str, &pattern).await?;

            if app.renderer().is_json() {
                let json = serde_json::to_value(&result)
                    .map_err(|e| GitfleetError::new(format!("Failed to serialize: {e}")))?;

                app.renderer().write_result(&json);
            } else {
                app.renderer().render_success_box(
                    "Tag protection rule created",
                    &format!(
                        "Pattern '{pattern}' protected (identifier: {})",
                        result.identifier
                    ),
                );
            }

            Ok(())
        }

        TagProtectionSubcommand::Delete {
            identifier,
            repo,
            yes,
        } => {
            let repo_str = crate::repo_util::resolve_repo(&repo)?;

            if app.dry_run() {
                app.preview(
                    serde_json::json!({
                        "dry_run": true,
                        "action": "delete",
                        "target": format!("{repo_str} tag protection rule {identifier}"),
                    }),
                    format!("Would delete tag protection rule {identifier} from {repo_str}"),
                );
            }

            gitfleet_core::prompt::confirm_destructive(
                &format!("Delete tag protection rule {identifier}?"),
                app.renderer().mode(),
                app.renderer().yes() || yes,
            )?;

            let ops = p.policy_ops().ok_or_else(|| {
                GitfleetError::from(UnsupportedCapabilityError::new(
                    p.id(),
                    ProviderCapability::RepositoryPolicies,
                ))
            })?;

            ops.delete_tag_protection(&repo_str, &identifier).await?;

            app.renderer()
                .render_success_box("Tag protection rule deleted", &identifier);

            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers;
    use super::*;

    #[tokio::test]
    async fn test_branch_protection_get() {
        let app = test_helpers::make_app();

        run(
            PolicyCommand::BranchProtection {
                subcommand: BranchProtectionSubcommand::Get {
                    branch: "main".into(),
                    repo: Some("org/repo".into()),
                },
            },
            &app,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_branch_protection_get_json() {
        let app = test_helpers::make_app_json();

        run(
            PolicyCommand::BranchProtection {
                subcommand: BranchProtectionSubcommand::Get {
                    branch: "main".into(),
                    repo: Some("org/repo".into()),
                },
            },
            &app,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_branch_protection_get_no_caps() {
        let app = test_helpers::make_app_no_caps();

        let result = run(
            PolicyCommand::BranchProtection {
                subcommand: BranchProtectionSubcommand::Get {
                    branch: "main".into(),
                    repo: Some("org/repo".into()),
                },
            },
            &app,
        )
        .await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_branch_protection_set() {
        let app = test_helpers::make_app();

        run(
            PolicyCommand::BranchProtection {
                subcommand: BranchProtectionSubcommand::Set {
                    branch: "main".into(),
                    repo: Some("org/repo".into()),
                },
            },
            &app,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_branch_protection_set_json() {
        let app = test_helpers::make_app_json();

        run(
            PolicyCommand::BranchProtection {
                subcommand: BranchProtectionSubcommand::Set {
                    branch: "main".into(),
                    repo: Some("org/repo".into()),
                },
            },
            &app,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_branch_protection_delete_dry_run() {
        let app = test_helpers::make_app_dry_run();

        run(
            PolicyCommand::BranchProtection {
                subcommand: BranchProtectionSubcommand::Delete {
                    branch: "main".into(),
                    repo: Some("org/repo".into()),
                    yes: true,
                },
            },
            &app,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_branch_protection_delete_with_yes() {
        let app = test_helpers::make_app();

        run(
            PolicyCommand::BranchProtection {
                subcommand: BranchProtectionSubcommand::Delete {
                    branch: "main".into(),
                    repo: Some("org/repo".into()),
                    yes: true,
                },
            },
            &app,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_branch_protection_delete_json() {
        let app = test_helpers::make_app_json();

        run(
            PolicyCommand::BranchProtection {
                subcommand: BranchProtectionSubcommand::Delete {
                    branch: "main".into(),
                    repo: Some("org/repo".into()),
                    yes: true,
                },
            },
            &app,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_tag_protection_list() {
        let app = test_helpers::make_app();

        run(
            PolicyCommand::TagProtection {
                subcommand: TagProtectionSubcommand::List {
                    repo: Some("org/repo".into()),
                },
            },
            &app,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_tag_protection_list_json() {
        let app = test_helpers::make_app_json();

        run(
            PolicyCommand::TagProtection {
                subcommand: TagProtectionSubcommand::List {
                    repo: Some("org/repo".into()),
                },
            },
            &app,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_tag_protection_create() {
        let app = test_helpers::make_app();

        run(
            PolicyCommand::TagProtection {
                subcommand: TagProtectionSubcommand::Create {
                    pattern: "v*".into(),
                    repo: Some("org/repo".into()),
                },
            },
            &app,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_tag_protection_create_json() {
        let app = test_helpers::make_app_json();

        run(
            PolicyCommand::TagProtection {
                subcommand: TagProtectionSubcommand::Create {
                    pattern: "v*".into(),
                    repo: Some("org/repo".into()),
                },
            },
            &app,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_tag_protection_delete_dry_run() {
        let app = test_helpers::make_app_dry_run();

        run(
            PolicyCommand::TagProtection {
                subcommand: TagProtectionSubcommand::Delete {
                    identifier: "1".into(),
                    repo: Some("org/repo".into()),
                    yes: true,
                },
            },
            &app,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_tag_protection_delete_with_yes() {
        let app = test_helpers::make_app();

        run(
            PolicyCommand::TagProtection {
                subcommand: TagProtectionSubcommand::Delete {
                    identifier: "1".into(),
                    repo: Some("org/repo".into()),
                    yes: true,
                },
            },
            &app,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_tag_protection_delete_json() {
        let app = test_helpers::make_app_json();

        run(
            PolicyCommand::TagProtection {
                subcommand: TagProtectionSubcommand::Delete {
                    identifier: "1".into(),
                    repo: Some("org/repo".into()),
                    yes: true,
                },
            },
            &app,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_tag_protection_list_no_caps() {
        let app = test_helpers::make_app_no_caps();

        let result = run(
            PolicyCommand::TagProtection {
                subcommand: TagProtectionSubcommand::List {
                    repo: Some("org/repo".into()),
                },
            },
            &app,
        )
        .await;

        assert!(result.is_err());
    }

    #[test]
    fn the_name_of_a_rule_cannot_hide_the_settings_below_it() {
        let rule = rule_settings(&serde_json::json!({ "rule_name": "main\u{1b}[8m\u{7}" }));

        assert!(!rule[0].1.contains('\u{1b}'));
        assert!(!rule[0].1.contains('\u{7}'));

        let gitlab = rule_settings(&serde_json::json!({
            "name": "main\u{1b}[8m",
            "push_access_levels": [{ "access_level_description": "No one\u{1b}[8m" }],
        }));

        assert!(gitlab.iter().all(|(_, value)| !value.contains('\u{1b}')));
    }

    #[test]
    fn the_settings_of_a_rule_are_not_better_than_they_are() {
        let weak = rule_settings(&serde_json::json!({
            "rule_name": "main",
            "enable_push": true,
            "apply_to_admins": false,
        }));

        assert_eq!(weak[1].1, "0");
        assert_eq!(weak[2].1, "Everybody who can write");
        assert_eq!(weak[3].1, "No");

        let strong = rule_settings(&serde_json::json!({
            "rule_name": "release/*",
            "required_approvals": 2,
            "enable_push": false,
            "block_admin_merge_override": true,
        }));

        assert_eq!(strong[0].1, "release/*");
        assert_eq!(strong[1].1, "2");
        assert_eq!(strong[2].1, "Nobody");
        assert_eq!(strong[3].1, "Yes");
    }

    #[test]
    fn the_settings_are_read_in_the_words_of_github_and_gitlab() {
        let github = rule_settings(&serde_json::json!({
            "required_status_checks": { "strict": true, "contexts": ["ci"] },
            "required_pull_request_reviews": { "required_approving_review_count": 2 },
            "enforce_admins": { "enabled": false },
        }));

        let values: Vec<_> = github.iter().map(|(_, value)| value.as_str()).collect();

        assert_eq!(values, ["Yes", "2", "Yes", "No", "No"]);

        let gitlab = rule_settings(&serde_json::json!({
            "name": "release/*",
            "push_access_levels": [{ "access_level_description": "No one" }],
            "merge_access_levels": [],
            "allow_force_push": true,
        }));

        let values: Vec<_> = gitlab.iter().map(|(_, value)| value.as_str()).collect();

        assert_eq!(values, ["release/*", "No one", "Not shown", "Yes"]);
    }
}
