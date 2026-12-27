//! Gitfleet's entries in the keyring of the operating system: the Keychain on macOS, the
//! Credential Manager on Windows, and the Secret Service elsewhere.
//!
//! The `keyring` crate does the same, but holds the Secret Service to an old version of `zbus`.

use std::sync::LazyLock;

use keyring_core::{Entry, Error};

use crate::constants::KEYRING_SERVICE;

static STORE: LazyLock<Result<(), Error>> = LazyLock::new(|| {
    #[cfg(target_os = "macos")]
    let store = apple_native_keyring_store::keychain::Store::new()?;

    #[cfg(windows)]
    let store = windows_native_keyring_store::Store::new()?;

    #[cfg(all(unix, not(target_os = "macos")))]
    let store = zbus_secret_service_keyring_store::Store::new()?;

    keyring_core::set_default_store(store);

    Ok(())
});

/// The entry of PROFILE, which may not exist yet. The first call connects to the keyring.
pub(crate) fn entry(profile: &str) -> Result<Entry, Error> {
    if STORE.is_err() {
        return Err(Error::NoDefaultStore);
    }

    Entry::new(KEYRING_SERVICE, profile)
}
