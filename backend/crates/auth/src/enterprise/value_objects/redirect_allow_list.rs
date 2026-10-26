use shared_kernel::DomainError;

const LOOPBACK: [&str; 2] = ["http://localhost/", "http://127.0.0.1/"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedirectAllowList(Vec<String>);

impl RedirectAllowList {
    pub fn new(entries: &[String]) -> Result<Self, DomainError> {
        let valid = |entry: &String| {
            let rest = if LOOPBACK.iter().any(|prefix| entry.starts_with(prefix)) {
                entry.strip_prefix("http://")
            } else {
                entry.strip_prefix("https://")
            };
            rest.and_then(|rest| rest.split_once('/'))
                .is_some_and(|(host, _)| !host.is_empty() && !host.contains(':'))
                && !entry.contains(['?', '#', '@', ' '])
        };
        if entries.is_empty() || !entries.iter().all(valid) {
            return Err(DomainError::Invalid {
                field: "redirect_uris",
                message: "Endereço de retorno do assistente inválido.".to_string(),
            });
        }
        Ok(Self(entries.to_vec()))
    }

    pub fn allows(&self, uri: &str) -> bool {
        self.0.iter().any(|entry| matches(entry, uri))
    }

    pub fn allows_client_id(&self, client_id: &str) -> bool {
        !client_id.contains(['?', '#', '@', ' ', '\\'])
            && self
                .0
                .iter()
                .filter_map(|entry| entry.strip_prefix("https://"))
                .filter_map(|rest| rest.split_once('/').map(|(host, _)| host))
                .any(|host| {
                    client_id
                        .strip_prefix("https://")
                        .and_then(|rest| rest.strip_prefix(host))
                        .is_some_and(|path| path.starts_with('/') && path.len() > 1)
                })
    }
}

pub fn matches(entry: &str, uri: &str) -> bool {
    if entry == uri {
        return true;
    }
    let Some(prefix) = LOOPBACK.iter().find(|prefix| entry.starts_with(**prefix)) else {
        return false;
    };
    let origin = &prefix[..prefix.len() - 1];
    let path = &entry[origin.len()..];
    uri.strip_prefix(origin)
        .and_then(|rest| rest.strip_prefix(':'))
        .and_then(|rest| rest.strip_suffix(path))
        .is_some_and(|port| {
            !port.is_empty()
                && port.len() <= 5
                && port.bytes().all(|byte| byte.is_ascii_digit())
                && port.parse::<u16>().is_ok_and(|port| port > 0)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> RedirectAllowList {
        RedirectAllowList::new(&[
            "https://claude.ai/api/mcp/auth_callback".to_string(),
            "http://localhost/callback".to_string(),
            "http://127.0.0.1/callback".to_string(),
        ])
        .unwrap()
    }

    #[test]
    fn allows_the_exact_https_redirect() {
        assert!(list().allows("https://claude.ai/api/mcp/auth_callback"));
    }

    #[test]
    fn allows_the_loopback_callback_on_any_port() {
        let list = list();

        for uri in [
            "http://localhost/callback",
            "http://localhost:3118/callback",
            "http://127.0.0.1:65535/callback",
        ] {
            assert!(list.allows(uri), "{uri}");
        }
    }

    #[test]
    fn refuses_look_alike_redirects() {
        let list = list();

        for uri in [
            "https://claude.ai/api/mcp/auth_callback/",
            "https://claude.ai/api/mcp/auth_callback?x=1",
            "https://claude.ai.evil.com/api/mcp/auth_callback",
            "http://claude.ai/api/mcp/auth_callback",
            "https://evil.com/api/mcp/auth_callback",
            "http://localhost:0/callback",
            "http://localhost:70000/callback",
            "http://localhost:80/callback/x",
            "http://localhost:80@evil.com/callback",
            "http://localhost.evil.com/callback",
            "http://127.0.0.1:/callback",
            "http://[::1]:80/callback",
            "",
        ] {
            assert!(!list.allows(uri), "{uri}");
        }
    }

    #[test]
    fn a_client_id_must_be_an_https_document_on_an_allowed_host() {
        let list = list();

        assert!(list.allows_client_id("https://claude.ai/oauth/mcp-oauth-client-metadata"));
        for client_id in [
            "https://claude.ai/",
            "https://claude.ai",
            "http://claude.ai/oauth/metadata",
            "https://claude.ai.evil.com/oauth/metadata",
            "https://claude.ai@evil.com/oauth/metadata",
            "https://claude.ai:8443/oauth/metadata",
            "https://claude.ai/oauth/metadata?x=1",
            "https://localhost/oauth/metadata",
            "claude",
        ] {
            assert!(!list.allows_client_id(client_id), "{client_id}");
        }
    }

    #[test]
    fn refuses_an_empty_or_unsafe_configuration() {
        for entries in [
            vec![],
            vec!["http://claude.ai/callback".to_string()],
            vec!["https://claude.ai".to_string()],
            vec!["https://claude.ai/cb?x=1".to_string()],
            vec!["ftp://claude.ai/cb".to_string()],
        ] {
            assert!(RedirectAllowList::new(&entries).is_err(), "{entries:?}");
        }
    }
}
