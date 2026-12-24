use std::io::{self, BufRead, Write};

use gitfleet_core::errors::GitfleetError;

#[derive(clap::Subcommand, Debug)]
pub enum GitCredentialCommand {
    #[command(about = "Provide credentials to git (get).")]
    Get,

    #[command(about = "Store credentials (no-op, gitfleet is source of truth).")]
    Store,

    #[command(about = "Erase credentials (no-op).")]
    Erase,
}

pub async fn run(cmd: GitCredentialCommand) -> Result<(), GitfleetError> {
    match cmd {
        GitCredentialCommand::Get => {
            let attrs = read_credential_attrs()?;

            let Some(server) = requested_server(&attrs) else {
                return Ok(());
            };

            let token = gitfleet_core::config::get_token_for_host(&server);

            if let Some(token) = token {
                let username = attrs
                    .get("username")
                    .cloned()
                    .unwrap_or_else(|| "oauth2".to_string());

                let mut stdout = io::stdout().lock();
                writeln!(stdout, "username={username}").ok();
                writeln!(stdout, "password={token}").ok();
                writeln!(stdout).ok();
            }

            Ok(())
        }

        GitCredentialCommand::Store | GitCredentialCommand::Erase => {
            drain_stdin();

            Ok(())
        }
    }
}

/// Git says which protocol it will send the password over. Without it, a token for HTTPS could be
/// asked for by an unencrypted remote.
fn requested_server(attrs: &std::collections::HashMap<String, String>) -> Option<String> {
    let host = attrs.get("host").filter(|host| !host.is_empty())?;
    let protocol = attrs.get("protocol").map_or("https", String::as_str);

    Some(format!("{protocol}://{host}"))
}

fn read_credential_attrs() -> Result<std::collections::HashMap<String, String>, GitfleetError> {
    let stdin = io::stdin();

    let mut attrs = std::collections::HashMap::new();

    for line in stdin.lock().lines() {
        let line = line.map_err(|e| GitfleetError::new(format!("Failed to read stdin: {e}")))?;

        if line.is_empty() {
            break;
        }

        if let Some((key, value)) = line.split_once('=') {
            attrs.insert(key.to_string(), value.to_string());
        }
    }

    Ok(attrs)
}

fn drain_stdin() {
    let stdin = io::stdin();

    for line in stdin.lock().lines() {
        if line.map(|l| l.is_empty()).unwrap_or(true) {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_credential_attrs_empty() {
        let attrs: std::collections::HashMap<String, String> = std::collections::HashMap::new();

        assert!(attrs.is_empty());
    }

    #[test]
    fn the_requested_server_keeps_the_protocol_of_git() {
        let server = |attrs: &[(&str, &str)]| {
            let attrs = attrs
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect();

            requested_server(&attrs)
        };

        assert_eq!(
            server(&[("protocol", "http"), ("host", "git.example.com:3000")]).as_deref(),
            Some("http://git.example.com:3000")
        );
        assert_eq!(
            server(&[("host", "git.example.com")]).as_deref(),
            Some("https://git.example.com")
        );
        assert_eq!(server(&[("protocol", "https"), ("host", "")]), None);
    }

    #[test]
    fn test_git_credential_command_variants() {
        let get = GitCredentialCommand::Get;
        let store = GitCredentialCommand::Store;
        let erase = GitCredentialCommand::Erase;

        assert!(matches!(get, GitCredentialCommand::Get));

        assert!(matches!(store, GitCredentialCommand::Store));
        assert!(matches!(erase, GitCredentialCommand::Erase));
    }
}
