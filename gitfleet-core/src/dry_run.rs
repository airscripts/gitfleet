//! The safety net below `--dry-run`. Whatever changes something, on a server or on this computer,
//! asks here first, so a command cannot forget the option.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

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

/// An address without its user and its password. With an `@` behind the server, nobody can say where
/// the password ends, so everything but the scheme is hidden then.
pub fn without_credentials(address: &str) -> String {
    const HIDDEN: &str = "[hidden]";

    let Some(last) = address.rfind('@') else {
        return address.to_string();
    };

    let (scheme, start) = match address.find("://") {
        Some(end) if is_scheme(&address[..end]) => (&address[..end + 3], end + 3),
        _ => ("", 0),
    };

    let rest = &address[start..];
    let server_end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());

    if last < start || last - start > server_end {
        return format!("{scheme}{HIDDEN}");
    }

    format!("{scheme}{}", &address[last + 1..])
}

fn is_scheme(text: &str) -> bool {
    text.chars()
        .all(|character| character.is_ascii_alphanumeric() || "+.-".contains(character))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_loses_the_user_and_the_password() {
        for (address, shown) in [
            ("https://me:pass@a.test/x", "https://a.test/x"),
            ("https://token@a.test:8080/x", "https://a.test:8080/x"),
            ("https://me:p@ss@a.test/x", "https://a.test/x"),
            ("https://me:pa/ss@a.test/x", "https://[hidden]"),
            ("https://me:12/ss@a.test/x", "https://[hidden]"),
            ("https://me:p@s/s@a.test/x", "https://[hidden]"),
            ("https://me:pa?ss@a.test/x", "https://[hidden]"),
            ("https://a.test/x?mail=ann@b.test", "https://[hidden]"),
            ("me:pass@a.test", "a.test"),
            ("me:pa/ss@a.test", "[hidden]"),
        ] {
            assert_eq!(without_credentials(address), shown);
        }

        for address in ["org/repo", "https://a.test:8080/x", "http://[::1]:8080/x"] {
            assert_eq!(without_credentials(address), address);
        }
    }
}
