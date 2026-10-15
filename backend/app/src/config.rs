use std::net::SocketAddr;

use axum::http::HeaderValue;
use base64::Engine;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};

const BASE64: GeneralPurpose = GeneralPurpose::new(
    &STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Environment {
    Development,
    Production,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientIpHeader {
    XForwardedFor,
    CfConnectingIp,
}

pub struct Config {
    pub database_url: String,
    pub bind_address: SocketAddr,
    pub environment: Environment,
    pub allowed_origins: Vec<HeaderValue>,
    pub client_ip_header: ClientIpHeader,
    pub auth: auth::Settings,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    #[error("missing environment variable {0}")]
    Missing(&'static str),
    #[error("invalid environment variable {variable}: {reason}")]
    Invalid {
        variable: &'static str,
        reason: String,
    },
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let environment = environment(&lookup)?;
        Ok(Self {
            database_url: required(&lookup, "DATABASE_URL")?,
            bind_address: bind_address(&lookup)?,
            environment,
            allowed_origins: allowed_origins(&lookup)?,
            client_ip_header: client_ip_header(&lookup)?,
            auth: auth::Settings {
                code_secret: code_secret(&lookup)?,
                log_codes: environment == Environment::Development,
            },
        })
    }
}

pub fn database_url_from_env() -> Result<String, ConfigError> {
    required(&|name: &str| std::env::var(name).ok(), "DATABASE_URL")
}

fn optional(lookup: &impl Fn(&str) -> Option<String>, variable: &'static str) -> Option<String> {
    lookup(variable)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn required(
    lookup: &impl Fn(&str) -> Option<String>,
    variable: &'static str,
) -> Result<String, ConfigError> {
    optional(lookup, variable).ok_or(ConfigError::Missing(variable))
}

fn invalid(variable: &'static str, reason: impl Into<String>) -> ConfigError {
    ConfigError::Invalid {
        variable,
        reason: reason.into(),
    }
}

fn bind_address(lookup: &impl Fn(&str) -> Option<String>) -> Result<SocketAddr, ConfigError> {
    required(lookup, "BIND_ADDRESS")?
        .parse()
        .map_err(|_| invalid("BIND_ADDRESS", "expected an ip:port such as 0.0.0.0:8080"))
}

fn environment(lookup: &impl Fn(&str) -> Option<String>) -> Result<Environment, ConfigError> {
    match required(lookup, "APP_ENV")?.as_str() {
        "development" => Ok(Environment::Development),
        "production" => Ok(Environment::Production),
        _ => Err(invalid("APP_ENV", "expected development or production")),
    }
}

fn code_secret(lookup: &impl Fn(&str) -> Option<String>) -> Result<auth::CodeSecret, ConfigError> {
    let rejected = || {
        invalid(
            "AUTH_CODE_SECRET",
            "expected base64 of at least 32 random bytes, such as the output of `openssl rand -base64 48`",
        )
    };
    let bytes = BASE64
        .decode(required(lookup, "AUTH_CODE_SECRET")?)
        .map_err(|_| rejected())?;
    auth::CodeSecret::new(&bytes).map_err(|_| rejected())
}

fn client_ip_header(
    lookup: &impl Fn(&str) -> Option<String>,
) -> Result<ClientIpHeader, ConfigError> {
    match optional(lookup, "CLIENT_IP_HEADER")
        .map(|value| value.to_ascii_lowercase())
        .as_deref()
    {
        None | Some("x-forwarded-for") => Ok(ClientIpHeader::XForwardedFor),
        Some("cf-connecting-ip") => Ok(ClientIpHeader::CfConnectingIp),
        Some(_) => Err(invalid(
            "CLIENT_IP_HEADER",
            "expected x-forwarded-for or cf-connecting-ip",
        )),
    }
}

fn allowed_origins(
    lookup: &impl Fn(&str) -> Option<String>,
) -> Result<Vec<HeaderValue>, ConfigError> {
    required(lookup, "ALLOWED_ORIGINS")?
        .split(',')
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
        .map(origin)
        .collect::<Result<Vec<_>, _>>()
        .and_then(|origins| {
            if origins.is_empty() {
                Err(ConfigError::Missing("ALLOWED_ORIGINS"))
            } else {
                Ok(origins)
            }
        })
}

fn origin(value: &str) -> Result<HeaderValue, ConfigError> {
    let value = value.to_ascii_lowercase();
    let host = value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"));

    match host {
        Some(host)
            if !host.is_empty()
                && !host.contains(['/', '*', '?', '#', ' '])
                && !host.ends_with(':') =>
        {
            HeaderValue::from_str(&value).map_err(|_| invalid_origin(&value))
        }
        _ => Err(invalid_origin(&value)),
    }
}

fn invalid_origin(value: &str) -> ConfigError {
    invalid(
        "ALLOWED_ORIGINS",
        format!("{value} is not an origin such as https://app.example.com"),
    )
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn variables(overrides: &[(&str, &str)]) -> HashMap<String, String> {
        let mut variables: HashMap<String, String> = [
            ("DATABASE_URL", "postgres://user:secret@localhost:5432/db"),
            ("BIND_ADDRESS", "0.0.0.0:8080"),
            ("APP_ENV", "production"),
            ("ALLOWED_ORIGINS", "https://app.example.com"),
            (
                "AUTH_CODE_SECRET",
                "YS1kZXZlbG9wbWVudC1zZWNyZXQtb2YtYXQtbGVhc3QtMzItYnl0ZXM=",
            ),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
        for (name, value) in overrides {
            variables.insert(name.to_string(), value.to_string());
        }
        variables
    }

    fn load(variables: HashMap<String, String>) -> Result<Config, ConfigError> {
        Config::from_lookup(|name| variables.get(name).cloned())
    }

    fn without(name: &str) -> HashMap<String, String> {
        let mut variables = variables(&[]);
        variables.remove(name);
        variables
    }

    #[test]
    fn reads_every_variable() {
        let config = load(variables(&[
            (
                "ALLOWED_ORIGINS",
                "https://app.example.com, http://localhost:3000",
            ),
            ("CLIENT_IP_HEADER", "cf-connecting-ip"),
        ]))
        .unwrap();

        assert_eq!(
            config.database_url,
            "postgres://user:secret@localhost:5432/db"
        );
        assert_eq!(config.bind_address, "0.0.0.0:8080".parse().unwrap());
        assert_eq!(config.environment, Environment::Production);
        assert_eq!(
            config.allowed_origins,
            vec![
                HeaderValue::from_static("https://app.example.com"),
                HeaderValue::from_static("http://localhost:3000"),
            ]
        );
        assert_eq!(config.client_ip_header, ClientIpHeader::CfConnectingIp);
    }

    #[test]
    fn client_ip_header_defaults_to_x_forwarded_for() {
        assert_eq!(
            load(variables(&[])).unwrap().client_ip_header,
            ClientIpHeader::XForwardedFor
        );
        assert_eq!(
            load(variables(&[("CLIENT_IP_HEADER", "")]))
                .unwrap()
                .client_ip_header,
            ClientIpHeader::XForwardedFor
        );
    }

    #[test]
    fn reads_the_development_environment() {
        assert_eq!(
            load(variables(&[("APP_ENV", "development")]))
                .unwrap()
                .environment,
            Environment::Development
        );
    }

    #[test]
    fn stops_when_a_required_variable_is_missing() {
        for name in [
            "DATABASE_URL",
            "BIND_ADDRESS",
            "APP_ENV",
            "ALLOWED_ORIGINS",
            "AUTH_CODE_SECRET",
        ] {
            assert_eq!(load(without(name)).err(), Some(ConfigError::Missing(name)));
        }
    }

    #[test]
    fn an_empty_value_counts_as_missing() {
        assert_eq!(
            load(variables(&[("DATABASE_URL", "  ")])).err(),
            Some(ConfigError::Missing("DATABASE_URL"))
        );
        assert_eq!(
            load(variables(&[("ALLOWED_ORIGINS", " , ")])).err(),
            Some(ConfigError::Missing("ALLOWED_ORIGINS"))
        );
    }

    fn invalid_variable(overrides: &[(&str, &str)]) -> Option<&'static str> {
        match load(variables(overrides)) {
            Err(ConfigError::Invalid { variable, .. }) => Some(variable),
            _ => None,
        }
    }

    #[test]
    fn rejects_an_invalid_bind_address() {
        assert_eq!(
            invalid_variable(&[("BIND_ADDRESS", "localhost")]),
            Some("BIND_ADDRESS")
        );
    }

    #[test]
    fn rejects_an_unknown_environment() {
        assert_eq!(invalid_variable(&[("APP_ENV", "staging")]), Some("APP_ENV"));
    }

    #[test]
    fn rejects_an_unknown_client_ip_header() {
        assert_eq!(
            invalid_variable(&[("CLIENT_IP_HEADER", "x-real-ip")]),
            Some("CLIENT_IP_HEADER")
        );
    }

    #[test]
    fn rejects_values_that_are_not_origins() {
        for value in [
            "app.example.com",
            "https://app.example.com/",
            "https://app.example.com/path",
            "*",
            "https://*.example.com",
            "ftp://app.example.com",
            "https://",
        ] {
            assert_eq!(
                invalid_variable(&[("ALLOWED_ORIGINS", value)]),
                Some("ALLOWED_ORIGINS"),
                "{value}"
            );
        }
    }

    #[test]
    fn lowercases_the_origins() {
        assert_eq!(
            load(variables(&[(
                "ALLOWED_ORIGINS",
                "HTTPS://App.Example.com:8443"
            )]))
            .unwrap()
            .allowed_origins,
            vec![HeaderValue::from_static("https://app.example.com:8443")]
        );
    }

    #[test]
    fn client_ip_header_is_case_insensitive_and_trimmed() {
        for value in ["CF-Connecting-IP", " cf-connecting-ip "] {
            assert_eq!(
                load(variables(&[("CLIENT_IP_HEADER", value)]))
                    .unwrap()
                    .client_ip_header,
                ClientIpHeader::CfConnectingIp,
                "{value}"
            );
        }
        assert_eq!(
            load(variables(&[("CLIENT_IP_HEADER", "X-Forwarded-For")]))
                .unwrap()
                .client_ip_header,
            ClientIpHeader::XForwardedFor
        );
    }

    #[test]
    fn bind_address_accepts_ipv6_and_rejects_a_missing_port() {
        assert_eq!(
            load(variables(&[("BIND_ADDRESS", "[::1]:8080")]))
                .unwrap()
                .bind_address,
            "[::1]:8080".parse().unwrap()
        );
        assert_eq!(
            invalid_variable(&[("BIND_ADDRESS", "0.0.0.0")]),
            Some("BIND_ADDRESS")
        );
        assert_eq!(
            invalid_variable(&[("BIND_ADDRESS", ":8080")]),
            Some("BIND_ADDRESS")
        );
    }

    #[test]
    fn origins_keep_the_scheme_and_the_port() {
        let config = load(variables(&[(
            "ALLOWED_ORIGINS",
            "http://localhost:3000,https://app.example.com:8443",
        )]))
        .unwrap();

        assert_eq!(
            config.allowed_origins,
            vec![
                HeaderValue::from_static("http://localhost:3000"),
                HeaderValue::from_static("https://app.example.com:8443"),
            ]
        );
    }

    #[test]
    fn rejects_an_origin_with_a_trailing_colon_or_a_query() {
        for value in [
            "https://app.example.com:",
            "https://app.example.com?x=1",
            "https://app.example.com#top",
            "https://app example.com",
        ] {
            assert_eq!(
                invalid_variable(&[("ALLOWED_ORIGINS", value)]),
                Some("ALLOWED_ORIGINS"),
                "{value}"
            );
        }
    }

    #[test]
    fn one_invalid_origin_among_valid_ones_stops_the_startup() {
        assert_eq!(
            invalid_variable(&[("ALLOWED_ORIGINS", "https://app.example.com,*")]),
            Some("ALLOWED_ORIGINS")
        );
    }

    #[test]
    fn the_database_url_is_used_as_given() {
        let config = load(variables(&[(
            "DATABASE_URL",
            " postgres://user:p%40ss@db:5432/management?sslmode=require ",
        )]))
        .unwrap();

        assert_eq!(
            config.database_url,
            "postgres://user:p%40ss@db:5432/management?sslmode=require"
        );
    }

    #[test]
    fn the_error_of_an_invalid_origin_does_not_pick_up_other_variables() {
        let error = load(variables(&[("ALLOWED_ORIGINS", "ftp://x.example.com")]))
            .err()
            .unwrap();

        assert!(error.to_string().contains("ALLOWED_ORIGINS"));
        assert!(!error.to_string().contains("secret"));
    }

    #[test]
    fn the_code_secret_is_base64_of_at_least_32_bytes() {
        let thirty_one = "eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eA==";
        let thirty_two = "eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHg=";

        assert_eq!(
            invalid_variable(&[("AUTH_CODE_SECRET", thirty_one)]),
            Some("AUTH_CODE_SECRET")
        );
        assert!(load(variables(&[("AUTH_CODE_SECRET", thirty_two)])).is_ok());
        assert!(
            load(variables(&[(
                "AUTH_CODE_SECRET",
                thirty_two.trim_end_matches('=')
            )]))
            .is_ok()
        );
    }

    #[test]
    fn a_code_secret_that_is_not_base64_stops_the_startup() {
        for value in [
            "not base64!",
            "a-development-secret-of-at-least-32-bytes",
            "YWJj*ZGVm",
        ] {
            assert_eq!(
                invalid_variable(&[("AUTH_CODE_SECRET", value)]),
                Some("AUTH_CODE_SECRET"),
                "{value}"
            );
        }
    }

    #[test]
    fn the_code_secret_error_says_how_to_make_one() {
        let error = load(variables(&[("AUTH_CODE_SECRET", "c2hvcnQ=")]))
            .err()
            .unwrap();

        assert!(error.to_string().contains("base64"));
        assert!(error.to_string().contains("32"));
    }

    #[test]
    fn codes_go_to_the_log_only_in_development() {
        assert!(
            load(variables(&[("APP_ENV", "development")]))
                .unwrap()
                .auth
                .log_codes
        );
        assert!(!load(variables(&[])).unwrap().auth.log_codes);
    }

    #[test]
    fn the_error_of_a_short_code_secret_does_not_show_it() {
        let error = load(variables(&[("AUTH_CODE_SECRET", "secret-value")]))
            .err()
            .unwrap();

        assert!(error.to_string().contains("AUTH_CODE_SECRET"));
        assert!(!error.to_string().contains("secret-value"));
    }

    #[test]
    fn errors_name_the_variable_without_its_value() {
        let error = load(variables(&[("BIND_ADDRESS", "secret-value")]))
            .err()
            .unwrap();

        assert!(error.to_string().contains("BIND_ADDRESS"));
        assert!(!error.to_string().contains("secret-value"));
    }
}
