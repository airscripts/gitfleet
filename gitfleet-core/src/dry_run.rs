//! The safety net below `--dry-run`. Whatever changes something, on a server or on this computer,
//! asks here first, so a command cannot forget the option.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use crate::errors::DryRunError;

static IS_ON: AtomicBool = AtomicBool::new(false);
static STOPPED: Mutex<Option<String>> = Mutex::new(None);

/// Counts for the whole process, and there is no way back.
pub fn turn_on() {
    IS_ON.store(true, Ordering::SeqCst);
}

pub fn is_on() -> bool {
    IS_ON.load(Ordering::SeqCst)
}

/// Stops a change during a dry run, and remembers the first one. `change` says in a few words what
/// would happen, and must not contain a secret.
pub fn guard(change: impl FnOnce() -> String) -> Result<(), DryRunError> {
    if !is_on() {
        return Ok(());
    }

    let change = change();
    let error = DryRunError::new(&change);

    STOPPED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get_or_insert(change);

    Err(error)
}

/// The first change that was stopped, also when the command went on after it.
pub fn stopped_change() -> Option<String> {
    STOPPED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// Takes the user and the password out of every address in a text, also when there is no scheme.
pub fn without_credentials(text: &str) -> Cow<'_, str> {
    // A slash belongs to the password when what comes before it is no port.
    static WITH_SCHEME: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"([A-Za-z][A-Za-z0-9+.-]*://)(?:[^\s/?#]*@|[^\s/?#@:\[]*:[0-9]*[^\s0-9/?#@][^\s@]*@)",
        )
        .expect("the address regex is valid")
    });

    static WITHOUT_SCHEME: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r#"(^|[\s"'=(,@])[^\s/@:"'=(,]+:[^\s/@]+@"#)
            .expect("the address regex is valid")
    });

    if !text.contains('@') {
        return text.into();
    }

    let text = WITH_SCHEME.replace_all(text, "$1").into_owned();

    WITHOUT_SCHEME.replace_all(&text, "$1").into_owned().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_lose_the_user_and_the_password() {
        for (text, shown) in [
            ("https://me:pass@a.test/x", "https://a.test/x"),
            ("https://token@a.test:8080/x", "https://a.test:8080/x"),
            ("https://me:p@ss@a.test/x", "https://a.test/x"),
            ("https://me:pa/ss@a.test/x", "https://a.test/x"),
            ("me:pass@a.test", "a.test"),
            (
                "gitea@https://me:pass@a.test:b/c",
                "gitea@https://a.test:b/c",
            ),
            ("gitea@me:pass@a.test:b/c", "gitea@a.test:b/c"),
            (
                "git clone https://a:b@a.test and http://c:d@b.test",
                "git clone https://a.test and http://b.test",
            ),
        ] {
            assert_eq!(without_credentials(text), shown);
        }

        for text in [
            "plain",
            "mail to ann@a.test",
            "git@a.test:org/repo.git",
            "https://a.test:8080/x@y",
            "http://[::1]:8080/x@y",
            "https://a.test/x?mail=ann@a.test",
        ] {
            assert_eq!(without_credentials(text), text);
        }
    }
}
