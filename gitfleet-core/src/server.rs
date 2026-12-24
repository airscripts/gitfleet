use std::fmt;

use crate::errors::ConfigError;
use crate::repository::RemoteUrl;

const INVALID_ADDRESS: &str = "Host must be a hostname, optionally with http://, a port, and the path of the server, and without credentials, queries, or fragments.";

/// Where a server is, for providers that people host themselves: `git.example.com`,
/// `git.example.com:8443/git`, or `http://127.0.0.1:3000`.
///
/// HTTPS is the default and is not written. Plain HTTP must be, so that nobody sends a token
/// unencrypted by accident.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerAddress {
    scheme: &'static str,
    hostname: String,
    port: Option<u16>,
    path: String,
}

impl ServerAddress {
    pub fn parse(value: &str) -> Result<Self, ConfigError> {
        let value = value.trim();

        let (scheme, rest) = match value.split_once("://") {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => ("http", rest),
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("https") => ("https", rest),
            Some(_) => return Err(ConfigError::new(INVALID_ADDRESS)),
            None => ("https", value),
        };

        let rest = rest.trim_end_matches('/');
        let path = rest.split_once('/').map(|(_, path)| path).unwrap_or("");

        // The parser would quietly repair these, and the address would then not be the written one.
        let has_repairable_path = !path.is_empty()
            && path
                .split('/')
                .any(|segment| matches!(segment, "" | "." | "..") || segment.contains('%'));

        if rest.is_empty()
            || has_repairable_path
            || rest
                .chars()
                .any(|character| character.is_control() || matches!(character, ' ' | '\\'))
        {
            return Err(ConfigError::new(INVALID_ADDRESS));
        }

        let url = url::Url::parse(&format!("{scheme}://{rest}"))
            .map_err(|_| ConfigError::new(INVALID_ADDRESS))?;

        if !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(ConfigError::new(INVALID_ADDRESS));
        }

        let hostname = url
            .host_str()
            .ok_or_else(|| ConfigError::new(INVALID_ADDRESS))?
            .to_string();

        Ok(Self {
            scheme,
            hostname,
            port: url.port(),
            path: url.path().trim_end_matches('/').to_string(),
        })
    }

    pub fn hostname(&self) -> &str {
        &self.hostname
    }

    /// The scheme, the hostname, and the port: what a token must not leave.
    pub fn origin(&self) -> String {
        format!("{}://{}", self.scheme, self.authority())
    }

    pub fn web_url(&self) -> String {
        format!("{}{}", self.origin(), self.path)
    }

    /// The `owner/name` part of a remote, when that remote is on this server.
    ///
    /// SSH has a port of its own and knows nothing of the path that the web server is under, so
    /// only the hostname counts there.
    pub fn repository_path(&self, remote: &RemoteUrl) -> Option<String> {
        if !remote.hostname.eq_ignore_ascii_case(&self.hostname) {
            return None;
        }

        let path = if remote.is_ssh() {
            remote.path.as_str()
        } else {
            if remote.scheme != self.scheme || remote.port != self.port {
                return None;
            }

            remote.path.strip_prefix(&self.path)?
        };

        // Without this, a server under `/git` would claim the repositories of `/github`.
        if !remote.is_ssh() && !path.starts_with('/') {
            return None;
        }

        Some(path.to_string())
    }

    pub(crate) fn path_length(&self) -> usize {
        self.path.len()
    }

    fn authority(&self) -> String {
        match self.port {
            Some(port) => format!("{}:{port}", self.hostname),
            None => self.hostname.clone(),
        }
    }
}

impl fmt::Display for ServerAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let url = self.web_url();

        f.write_str(url.strip_prefix("https://").unwrap_or(&url))
    }
}

/// The address of a server's website, from the host of a profile.
pub fn web_url(host: &str) -> String {
    if host.starts_with("http://") {
        host.to_string()
    } else {
        format!("https://{host}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(value: &str) -> ServerAddress {
        ServerAddress::parse(value).unwrap()
    }

    fn path_on(server: &str, remote: &str) -> Option<String> {
        address(server).repository_path(&RemoteUrl::parse(remote).unwrap())
    }

    #[test]
    fn an_address_is_written_in_one_way() {
        let cases = [
            ("codeberg.org", "codeberg.org"),
            (" https://Codeberg.ORG/ ", "codeberg.org"),
            ("git.example.com:443", "git.example.com"),
            ("git.example.com:8443/Git/", "git.example.com:8443/Git"),
            ("HTTP://127.0.0.1:3000", "http://127.0.0.1:3000"),
            ("http://git.example.com:80", "http://git.example.com"),
            ("http://git.example.com:443", "http://git.example.com:443"),
            ("[::1]:3000", "[::1]:3000"),
        ];

        for (written, expected) in cases {
            assert_eq!(address(written).to_string(), expected, "{written}");
            assert_eq!(address(expected).to_string(), expected);
        }
    }

    #[test]
    fn an_address_that_could_hide_something_is_refused() {
        let cases = [
            "",
            "https://",
            "ftp://git.example.com",
            "user:secret@git.example.com",
            "git.example.com?next=evil",
            "git.example.com#evil",
            "git.example.com/../admin",
            "git.example.com/%2e%2e/admin",
            "git.example.com/a//b",
            "git.example.com\\@evil.example.com",
            "git example.com",
        ];

        for written in cases {
            let error = ServerAddress::parse(written).expect_err(written);

            assert!(!error.to_string().contains("secret"));
        }
    }

    #[test]
    fn the_origin_leaves_out_the_path() {
        let server = address("http://git.example.com:3000/git");

        assert_eq!(server.origin(), "http://git.example.com:3000");
        assert_eq!(server.web_url(), "http://git.example.com:3000/git");
    }

    #[test]
    fn a_web_remote_must_be_on_the_port_and_under_the_path_of_the_server() {
        let server = "git.example.com:8443/git";

        assert_eq!(
            path_on(server, "https://git.example.com:8443/git/org/repo.git").as_deref(),
            Some("/org/repo.git")
        );

        for elsewhere in [
            "https://git.example.com/git/org/repo.git",
            "http://git.example.com:8443/git/org/repo.git",
            "https://git.example.com:8443/org/repo.git",
            "https://git.example.com:8443/github/org/repo.git",
            "https://other.example.com:8443/git/org/repo.git",
        ] {
            assert_eq!(path_on(server, elsewhere), None, "{elsewhere}");
        }
    }

    #[test]
    fn an_ssh_remote_needs_only_the_hostname_of_the_server() {
        let server = "git.example.com:8443/git";

        for remote in [
            "git@git.example.com:org/repo.git",
            "ssh://git@git.example.com:2222/org/repo.git",
        ] {
            let path = path_on(server, remote).unwrap();

            assert_eq!(path.trim_start_matches('/'), "org/repo.git");
        }
    }
}
