use clap::Subcommand;
use gitfleet_core::errors::GitfleetError;

use crate::app::App;
use crate::deprecation;

#[derive(Subcommand, Debug)]
pub enum ConfigCommand {
    #[command(about = "Set a configuration value.")]
    Set {
        key: String,
        #[arg(
            conflicts_with = "stdin",
            help = "Value of the key. Deprecated for a secret one such as token, goes in 0.5.0: leave it out to type it, or use --stdin."
        )]
        value: Option<String>,
        #[arg(long, help = "Read the value from standard input.")]
        stdin: bool,
    },

    #[command(about = "Get a configuration value.")]
    Get { key: String },

    #[command(about = "Unset a configuration value.")]
    Unset { key: String },
}

pub async fn run(cmd: ConfigCommand, app: &App) -> Result<(), GitfleetError> {
    match cmd {
        ConfigCommand::Set { key, value, stdin } => {
            let is_hidden = value.is_none() || is_sensitive_key(&key);
            let value = new_value(&key, value, stdin, app)?;

            gitfleet_core::config::write(&key, &value)?;

            let display_value = if is_hidden { "[redacted]" } else { &value };

            app.renderer()
                .write_value(&format!("Set {key} = {display_value}"));

            Ok(())
        }

        ConfigCommand::Get { key } => {
            match gitfleet_core::config::read(&key) {
                Some(_value) if is_sensitive_key(&key) => app.renderer().write_value("[redacted]"),
                Some(value) => app.renderer().write_value(&value),
                None => app.renderer().write_value(&format!("{key} is not set")),
            }

            Ok(())
        }

        ConfigCommand::Unset { key } => {
            gitfleet_core::config::unset(&key)?;

            app.renderer().write_value(&format!("Unset {key}"));

            Ok(())
        }
    }
}

fn new_value(
    key: &str,
    value: Option<String>,
    from_input: bool,
    app: &App,
) -> Result<String, GitfleetError> {
    let question = format!("Value of '{key}'?");

    // They are checked and shown in a preview, so the stand-in for a hidden value does not fit.
    if matches!(key, "provider" | "host") {
        return value
            .ok_or_else(|| GitfleetError::new(format!("{question} (pass it as an argument)")));
    }

    #[allow(deprecated)]
    let value = value.map(|value| {
        if is_sensitive_key(key) {
            deprecation::secret_argument(value, &deprecation::CONFIG_SECRET, app.renderer())
        } else {
            value
        }
    });

    gitfleet_core::prompt::hidden_value(value, from_input, &question, app.renderer().mode())
}

/// Whether the name of a key says that it holds a secret. In doubt it does, because a value that
/// is hidden for nothing does less harm than a secret that is shown.
fn is_sensitive_key(key: &str) -> bool {
    words(key).iter().any(|word| is_sensitive_word(word))
}

fn is_sensitive_word(word: &str) -> bool {
    const ANYWHERE: [&str; 6] = [
        "token",
        "secret",
        "password",
        "passphrase",
        "credential",
        "bearer",
    ];
    const AT_THE_END: [&str; 7] = ["key", "keys", "pass", "passwd", "pwd", "cred", "creds"];
    const ALONE: [&str; 6] = ["jwt", "otp", "totp", "pat", "cookie", "cookies"];

    // Authorization is about access, an author and an authority are not.
    let is_about_access = word.contains("auth")
        && (!word.contains("author") || word.contains("authoriz") || word.contains("authoris"));

    is_about_access
        || ANYWHERE.iter().any(|part| word.contains(part))
        || AT_THE_END.iter().any(|part| word.ends_with(part))
        || ALONE.contains(&word)
}

/// The words of a key in lowercase, so `apiKey`, `API-Key2`, and `api_key` are all `api` and `key`.
fn words(key: &str) -> Vec<String> {
    let letters: Vec<char> = key.chars().collect();
    let mut words = vec![String::new()];

    for (index, letter) in letters.iter().enumerate() {
        if !letter.is_alphabetic() {
            words.push(String::new());
            continue;
        }

        let follows_lowercase = index > 0 && letters[index - 1].is_lowercase();
        let precedes_lowercase = letters
            .get(index + 1)
            .is_some_and(|next| next.is_lowercase());

        if letter.is_uppercase() && (follows_lowercase || precedes_lowercase) {
            words.push(String::new());
        }

        if let Some(word) = words.last_mut() {
            word.extend(letter.to_lowercase());
        }
    }

    words
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers;
    use super::*;

    #[test]
    fn keys_are_sensitive_when_their_name_says_so() {
        for key in [
            "token",
            "TOKEN",
            "tokens",
            "github_token",
            "githubToken",
            "GitHubToken",
            "githubtoken",
            "access_token",
            "accesstoken",
            "token2",
            "my.token",
            "api_key",
            "api-key",
            "apikey",
            "apiKey",
            "APIKey",
            "APIKEY",
            "api key",
            "access_key",
            "private_key",
            "ssh-key",
            "signingkey",
            "passphrase",
            "password",
            "dbpassword",
            "db_pass",
            "SSHPass",
            "pwd",
            "passwd",
            "secret",
            "clientsecret",
            "credentials",
            "creds",
            "bearer",
            "auth",
            "oauth2",
            "auth0",
            "authtoken",
            "authheader",
            "Authorization",
            "authentication",
            "jwt",
            "pat",
            "otp",
            "cookie",
        ] {
            assert!(is_sensitive_key(key), "{key}");
        }

        for key in [
            "host",
            "provider",
            "default_org",
            "default_author",
            "defaultAuthor",
            "author",
            "authority",
            "coauthors",
            "theme",
            "editor",
            "path",
            "pattern",
            "keyboard",
            "passport",
            "branch",
        ] {
            assert!(!is_sensitive_key(key), "{key}");
        }
    }

    fn setup_test_env() -> (tempfile::TempDir, Option<String>) {
        let dir = tempfile::tempdir().unwrap();

        let gitfleet_dir = dir.path().join(".config").join("gitfleet");
        std::fs::create_dir_all(&gitfleet_dir).unwrap();

        let original_home = std::env::var("GITFLEET_HOME").ok();

        // SAFETY: This test serializes process-environment mutation with `serial_test`.
        unsafe { std::env::set_var("GITFLEET_HOME", dir.path().to_string_lossy().to_string()) };
        // SAFETY: This test serializes process-environment mutation with `serial_test`.
        unsafe { std::env::remove_var("GITFLEET_GITHUB_TOKEN") };
        // SAFETY: This test serializes process-environment mutation with `serial_test`.
        unsafe { std::env::remove_var("GITFLEET_PROFILE") };
        // SAFETY: This test serializes process-environment mutation with `serial_test`.
        unsafe { std::env::remove_var("GITFLEET_CREDENTIAL_STORE") };
        // SAFETY: This test serializes process-environment mutation with `serial_test`.
        unsafe { std::env::set_var("GITFLEET_TEST_CREDENTIAL_STORE", "1") };
        (dir, original_home)
    }

    fn cleanup_test_env(_dir: tempfile::TempDir, original_home: Option<String>) {
        if let Some(home) = original_home {
            // SAFETY: This test serializes process-environment mutation with `serial_test`.
            unsafe { std::env::set_var("GITFLEET_HOME", home) };
        } else {
            // SAFETY: This test serializes process-environment mutation with `serial_test`.
            unsafe { std::env::remove_var("GITFLEET_HOME") };
        }
        // SAFETY: This test serializes process-environment mutation with `serial_test`.
        unsafe { std::env::remove_var("GITFLEET_CREDENTIAL_STORE") };
        // SAFETY: This test serializes process-environment mutation with `serial_test`.
        unsafe { std::env::remove_var("GITFLEET_TEST_CREDENTIAL_STORE") };
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn test_config_set_token() {
        let (dir, original_home) = setup_test_env();

        let app = test_helpers::make_app();

        run(
            ConfigCommand::Set {
                key: "token".into(),
                value: Some("ghp_abc123".into()),
                stdin: false,
            },
            &app,
        )
        .await
        .unwrap();

        cleanup_test_env(dir, original_home);
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn test_config_set_host() {
        let (dir, original_home) = setup_test_env();

        let app = test_helpers::make_app();

        run(
            ConfigCommand::Set {
                key: "host".into(),
                value: Some("github.com".into()),
                stdin: false,
            },
            &app,
        )
        .await
        .unwrap();

        cleanup_test_env(dir, original_home);
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn test_config_set_json() {
        let (dir, original_home) = setup_test_env();

        let app = test_helpers::make_app_json();

        run(
            ConfigCommand::Set {
                key: "token".into(),
                value: Some("ghp_json".into()),
                stdin: false,
            },
            &app,
        )
        .await
        .unwrap();

        cleanup_test_env(dir, original_home);
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn test_config_get_unset_key() {
        let (dir, original_home) = setup_test_env();

        let app = test_helpers::make_app();

        run(
            ConfigCommand::Get {
                key: "token".into(),
            },
            &app,
        )
        .await
        .unwrap();

        cleanup_test_env(dir, original_home);
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn test_config_get_set_key() {
        let (dir, original_home) = setup_test_env();

        let app = test_helpers::make_app();

        run(
            ConfigCommand::Set {
                key: "token".into(),
                value: Some("ghp_get".into()),
                stdin: false,
            },
            &app,
        )
        .await
        .unwrap();

        run(
            ConfigCommand::Get {
                key: "token".into(),
            },
            &app,
        )
        .await
        .unwrap();

        cleanup_test_env(dir, original_home);
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn test_config_get_json() {
        let (dir, original_home) = setup_test_env();

        let app = test_helpers::make_app_json();

        run(
            ConfigCommand::Get {
                key: "token".into(),
            },
            &app,
        )
        .await
        .unwrap();

        cleanup_test_env(dir, original_home);
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn test_config_unset_token() {
        let (dir, original_home) = setup_test_env();

        let app = test_helpers::make_app();

        run(
            ConfigCommand::Set {
                key: "token".into(),
                value: Some("ghp_tmp".into()),
                stdin: false,
            },
            &app,
        )
        .await
        .unwrap();

        run(
            ConfigCommand::Unset {
                key: "token".into(),
            },
            &app,
        )
        .await
        .unwrap();

        cleanup_test_env(dir, original_home);
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn test_config_unset_host() {
        let (dir, original_home) = setup_test_env();

        let app = test_helpers::make_app();

        run(
            ConfigCommand::Set {
                key: "host".into(),
                value: Some("gitlab.com".into()),
                stdin: false,
            },
            &app,
        )
        .await
        .unwrap();

        run(ConfigCommand::Unset { key: "host".into() }, &app)
            .await
            .unwrap();

        cleanup_test_env(dir, original_home);
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn test_config_unset_json() {
        let (dir, original_home) = setup_test_env();

        let app = test_helpers::make_app_json();

        run(
            ConfigCommand::Set {
                key: "token".into(),
                value: Some("ghp_json_unset".into()),
                stdin: false,
            },
            &app,
        )
        .await
        .unwrap();

        run(
            ConfigCommand::Unset {
                key: "token".into(),
            },
            &app,
        )
        .await
        .unwrap();

        cleanup_test_env(dir, original_home);
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn test_config_set_arbitrary_key() {
        let (dir, original_home) = setup_test_env();

        let app = test_helpers::make_app();

        run(
            ConfigCommand::Set {
                key: "default_org".into(),
                value: Some("myorg".into()),
                stdin: false,
            },
            &app,
        )
        .await
        .unwrap();

        cleanup_test_env(dir, original_home);
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn test_config_get_arbitrary_key() {
        let (dir, original_home) = setup_test_env();

        let app = test_helpers::make_app();

        run(
            ConfigCommand::Set {
                key: "default_org".into(),
                value: Some("myorg".into()),
                stdin: false,
            },
            &app,
        )
        .await
        .unwrap();

        run(
            ConfigCommand::Get {
                key: "default_org".into(),
            },
            &app,
        )
        .await
        .unwrap();

        cleanup_test_env(dir, original_home);
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn test_config_unset_arbitrary_key() {
        let (dir, original_home) = setup_test_env();

        let app = test_helpers::make_app();

        run(
            ConfigCommand::Set {
                key: "default_org".into(),
                value: Some("myorg".into()),
                stdin: false,
            },
            &app,
        )
        .await
        .unwrap();

        run(
            ConfigCommand::Unset {
                key: "default_org".into(),
            },
            &app,
        )
        .await
        .unwrap();

        cleanup_test_env(dir, original_home);
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn test_config_unset_nonexistent_key() {
        let (dir, original_home) = setup_test_env();

        let app = test_helpers::make_app();

        let result = run(
            ConfigCommand::Unset {
                key: "nonexistent".into(),
            },
            &app,
        )
        .await;

        assert!(result.is_err());

        cleanup_test_env(dir, original_home);
    }
}
