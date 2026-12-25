use std::net::Ipv4Addr;

use shared_kernel::DomainError;

const MAX_LENGTH: usize = 2_000;
const MAX_HOST: usize = 253;
const MAX_LABEL: usize = 63;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuoteLink(String);

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "link",
        message: message.to_string(),
    }
}

fn is_refused(character: char) -> bool {
    character.is_control()
        || character.is_whitespace()
        || matches!(
            character,
            '\\' | '\u{ad}'
                | '\u{61c}'
                | '\u{180e}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{feff}'
        )
}

fn host(text: &str) -> Option<String> {
    let host = text.to_ascii_lowercase();
    let labels_are_valid = host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= MAX_LABEL
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    });
    if !labels_are_valid || host.len() > MAX_HOST {
        return None;
    }
    let last = host.rsplit('.').next()?;
    let numeric = last.bytes().all(|byte| byte.is_ascii_digit())
        || last
            .strip_prefix("0x")
            .is_some_and(|digits| digits.bytes().all(|byte| byte.is_ascii_hexdigit()));
    if numeric && host.parse::<Ipv4Addr>().is_err() {
        return None;
    }
    Some(host)
}

fn escaped(text: &str) -> String {
    text.bytes().fold(String::new(), |mut escaped, byte| {
        if byte.is_ascii() && !b"\"<>`{}^|".contains(&byte) {
            escaped.push(char::from(byte));
        } else {
            escaped.push_str(&format!("%{byte:02X}"));
        }
        escaped
    })
}

fn normalized(text: &str) -> Option<String> {
    if text.chars().any(is_refused) {
        return None;
    }
    let (scheme, rest) = text.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "http" => 80,
        "https" => 443,
        _ => return None,
    };
    let (authority, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let (name, port) = match authority.split_once(':') {
        Some((name, port)) if port.bytes().all(|byte| byte.is_ascii_digit()) => {
            (name, Some(port.parse::<u16>().ok()?))
        }
        Some(_) => return None,
        None => (authority, None),
    };
    let host = host(name)?;
    let port = port
        .filter(|port| *port != default_port)
        .map(|port| format!(":{port}"))
        .unwrap_or_default();
    let slash = if path.starts_with('/') { "" } else { "/" };
    Some(format!("{scheme}://{host}{port}{slash}{}", escaped(path)))
}

impl QuoteLink {
    pub fn optional(input: Option<&str>) -> Result<Option<Self>, DomainError> {
        let Some(text) = input.map(str::trim).filter(|text| !text.is_empty()) else {
            return Ok(None);
        };
        let link = normalized(text)
            .ok_or_else(|| invalid("Cole um endereço que comece com http:// ou https://."))?;
        if link.len() > MAX_LENGTH {
            return Err(invalid("O link deve ter no máximo 2.000 caracteres."));
        }
        Ok(Some(Self(link)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(text: &str) -> String {
        QuoteLink::optional(Some(text))
            .unwrap()
            .unwrap()
            .as_str()
            .to_string()
    }

    #[test]
    fn a_link_is_stored_normalized() {
        for (typed, normalized) in [
            (
                "https://loja-a.example/modelo-1",
                "https://loja-a.example/modelo-1",
            ),
            ("  HTTPS://Loja-A.Example ", "https://loja-a.example/"),
            ("http://example.com:80/a", "http://example.com/a"),
            ("https://example.com:443", "https://example.com/"),
            ("https://example.com:8443/a", "https://example.com:8443/a"),
            ("https://example.com?q=1", "https://example.com/?q=1"),
            ("https://example.com#x", "https://example.com/#x"),
            (
                "https://example.com/câmera?c=\"x\"",
                "https://example.com/c%C3%A2mera?c=%22x%22",
            ),
            (
                "https://example.com/a%20b?to=ana@example.com",
                "https://example.com/a%20b?to=ana@example.com",
            ),
            ("http://192.0.2.10/a", "http://192.0.2.10/a"),
        ] {
            assert_eq!(stored(typed), normalized);
            assert_eq!(stored(normalized), normalized);
        }
    }

    #[test]
    fn what_is_not_a_plain_web_address_is_invalid() {
        for text in [
            "loja-a.example/modelo-1",
            "javascript:alert(1)",
            "javascript://example.com/%0Aalert(1)",
            "ftp://example.com/a",
            "data:text/html,x",
            "https://",
            "https:///a",
            "https:example.com",
            "https://ana@example.com/",
            "https://ana:segredo@example.com/",
            "https://example.com:80@evil.example/",
            "https://example.com:99999/",
            "https://example.com:x/",
            "https://exa mple.com/",
            "https://example.com/a b",
            "https://example.com\\@evil.example/",
            "https://example.com/a\nb",
            "https://example.com/\u{202e}gpj.exe",
            "https://exam\u{200b}ple.com/",
            "https://example..com/",
            "https://ex%61mple.com/",
            "https://[::1]/",
            "https://999.1.1.1/",
            "https://example.0x7f/",
        ] {
            let Err(DomainError::Invalid { field, message }) = QuoteLink::optional(Some(text))
            else {
                panic!("{text} was accepted");
            };
            assert_eq!(field, "link");
            assert_eq!(
                message,
                "Cole um endereço que comece com http:// ou https://."
            );
        }
    }

    #[test]
    fn a_blank_link_is_none() {
        assert_eq!(QuoteLink::optional(Some("  ")).unwrap(), None);
        assert_eq!(QuoteLink::optional(None).unwrap(), None);
    }

    #[test]
    fn a_link_takes_up_to_2000_characters_as_stored() {
        let base = "https://example.com/";
        let longest = format!("{base}{}", "a".repeat(2_000 - base.len()));

        assert_eq!(stored(&longest).len(), 2_000);
        for text in [format!("{longest}a"), format!("{base}{}", "é".repeat(400))] {
            assert!(matches!(
                QuoteLink::optional(Some(&text)),
                Err(DomainError::Invalid { field: "link", message })
                    if message == "O link deve ter no máximo 2.000 caracteres."
            ));
        }
    }
}
