use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use reqwest::Url;

use super::{ConfigError, Environment, invalid, is_https, optional, required};

const REQUIRED: [&str; 7] = [
    "MEDIA_INTERNAL_BIND_ADDRESS",
    "MEDIA_AUTH_SECRET",
    "MEDIA_REMUX_SECRET",
    "MEDIA_VIEWER_TOKEN_SECRET",
    "MEDIA_PUBLIC_URL",
    "MEDIA_RTMP_URL",
    "MEDIA_API_URL",
];
const MIN_SECRET: usize = 64;
const MIN_DISTINCT_CHARACTERS: usize = 8;
const DEFAULT_AUTH_ALERT_PER_MINUTE: u32 = 600;
const HEX_SECRET: &str =
    "expected hex of at least 64 characters, such as the output of openssl rand -hex 32";
const WEAK_SECRET: &str =
    "expected a random value, such as the output of openssl rand -hex 32, never a repeated pattern";

pub struct MediaConfig {
    pub internal_bind_address: SocketAddr,
    pub auth_secret: String,
    pub settings: monitoring::MediaSettings,
    pub api_url: String,
    pub proxy_url: Option<String>,
    pub alert_url: Option<String>,
    pub auth_alert_per_minute: u32,
}

pub(super) fn media(
    lookup: &impl Fn(&str) -> Option<String>,
    environment: Environment,
) -> Result<Option<MediaConfig>, ConfigError> {
    if REQUIRED
        .iter()
        .all(|variable| optional(lookup, variable).is_none())
    {
        return Ok(None);
    }
    let auth_secret = secret(lookup, "MEDIA_AUTH_SECRET")?;
    let remux_secret = secret(lookup, "MEDIA_REMUX_SECRET")?;
    let viewer_token_secret = secret(lookup, "MEDIA_VIEWER_TOKEN_SECRET")?;
    let reader_enabled = flag(lookup, "MEDIA_INTERNAL_READER_ENABLED")?;
    let networks = networks(lookup)?;
    let reader_token = match optional(lookup, "MEDIA_INTERNAL_READER_TOKEN") {
        Some(_) => Some(secret(lookup, "MEDIA_INTERNAL_READER_TOKEN")?),
        None if reader_enabled => return Err(ConfigError::Missing("MEDIA_INTERNAL_READER_TOKEN")),
        None => None,
    };
    distinct(&[
        ("MEDIA_AUTH_SECRET", Some(&auth_secret)),
        ("MEDIA_REMUX_SECRET", Some(&remux_secret)),
        ("MEDIA_VIEWER_TOKEN_SECRET", Some(&viewer_token_secret)),
        ("MEDIA_INTERNAL_READER_TOKEN", reader_token.as_ref()),
    ])?;
    let internal_reader = match (reader_enabled, reader_token) {
        (true, _) if networks.is_empty() => {
            return Err(ConfigError::Missing("MEDIA_INTERNAL_NETWORKS"));
        }
        (true, Some(token)) => Some(monitoring::InternalReaderSettings { token, networks }),
        _ => None,
    };
    let public_url = public_url(lookup, environment)?;
    let rtmp_url = rtmp_url(lookup)?;
    let settings = monitoring::MediaSettings::new(
        &public_url,
        &rtmp_url,
        &viewer_token_secret,
        &remux_secret,
        flag(lookup, "MEDIA_H265_ENABLED")?,
        internal_reader,
    )
    .map_err(|error| invalid("MEDIA_VIEWER_TOKEN_SECRET", error.to_string()))?;
    Ok(Some(MediaConfig {
        internal_bind_address: internal_bind_address(lookup, environment)?,
        auth_secret,
        settings,
        api_url: api_url(lookup)?,
        proxy_url: match (
            optional(lookup, "MEDIA_PROXY_URL"),
            environment == Environment::Production,
        ) {
            (None, true) => return Err(ConfigError::Missing("MEDIA_PROXY_URL")),
            (proxy_url, _) => proxy_url,
        },
        alert_url: match optional(lookup, "MEDIA_ALERT_URL") {
            Some(_) => Some(web_url(lookup, "MEDIA_ALERT_URL", environment)?),
            None => None,
        },
        auth_alert_per_minute: auth_alert_per_minute(lookup)?,
    }))
}

fn secret(
    lookup: &impl Fn(&str) -> Option<String>,
    variable: &'static str,
) -> Result<String, ConfigError> {
    let value = required(lookup, variable)?;
    if value.len() < MIN_SECRET || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(invalid(variable, HEX_SECRET));
    }
    if is_weak(&value) {
        return Err(invalid(variable, WEAK_SECRET));
    }
    Ok(value)
}

fn is_weak(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut seen = [false; 256];
    bytes
        .iter()
        .for_each(|byte| seen[usize::from(*byte)] = true);
    let distinct = seen.iter().filter(|seen| **seen).count();
    distinct < MIN_DISTINCT_CHARACTERS
        || (1..=bytes.len() / 2).any(|period| bytes[period..] == bytes[..bytes.len() - period])
}

fn distinct(secrets: &[(&'static str, Option<&String>)]) -> Result<(), ConfigError> {
    for (index, (variable, value)) in secrets.iter().enumerate() {
        let Some(value) = value else { continue };
        if let Some((other, _)) = secrets[..index]
            .iter()
            .find(|(_, other)| other.is_some_and(|other| other.eq_ignore_ascii_case(value)))
        {
            return Err(invalid(variable, format!("must differ from {other}")));
        }
    }
    Ok(())
}

fn flag(
    lookup: &impl Fn(&str) -> Option<String>,
    variable: &'static str,
) -> Result<bool, ConfigError> {
    match optional(lookup, variable)
        .map(|value| value.to_ascii_lowercase())
        .as_deref()
    {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(_) => Err(invalid(variable, "expected true or false")),
    }
}

fn networks(lookup: &impl Fn(&str) -> Option<String>) -> Result<Vec<IpAddr>, ConfigError> {
    optional(lookup, "MEDIA_INTERNAL_NETWORKS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            host_address(entry).ok_or_else(|| {
                invalid(
                    "MEDIA_INTERNAL_NETWORKS",
                    "expected host addresses only (/32 for IPv4, /128 for IPv6), never a subnet",
                )
            })
        })
        .collect()
}

fn host_address(entry: &str) -> Option<IpAddr> {
    let (address, prefix) = match entry.split_once('/') {
        Some((address, prefix)) => (address, Some(prefix)),
        None => (entry, None),
    };
    let ip: IpAddr = address.parse().ok()?;
    let host_prefix = if ip.is_ipv4() { "32" } else { "128" };
    prefix
        .is_none_or(|prefix| prefix == host_prefix)
        .then_some(ip)
}

fn parsed(value: &str, variable: &'static str) -> Result<Url, ConfigError> {
    Url::parse(value).map_err(|_| invalid(variable, "expected a URL"))
}

fn web_url(
    lookup: &impl Fn(&str) -> Option<String>,
    variable: &'static str,
    environment: Environment,
) -> Result<String, ConfigError> {
    let value = required(lookup, variable)?;
    let url = parsed(&value, variable)?;
    if environment == Environment::Production && !is_https(&value) {
        return Err(invalid(variable, "expected an https:// URL in production"));
    }
    if !matches!(url.scheme(), "https" | "http") || url.host_str().is_none() {
        return Err(invalid(variable, "expected an https:// URL"));
    }
    Ok(value)
}

fn public_url(
    lookup: &impl Fn(&str) -> Option<String>,
    environment: Environment,
) -> Result<String, ConfigError> {
    let value = web_url(lookup, "MEDIA_PUBLIC_URL", environment)?;
    let url = parsed(&value, "MEDIA_PUBLIC_URL")?;
    let origin_only = matches!(url.path(), "" | "/")
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none();
    if !origin_only {
        return Err(invalid(
            "MEDIA_PUBLIC_URL",
            "expected https://<host> with no path, query, fragment or user",
        ));
    }
    Ok(value)
}

fn rtmp_url(lookup: &impl Fn(&str) -> Option<String>) -> Result<String, ConfigError> {
    let value = required(lookup, "MEDIA_RTMP_URL")?;
    let url = parsed(&value, "MEDIA_RTMP_URL")?;
    let plain = url.scheme() == "rtmp"
        && url.host_str().is_some_and(|host| !host.is_empty())
        && url.port().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path().is_empty()
        && url.query().is_none()
        && url.fragment().is_none();
    if !plain {
        return Err(invalid(
            "MEDIA_RTMP_URL",
            "expected rtmp://<host>:<port> and nothing else",
        ));
    }
    Ok(value)
}

fn api_url(lookup: &impl Fn(&str) -> Option<String>) -> Result<String, ConfigError> {
    let value = required(lookup, "MEDIA_API_URL")?;
    let url = parsed(&value, "MEDIA_API_URL")?;
    let on_the_tailnet = url
        .host_str()
        .is_some_and(|host| match host.parse::<Ipv4Addr>() {
            Ok(ip) => ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64,
            Err(_) => host.ends_with(".ts.net") || host.ends_with(".ts.net."),
        });
    if url.scheme() != "http" || !on_the_tailnet {
        return Err(invalid(
            "MEDIA_API_URL",
            "expected http:// with an address in 100.64.0.0/10 or a name ending in .ts.net",
        ));
    }
    Ok(value)
}

fn internal_bind_address(
    lookup: &impl Fn(&str) -> Option<String>,
    environment: Environment,
) -> Result<SocketAddr, ConfigError> {
    let address: SocketAddr = required(lookup, "MEDIA_INTERNAL_BIND_ADDRESS")?
        .parse()
        .map_err(|_| {
            invalid(
                "MEDIA_INTERNAL_BIND_ADDRESS",
                "expected an address and a port",
            )
        })?;
    if environment == Environment::Production && address.ip().is_unspecified() {
        return Err(invalid(
            "MEDIA_INTERNAL_BIND_ADDRESS",
            "expected the API's own address on media-link in production, never an unspecified one",
        ));
    }
    Ok(address)
}

fn auth_alert_per_minute(lookup: &impl Fn(&str) -> Option<String>) -> Result<u32, ConfigError> {
    match optional(lookup, "MEDIA_AUTH_ALERT_PER_MINUTE") {
        None => Ok(DEFAULT_AUTH_ALERT_PER_MINUTE),
        Some(value) => value
            .parse::<u32>()
            .ok()
            .filter(|count| *count > 0)
            .ok_or_else(|| {
                invalid(
                    "MEDIA_AUTH_ALERT_PER_MINUTE",
                    "expected a positive whole number",
                )
            }),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    const AUTH: &str = "3f9a1c7e5b2d8046af13c9e7d5b20864e1f7a3c9b5d20e86f4a1c7e3b9d50827";
    const REMUX: &str = "8c2e4a6f0b1d3957ce8a2f4b6d0193e57a9c1e3f5b7d2048c6e0a2f4b8d1936e";
    const VIEWER: &str = "d71b3f5a9e2c4086b1d73f5e9a0c2468fb3d5179e1a3c50d7f9b2e4a6c8013f5";
    const READER: &str = "52e8b0d4f6a1c3970e5b8d2f4a6c19e3b7d5f0a2c4e6981b3d5f7a0c2e4b6d89";

    fn on(overrides: &[(&str, &str)]) -> HashMap<String, String> {
        let mut variables: HashMap<String, String> = [
            ("MEDIA_INTERNAL_BIND_ADDRESS", "172.31.255.2:8082"),
            ("MEDIA_AUTH_SECRET", AUTH),
            ("MEDIA_REMUX_SECRET", REMUX),
            ("MEDIA_VIEWER_TOKEN_SECRET", VIEWER),
            ("MEDIA_PUBLIC_URL", "https://media.example.com"),
            ("MEDIA_RTMP_URL", "rtmp://media.example.com:1935"),
            ("MEDIA_API_URL", "http://100.101.102.103:9997"),
            ("MEDIA_PROXY_URL", "http://tailscale:1055"),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
        for (name, value) in overrides {
            variables.insert(name.to_string(), value.to_string());
        }
        variables
    }

    fn load_in(
        variables: &HashMap<String, String>,
        environment: Environment,
    ) -> Result<Option<MediaConfig>, ConfigError> {
        media(&|name: &str| variables.get(name).cloned(), environment)
    }

    fn load(variables: &HashMap<String, String>) -> Result<Option<MediaConfig>, ConfigError> {
        load_in(variables, Environment::Production)
    }

    fn refused(overrides: &[(&str, &str)]) -> Option<&'static str> {
        match load(&on(overrides)) {
            Err(ConfigError::Invalid { variable, .. }) => Some(variable),
            Err(ConfigError::Missing(variable)) => Some(variable),
            Ok(_) => None,
        }
    }

    fn without(name: &str) -> HashMap<String, String> {
        let mut variables = on(&[]);
        variables.remove(name);
        variables
    }

    #[test]
    fn cameras_are_off_when_no_required_variable_is_set() {
        let variables: HashMap<String, String> = [
            ("MEDIA_PROXY_URL", "http://tailscale:1055"),
            ("MEDIA_H265_ENABLED", "true"),
            ("MEDIA_AUTH_ALERT_PER_MINUTE", "10"),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();

        assert!(load(&HashMap::new()).unwrap().is_none());
        assert!(load(&variables).unwrap().is_none());
    }

    #[test]
    fn reads_every_variable_with_the_defaults() {
        let media = load(&on(&[])).unwrap().unwrap();

        assert_eq!(
            media.internal_bind_address,
            "172.31.255.2:8082".parse::<SocketAddr>().unwrap()
        );
        assert_eq!(media.auth_secret, AUTH);
        assert_eq!(media.api_url, "http://100.101.102.103:9997");
        assert_eq!(media.proxy_url.as_deref(), Some("http://tailscale:1055"));
        assert_eq!(media.alert_url, None);
        assert_eq!(media.auth_alert_per_minute, 600);
    }

    #[test]
    fn only_some_required_variables_stop_the_startup() {
        for variable in REQUIRED {
            assert_eq!(
                load(&without(variable)).err(),
                Some(ConfigError::Missing(variable)),
                "{variable}"
            );
        }
    }

    #[test]
    fn every_media_secret_is_hex_of_at_least_64_characters() {
        for variable in [
            "MEDIA_AUTH_SECRET",
            "MEDIA_REMUX_SECRET",
            "MEDIA_VIEWER_TOKEN_SECRET",
        ] {
            assert_eq!(refused(&[(variable, &AUTH[..63])]), Some(variable));
            assert_eq!(
                refused(&[(variable, &format!("{}g", &READER[..63]))]),
                Some(variable)
            );
        }
        assert_eq!(
            refused(&[
                ("MEDIA_INTERNAL_READER_ENABLED", "true"),
                ("MEDIA_INTERNAL_READER_TOKEN", "short"),
            ]),
            Some("MEDIA_INTERNAL_READER_TOKEN")
        );
        assert_eq!(
            refused(&[("MEDIA_AUTH_SECRET", &AUTH.to_uppercase())]),
            None
        );
    }

    #[test]
    fn a_media_secret_with_a_repeated_pattern_stops_the_startup() {
        let weak = [
            "0".repeat(64),
            "ab".repeat(32),
            "0123456789abcdef".repeat(4),
            "0123456789abcdefAB".repeat(4),
            "0123456".repeat(10),
        ];
        for variable in [
            "MEDIA_AUTH_SECRET",
            "MEDIA_REMUX_SECRET",
            "MEDIA_VIEWER_TOKEN_SECRET",
        ] {
            for value in &weak {
                assert_eq!(refused(&[(variable, value)]), Some(variable), "{value}");
            }
        }
        for value in &weak {
            assert_eq!(
                refused(&[("MEDIA_INTERNAL_READER_TOKEN", value)]),
                Some("MEDIA_INTERNAL_READER_TOKEN"),
                "{value}"
            );
        }
    }

    #[test]
    fn a_random_media_secret_is_accepted() {
        for value in [
            "a4c1e93f07b25d68e1f3a5c7092b4d6f8e0a2c4b6d1f3e5a7c9b0d2e4f6a8c13",
            READER,
        ] {
            assert_eq!(refused(&[("MEDIA_AUTH_SECRET", value)]), None, "{value}");
        }
    }

    #[test]
    fn a_weak_secret_error_names_the_variable_and_never_the_value() {
        let weak = "ab".repeat(32);
        let error = load(&on(&[("MEDIA_REMUX_SECRET", &weak)]))
            .err()
            .unwrap()
            .to_string();

        assert!(error.contains("MEDIA_REMUX_SECRET"));
        assert!(!error.contains(&weak));
    }

    #[test]
    fn any_two_equal_media_secrets_stop_the_startup() {
        assert_eq!(
            refused(&[("MEDIA_REMUX_SECRET", AUTH)]),
            Some("MEDIA_REMUX_SECRET")
        );
        assert_eq!(
            refused(&[("MEDIA_VIEWER_TOKEN_SECRET", &REMUX.to_uppercase())]),
            Some("MEDIA_VIEWER_TOKEN_SECRET")
        );
        assert_eq!(
            refused(&[("MEDIA_INTERNAL_READER_TOKEN", VIEWER)]),
            Some("MEDIA_INTERNAL_READER_TOKEN")
        );
    }

    #[test]
    fn the_internal_reader_is_off_by_default_and_needs_its_token_when_on() {
        assert_eq!(refused(&[("MEDIA_INTERNAL_READER_TOKEN", READER)]), None);
        assert_eq!(
            refused(&[("MEDIA_INTERNAL_READER_ENABLED", "true")]),
            Some("MEDIA_INTERNAL_READER_TOKEN")
        );
        assert_eq!(
            refused(&[("MEDIA_INTERNAL_READER_ENABLED", "yes")]),
            Some("MEDIA_INTERNAL_READER_ENABLED")
        );
        assert_eq!(
            refused(&[
                ("MEDIA_INTERNAL_READER_ENABLED", "true"),
                ("MEDIA_INTERNAL_READER_TOKEN", READER),
                (
                    "MEDIA_INTERNAL_NETWORKS",
                    "172.30.0.5/32, 172.30.0.6, fd00::5/128"
                ),
            ]),
            None
        );
    }

    #[test]
    fn the_internal_networks_hold_host_addresses_only() {
        for networks in [
            "172.30.0.0/24",
            "172.30.0.5/31",
            "fd00::/64",
            "0.0.0.0/0",
            "host",
        ] {
            assert_eq!(
                refused(&[
                    ("MEDIA_INTERNAL_READER_ENABLED", "true"),
                    ("MEDIA_INTERNAL_READER_TOKEN", READER),
                    ("MEDIA_INTERNAL_NETWORKS", networks),
                ]),
                Some("MEDIA_INTERNAL_NETWORKS"),
                "{networks}"
            );
        }
    }

    #[test]
    fn the_internal_networks_are_checked_even_with_the_reader_off() {
        assert_eq!(
            refused(&[("MEDIA_INTERNAL_NETWORKS", "172.30.0.0/24")]),
            Some("MEDIA_INTERNAL_NETWORKS")
        );
        assert_eq!(
            refused(&[("MEDIA_INTERNAL_NETWORKS", "172.30.0.5/32")]),
            None
        );
    }

    #[test]
    fn the_internal_reader_needs_its_networks_when_on() {
        for networks in [None, Some(""), Some(" , ")] {
            let mut variables = on(&[
                ("MEDIA_INTERNAL_READER_ENABLED", "true"),
                ("MEDIA_INTERNAL_READER_TOKEN", READER),
            ]);
            if let Some(networks) = networks {
                variables.insert("MEDIA_INTERNAL_NETWORKS".to_string(), networks.to_string());
            }
            assert_eq!(
                load(&variables).err(),
                Some(ConfigError::Missing("MEDIA_INTERNAL_NETWORKS")),
                "{networks:?}"
            );
        }
    }

    #[test]
    fn the_public_url_is_an_origin_only() {
        for url in [
            "https://media.example.com/cam",
            "https://media.example.com/?a=b",
            "https://media.example.com#a",
            "https://user:pass@media.example.com",
            "https://user@media.example.com",
        ] {
            assert_eq!(
                refused(&[("MEDIA_PUBLIC_URL", url)]),
                Some("MEDIA_PUBLIC_URL"),
                "{url}"
            );
        }
        for url in ["https://media.example.com", "https://media.example.com/"] {
            assert_eq!(refused(&[("MEDIA_PUBLIC_URL", url)]), None, "{url}");
        }
    }

    #[test]
    fn the_public_url_is_https_in_production_and_may_be_http_in_development() {
        assert_eq!(
            refused(&[("MEDIA_PUBLIC_URL", "http://media.example.com")]),
            Some("MEDIA_PUBLIC_URL")
        );
        assert!(
            load_in(
                &on(&[("MEDIA_PUBLIC_URL", "http://localhost:8889")]),
                Environment::Development
            )
            .unwrap()
            .is_some()
        );
        assert!(
            load_in(
                &on(&[("MEDIA_PUBLIC_URL", "ftp://localhost")]),
                Environment::Development
            )
            .is_err()
        );
    }

    #[test]
    fn the_rtmp_url_is_rtmp_with_a_host_and_a_port_and_nothing_else() {
        for url in [
            "https://media.example.com:1935",
            "rtmp://media.example.com",
            "rtmp://user:pass@media.example.com:1935",
            "rtmp://media.example.com:1935/in",
            "rtmp://media.example.com:1935/",
            "rtmp://media.example.com:1935?a=b",
            "rtmp://media.example.com:1935#a",
            "media.example.com:1935",
        ] {
            assert_eq!(
                refused(&[("MEDIA_RTMP_URL", url)]),
                Some("MEDIA_RTMP_URL"),
                "{url}"
            );
        }
    }

    #[test]
    fn the_control_api_is_reached_over_the_tailnet_only() {
        for url in [
            "http://scvc-media.tail1234.ts.net:9997",
            "http://scvc-media.tail1234.ts.net.:9997",
            "http://100.64.0.1:9997",
            "http://100.127.255.254:9997",
        ] {
            assert_eq!(refused(&[("MEDIA_API_URL", url)]), None, "{url}");
        }
        for url in [
            "https://100.64.0.1:9997",
            "http://100.128.0.1:9997",
            "http://100.63.255.255:9997",
            "http://10.0.0.1:9997",
            "http://mediamtx:9997",
            "http://ts.net.example.com:9997",
            "http://[fd7a:115c:a1e0::1]:9997",
        ] {
            assert_eq!(
                refused(&[("MEDIA_API_URL", url)]),
                Some("MEDIA_API_URL"),
                "{url}"
            );
        }
    }

    #[test]
    fn the_proxy_is_required_in_production_only() {
        assert_eq!(
            load(&without("MEDIA_PROXY_URL")).err(),
            Some(ConfigError::Missing("MEDIA_PROXY_URL"))
        );
        let media = load_in(&without("MEDIA_PROXY_URL"), Environment::Development)
            .unwrap()
            .unwrap();
        assert_eq!(media.proxy_url, None);
    }

    #[test]
    fn the_internal_listener_never_binds_an_unspecified_address_in_production() {
        for address in ["0.0.0.0:8082", "[::]:8082"] {
            assert_eq!(
                refused(&[("MEDIA_INTERNAL_BIND_ADDRESS", address)]),
                Some("MEDIA_INTERNAL_BIND_ADDRESS")
            );
            assert!(
                load_in(
                    &on(&[("MEDIA_INTERNAL_BIND_ADDRESS", address)]),
                    Environment::Development
                )
                .is_ok()
            );
        }
        assert_eq!(
            refused(&[("MEDIA_INTERNAL_BIND_ADDRESS", "172.31.255.2")]),
            Some("MEDIA_INTERNAL_BIND_ADDRESS")
        );
    }

    #[test]
    fn the_alert_url_is_optional_and_https_in_production() {
        assert_eq!(
            refused(&[("MEDIA_ALERT_URL", "http://monitor.example.com/ping")]),
            Some("MEDIA_ALERT_URL")
        );
        let media = load(&on(&[(
            "MEDIA_ALERT_URL",
            "https://monitor.example.com/ping",
        )]))
        .unwrap()
        .unwrap();
        assert_eq!(
            media.alert_url.as_deref(),
            Some("https://monitor.example.com/ping")
        );
    }

    #[test]
    fn the_alert_threshold_is_a_positive_whole_number() {
        for value in ["0", "-1", "many", "1.5"] {
            assert_eq!(
                refused(&[("MEDIA_AUTH_ALERT_PER_MINUTE", value)]),
                Some("MEDIA_AUTH_ALERT_PER_MINUTE"),
                "{value}"
            );
        }
        let media = load(&on(&[("MEDIA_AUTH_ALERT_PER_MINUTE", "120")]))
            .unwrap()
            .unwrap();
        assert_eq!(media.auth_alert_per_minute, 120);
    }

    #[test]
    fn h265_takes_true_or_false() {
        assert_eq!(refused(&[("MEDIA_H265_ENABLED", "true")]), None);
        assert_eq!(
            refused(&[("MEDIA_H265_ENABLED", "1")]),
            Some("MEDIA_H265_ENABLED")
        );
    }

    #[test]
    fn an_error_never_shows_a_secret() {
        let error = load(&on(&[("MEDIA_REMUX_SECRET", AUTH)]))
            .err()
            .unwrap()
            .to_string();

        assert!(!error.contains(AUTH));
    }
}
