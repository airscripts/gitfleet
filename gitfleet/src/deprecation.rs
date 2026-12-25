//! Old forms that still work, each with the release that removes it.
//!
//! DEPRECATIONS.md holds the policy and the list. A test here fails when a form outlives its
//! release or is missing from that list.

use gitfleet_core::output::Renderer;

/// An old form, what to use instead, and the release that removes it.
pub(crate) struct Bridge {
    what: &'static str,
    instead: &'static str,
    removed_in: &'static str,
}

pub(crate) const SECRET_SET: Bridge = Bridge {
    what: "The value of `secret set` as an argument",
    instead: "Leave it out to type it, or use --stdin.",
    removed_in: "0.5.0",
};

pub(crate) const WEBHOOK_SECRET: Bridge = Bridge {
    what: "The option `--secret` of `webhook create`",
    instead: "Use --secret-stdin to type the secret or to read it from standard input.",
    removed_in: "0.5.0",
};

pub(crate) const CONFIG_SECRET: Bridge = Bridge {
    what: "The value of a secret key of `config set` as an argument",
    instead: "Leave it out to type it, or use --stdin.",
    removed_in: "0.5.0",
};

/// Takes a secret from the arguments, where other users of the machine can see it.
#[deprecated(
    since = "0.3.0",
    note = "goes in 0.5.0, with the arguments that use it"
)]
pub(crate) fn secret_argument(value: String, bridge: &Bridge, renderer: &Renderer) -> String {
    renderer.write_warning(&format!(
        "{} is deprecated and goes in Gitfleet {}. {}",
        bridge.what, bridge.removed_in, bridge.instead
    ));

    value
}

#[cfg(test)]
mod tests {
    use super::*;

    const BRIDGES: [Bridge; 3] = [SECRET_SET, WEBHOOK_SECRET, CONFIG_SECRET];

    /// A pre-release counts as its release, so that a removal is not left for the last moment.
    fn is_reached(release: &str, version: &str) -> bool {
        let numbers = |text: &str| -> Vec<u64> {
            let core = text.split(['-', '+']).next().unwrap();

            core.split('.').map(|part| part.parse().unwrap()).collect()
        };

        numbers(version) >= numbers(release)
    }

    #[test]
    fn a_release_is_reached_by_its_number() {
        for version in ["0.5.0", "0.5.0-rc.1", "0.5.1", "0.10.0", "1.0.0"] {
            assert!(is_reached("0.5.0", version), "{version}");
        }

        for version in ["0.2.0", "0.4.9", "0.4.10"] {
            assert!(!is_reached("0.5.0", version), "{version}");
        }
    }

    #[test]
    fn every_bridge_is_listed_and_goes_in_its_release() {
        let list = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../DEPRECATIONS.md"),
        )
        .unwrap();

        for bridge in BRIDGES {
            assert!(
                !is_reached(bridge.removed_in, env!("CARGO_PKG_VERSION")),
                "Remove this, it was due in {}: {}",
                bridge.removed_in,
                bridge.what
            );

            let row = list
                .lines()
                .find(|line| line.starts_with(&format!("| {} |", bridge.what)));

            assert!(
                row.is_some_and(|row| row.ends_with(&format!("| {} |", bridge.removed_in))),
                "List this in DEPRECATIONS.md: {}",
                bridge.what
            );
        }
    }
}
