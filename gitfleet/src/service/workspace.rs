use std::sync::Arc;

use gitfleet_core::errors::{GitfleetError, PartialFailureError, UnsupportedCapabilityError};
use gitfleet_core::provider::{GitProvider, ProviderCapability};
use gitfleet_core::repository::RepositoryRef;
use gitfleet_providers::ProviderRegistry;

use crate::app::App;

struct ProfileProvider {
    profile: String,
    provider: Arc<dyn GitProvider>,
}

/// Returns the provider for a repository: that of the active profile, or that of the only profile
/// for its server.
fn provider_for(
    repository: &RepositoryRef,
    app: &App,
) -> Result<Option<ProfileProvider>, GitfleetError> {
    if repository.provider == app.provider_id() && repository.host == app.provider_host() {
        return Ok(Some(ProfileProvider {
            profile: app.profile_name().to_string(),
            provider: app.shared_provider()?,
        }));
    }

    let context =
        gitfleet_core::config::find_context_for_server(repository.provider, &repository.host)?;

    let Some(context) = context.filter(|context| context.token.is_some()) else {
        return Ok(None);
    };

    let provider = ProviderRegistry::with_context(&context).get_shared(context.provider)?;

    Ok(Some(ProfileProvider {
        profile: context.profile_name,
        provider,
    }))
}

fn confirmation(workspace: &str, count: usize, hosts: &[String]) -> String {
    let noun = if count == 1 {
        "repository"
    } else {
        "repositories"
    };

    format!(
        "Archive {count} {noun} in workspace '{workspace}' on {}?",
        hosts.join(", ")
    )
}

pub async fn archive(name: &str, app: &App) -> Result<(), GitfleetError> {
    let workspace = gitfleet_core::workspace::get(name)?;
    let provider = app.shared_provider()?;

    provider.repo_ops().ok_or_else(|| {
        GitfleetError::from(UnsupportedCapabilityError::new(
            app.provider_id(),
            ProviderCapability::Repositories,
        ))
    })?;

    let mut results = Vec::with_capacity(workspace.repositories.len());
    let mut providers = Vec::with_capacity(workspace.repositories.len());
    let mut hosts = Vec::new();
    let mut has_partial_failure = false;

    for repository in workspace.repositories {
        let target = format!("{}/{}", repository.namespace, repository.name);

        let Some(found) = provider_for(&repository, app)? else {
            has_partial_failure = true;
            providers.push(None);

            results.push(serde_json::json!({
                "repository": target,
                "provider": repository.provider.to_string(),
                "host": repository.host,
                "profile": null,
                "status": "skipped",
                "reason": "Repository does not match the active provider profile, and there is no single other profile with a token for its server.",
            }));

            continue;
        };

        providers.push(Some(found.provider));

        if !hosts.contains(&repository.host) {
            hosts.push(repository.host.clone());
        }

        results.push(serde_json::json!({
            "repository": target,
            "provider": repository.provider.to_string(),
            "host": repository.host,
            "profile": found.profile,
            "status": if app.dry_run() { "would_archive" } else { "pending" },
        }));
    }

    let pending_count = results
        .iter()
        .filter(|result| result["status"] == "pending")
        .count();
    let has_pending_targets = pending_count > 0;

    if !app.dry_run() && has_pending_targets {
        gitfleet_core::prompt::confirm_destructive(
            &confirmation(name, pending_count, &hosts),
            app.renderer().mode(),
            app.renderer().yes(),
        )?;
    }

    if !app.dry_run() && has_pending_targets {
        let pending_indices: Vec<usize> = results
            .iter()
            .enumerate()
            .filter_map(|(index, result)| (result["status"] == "pending").then_some(index))
            .collect();
        let targets: Vec<String> = pending_indices
            .iter()
            .filter_map(|index| results[*index]["repository"].as_str().map(str::to_string))
            .collect();
        let target_providers: Vec<Option<Arc<dyn GitProvider>>> = pending_indices
            .iter()
            .map(|index| providers[*index].clone())
            .collect();

        let archive_results = gitfleet_core::bulk::run_bulk(
            &targets,
            move |target, index| {
                let provider = target_providers[index].clone();

                async move {
                    let ops = provider
                        .as_deref()
                        .and_then(|provider| provider.repo_ops())
                        .ok_or_else(|| "Repository capability became unavailable.".to_string())?;

                    ops.archive_repo(&target)
                        .await
                        .map_err(|error| error.to_string())
                }
            },
            gitfleet_core::constants::WORKSPACE_DEFAULT_CONCURRENCY,
        )
        .await;

        for archive_result in archive_results {
            let Some(result_index) = pending_indices.get(archive_result.index).copied() else {
                continue;
            };
            let result = &mut results[result_index];

            if archive_result.success {
                result["status"] = serde_json::json!("archived");
            } else {
                has_partial_failure = true;
                result["status"] = serde_json::json!("failed");
                result["reason"] = serde_json::json!(archive_result.error.unwrap_or_default());
            }
        }
    }

    let archived = results
        .iter()
        .filter(|result| result["status"] == "archived")
        .count();

    let would_archive = results
        .iter()
        .filter(|result| result["status"] == "would_archive")
        .count();

    let skipped = results
        .iter()
        .filter(|result| result["status"] == "skipped")
        .count();

    let failed = results
        .iter()
        .filter(|result| result["status"] == "failed")
        .count();

    let report = serde_json::json!({
        "operation": "archive",
        "workspace": name,
        "provider": app.provider_id().to_string(),
        "host": app.provider_host(),
        "dry_run": app.dry_run(),
        "results": results,
        "summary": {
            "total": archived + would_archive + skipped + failed,
            "archived": archived,
            "would_archive": would_archive,
            "skipped": skipped,
            "failed": failed,
        },
    });

    if app.renderer().is_json() {
        app.renderer().write_result(&report);
    } else {
        let rows = report["results"].as_array().cloned().unwrap_or_default();

        app.renderer().render_table_titled(
            &rows,
            Some("Workspace has no repositories."),
            Some(&format!("Workspace '{name}' archive")),
            None,
        );
    }

    if has_partial_failure {
        return Err(GitfleetError::from(PartialFailureError::new(
            "Workspace archive completed with skipped or failed repositories.",
        )));
    }

    Ok(())
}
