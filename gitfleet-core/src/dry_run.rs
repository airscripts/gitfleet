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
