use crate::errors::GitfleetError;
use crate::output_state::OutputMode;

use crate::constants::GITFLEET_CI_ENV;

pub fn guard_non_interactive(message: &str, mode: OutputMode) -> Result<(), GitfleetError> {
    if mode != OutputMode::Human {
        return Err(GitfleetError::new(message));
    }

    if std::env::var(GITFLEET_CI_ENV).is_ok() {
        return Err(GitfleetError::new(message));
    }

    Ok(())
}

pub fn confirm_destructive(
    message: &str,
    mode: OutputMode,
    yes: bool,
) -> Result<(), GitfleetError> {
    // Nothing happens after the question during a dry run.
    if yes || crate::dry_run::is_on() {
        return Ok(());
    }

    if mode != OutputMode::Human {
        return Err(GitfleetError::new(format!(
            "{message} (use --yes to confirm)"
        )));
    }

    if std::env::var(GITFLEET_CI_ENV).is_ok() {
        return Err(GitfleetError::new(message));
    }

    use std::io::IsTerminal;

    if !std::io::stdin().is_terminal() {
        return Err(GitfleetError::new(format!(
            "{message} (use --yes to confirm)"
        )));
    }

    if prompt_confirm(message)? {
        Ok(())
    } else {
        Err(GitfleetError::new("Cancelled."))
    }
}

fn guard_dry_run(message: &str) -> Result<(), GitfleetError> {
    if !crate::dry_run::is_on() {
        return Ok(());
    }

    Err(GitfleetError::new(format!(
        "{message} (pass it as an argument, because a dry run does not ask)"
    )))
}

pub fn prompt_text(message: &str) -> Result<String, GitfleetError> {
    guard_dry_run(message)?;

    inquire::Text::new(message)
        .prompt()
        .map_err(|e| GitfleetError::new(format!("Prompt failed: {e}")))
}

pub fn prompt_password(message: &str) -> Result<String, GitfleetError> {
    inquire::Password::new(message)
        .with_display_mode(inquire::PasswordDisplayMode::Masked)
        .without_confirmation()
        .prompt()
        .map_err(|e| GitfleetError::new(format!("Prompt failed: {e}")))
}

/// Returns `value`, or reads it from standard input when `from_input` says so, or asks for it at a
/// terminal without showing it. The last two keep it out of the arguments, which other users of the
/// machine can see and shells remember.
///
/// Input that nobody asked to read is left alone, because it can belong to a loop around the command.
pub fn hidden_value(
    value: Option<String>,
    from_input: bool,
    message: &str,
    mode: OutputMode,
) -> Result<String, GitfleetError> {
    use std::io::{IsTerminal, Read};

    if let Some(value) = value {
        return Ok(value);
    }

    let is_terminal = std::io::stdin().is_terminal();

    // The preview does not show the value, so nobody has to type it, and no pipe has to end.
    if crate::dry_run::is_on() && (is_terminal || from_input) {
        return Ok("dry-run".to_string());
    }

    if is_terminal {
        guard_non_interactive(&format!("{message} (pass it through standard input)"), mode)?;

        return require_value(prompt_password(message)?, message);
    }

    if !from_input {
        return Err(GitfleetError::new(format!(
            "{message} (pass it as an argument, or use --stdin to read it from standard input)"
        )));
    }

    let mut input = String::new();

    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|error| GitfleetError::new(format!("Failed to read standard input: {error}")))?;

    require_value(without_line_break(&input).to_string(), message)
}

/// An empty secret protects nothing, and mostly comes from a variable that is not set.
pub fn require_value(value: String, message: &str) -> Result<String, GitfleetError> {
    if value.is_empty() {
        return Err(GitfleetError::new(format!("{message} (it is empty)")));
    }

    Ok(value)
}

/// Tools such as `echo` end their output with a line break that is not part of the value.
fn without_line_break(input: &str) -> &str {
    let value = input.strip_suffix('\n').unwrap_or(input);

    value.strip_suffix('\r').unwrap_or(value)
}

pub fn prompt_text_with_placeholder(
    message: &str,
    placeholder: &str,
) -> Result<String, GitfleetError> {
    guard_dry_run(message)?;

    inquire::Text::new(message)
        .with_placeholder(placeholder)
        .prompt()
        .map_err(|e| GitfleetError::new(format!("Prompt failed: {e}")))
}

pub fn prompt_confirm(message: &str) -> Result<bool, GitfleetError> {
    guard_dry_run(message)?;

    inquire::Confirm::new(message)
        .with_default(false)
        .prompt()
        .map_err(|e| GitfleetError::new(format!("Prompt failed: {e}")))
}

pub fn prompt_select(message: &str, options: &[String]) -> Result<String, GitfleetError> {
    guard_dry_run(message)?;

    guard_non_interactive("Selection requires interactive mode", OutputMode::Human)?;
    inquire::Select::new(message, options.to_vec())
        .prompt()
        .map_err(|e| GitfleetError::new(format!("Prompt failed: {e}")))
}

pub fn prompt_multi_select(
    message: &str,
    options: &[String],
) -> Result<Vec<String>, GitfleetError> {
    guard_dry_run(message)?;

    guard_non_interactive("Selection requires interactive mode", OutputMode::Human)?;
    inquire::MultiSelect::new(message, options.to_vec())
        .prompt()
        .map_err(|e| GitfleetError::new(format!("Prompt failed: {e}")))
}

pub fn prompt_if_missing(
    value: Option<&str>,
    message: &str,
    mode: OutputMode,
) -> Result<String, GitfleetError> {
    if let Some(v) = value {
        return Ok(v.to_string());
    }

    guard_non_interactive(&format!("Required option not provided: {message}"), mode)?;
    prompt_text(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[serial_test::serial]
    fn test_guard_non_interactive_json_mode_returns_error() {
        let result = guard_non_interactive("not allowed", OutputMode::Json);

        assert!(result.is_err());

        assert_eq!(result.unwrap_err().to_string(), "not allowed");
    }

    #[test]
    #[serial_test::serial]
    fn test_guard_non_interactive_silent_mode_returns_error() {
        let result = guard_non_interactive("not allowed", OutputMode::Silent);

        assert!(result.is_err());
    }

    #[test]
    #[serial_test::serial]
    fn test_guard_non_interactive_human_mode_ok_without_ci() {
        // SAFETY: This test serializes process-environment mutation with `serial_test`.
        unsafe { std::env::remove_var("GITFLEET_CI") };

        let result = guard_non_interactive("test", OutputMode::Human);

        assert!(result.is_ok());
    }

    #[test]
    #[serial_test::serial]
    fn test_guard_non_interactive_human_mode_fails_with_ci() {
        // SAFETY: This test serializes process-environment mutation with `serial_test`.
        unsafe { std::env::set_var("GITFLEET_CI", "true") };

        let result = guard_non_interactive("test", OutputMode::Human);

        assert!(result.is_err());

        // SAFETY: This test serializes process-environment mutation with `serial_test`.
        unsafe { std::env::remove_var("GITFLEET_CI") };
    }

    #[test]
    #[serial_test::serial]
    fn test_prompt_if_missing_returns_value_when_present() {
        // SAFETY: This test serializes process-environment mutation with `serial_test`.
        unsafe { std::env::remove_var("GITFLEET_CI") };

        let result = prompt_if_missing(Some("hello"), "prompt", OutputMode::Json);

        assert_eq!(result.unwrap(), "hello");
    }

    #[test]
    #[serial_test::serial]
    fn test_prompt_if_missing_returns_error_json_mode() {
        let result = prompt_if_missing(None::<&str>, "prompt", OutputMode::Json);

        assert!(result.is_err());
    }

    #[test]
    #[serial_test::serial]
    fn test_guard_non_interactive_error_message() {
        let err = guard_non_interactive("custom message", OutputMode::Json).unwrap_err();

        assert_eq!(err.to_string(), "custom message");
    }

    #[test]
    #[serial_test::serial]
    fn test_confirm_destructive_yes_flag_skips_prompt() {
        let result = confirm_destructive("Delete?", OutputMode::Human, true);

        assert!(result.is_ok());
    }

    #[test]
    #[serial_test::serial]
    fn test_confirm_destructive_json_mode_requires_yes() {
        let result = confirm_destructive("Delete?", OutputMode::Json, false);

        assert!(result.is_err());
    }

    #[test]
    #[serial_test::serial]
    fn test_confirm_destructive_silent_mode_requires_yes() {
        let result = confirm_destructive("Delete?", OutputMode::Silent, false);

        assert!(result.is_err());
    }

    #[test]
    #[serial_test::serial]
    fn test_confirm_destructive_json_mode_with_yes() {
        let result = confirm_destructive("Delete?", OutputMode::Json, true);

        assert!(result.is_ok());
    }

    #[test]
    #[serial_test::serial]
    fn test_confirm_destructive_silent_mode_with_yes() {
        let result = confirm_destructive("Delete?", OutputMode::Silent, true);

        assert!(result.is_ok());
    }

    #[test]
    #[serial_test::serial]
    fn test_confirm_destructive_ci_env_fails() {
        // SAFETY: This test serializes process-environment mutation with `serial_test`.
        unsafe { std::env::set_var("GITFLEET_CI", "true") };

        let result = confirm_destructive("Delete?", OutputMode::Human, false);

        assert!(result.is_err());

        // SAFETY: This test serializes process-environment mutation with `serial_test`.
        unsafe { std::env::remove_var("GITFLEET_CI") };
    }

    #[test]
    fn a_value_from_input_loses_one_line_break() {
        assert_eq!(without_line_break("secret\n"), "secret");
        assert_eq!(without_line_break("secret\r\n"), "secret");
        assert_eq!(without_line_break("a\nb\n\n"), "a\nb\n");
        assert_eq!(without_line_break(" secret "), " secret ");
        assert_eq!(without_line_break("\n"), "");
    }

    #[test]
    fn an_empty_value_is_refused() {
        assert!(require_value(String::new(), "Value?").is_err());
        assert_eq!(require_value(" ".into(), "Value?").unwrap(), " ");
    }

    #[test]
    fn a_value_from_the_arguments_is_taken_as_it_is() {
        let value =
            hidden_value(Some("secret\n".into()), false, "Value?", OutputMode::Json).unwrap();

        assert_eq!(value, "secret\n");
    }
}
