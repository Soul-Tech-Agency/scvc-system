use std::fmt;
use std::net::SocketAddr;

use axum::http::HeaderValue;

const MIN_SECRET_BYTES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEnv {
    Development,
    Production,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientIpHeader {
    XForwardedFor,
    CfConnectingIp,
}

impl ClientIpHeader {
    pub fn name(self) -> &'static str {
        match self {
            Self::XForwardedFor => "x-forwarded-for",
            Self::CfConnectingIp => "cf-connecting-ip",
        }
    }
}

#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub bind_address: SocketAddr,
    pub app_env: AppEnv,
    pub allowed_origins: Vec<HeaderValue>,
    pub client_ip_header: ClientIpHeader,
    pub auth_code_secret: Vec<u8>,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("bind_address", &self.bind_address)
            .field("app_env", &self.app_env)
            .field("allowed_origins", &self.allowed_origins)
            .field("client_ip_header", &self.client_ip_header)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    #[error("missing environment variable {0}")]
    Missing(&'static str),
    #[error("invalid environment variable {name}: {reason}")]
    Invalid { name: &'static str, reason: String },
}

impl Config {
    pub fn from_env(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let required = |name: &'static str| {
            lookup(name)
                .filter(|value| !value.trim().is_empty())
                .ok_or(ConfigError::Missing(name))
        };
        let invalid = |name: &'static str, reason: &str| ConfigError::Invalid {
            name,
            reason: reason.to_string(),
        };

        let database_url = required("DATABASE_URL")?;

        let bind_address = required("BIND_ADDRESS")?
            .trim()
            .parse()
            .map_err(|_| invalid("BIND_ADDRESS", "expected an address such as 0.0.0.0:8080"))?;

        let app_env = match required("APP_ENV")?.trim() {
            "development" => AppEnv::Development,
            "production" => AppEnv::Production,
            _ => return Err(invalid("APP_ENV", "expected development or production")),
        };

        let allowed_origins = required("ALLOWED_ORIGINS")?
            .split(',')
            .map(str::trim)
            .filter(|origin| !origin.is_empty())
            .map(|origin| {
                if origin == "*"
                    || !(origin.starts_with("http://") || origin.starts_with("https://"))
                {
                    return Err(invalid(
                        "ALLOWED_ORIGINS",
                        "expected comma-separated origins such as https://app.example.com",
                    ));
                }
                HeaderValue::from_str(origin.trim_end_matches('/')).map_err(|_| {
                    invalid("ALLOWED_ORIGINS", "an origin is not a valid header value")
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        if allowed_origins.is_empty() {
            return Err(invalid("ALLOWED_ORIGINS", "expected at least one origin"));
        }

        let client_ip_header = match lookup("CLIENT_IP_HEADER")
            .map(|value| value.trim().to_ascii_lowercase())
            .filter(|value| !value.is_empty())
            .as_deref()
        {
            None | Some("x-forwarded-for") => ClientIpHeader::XForwardedFor,
            Some("cf-connecting-ip") => ClientIpHeader::CfConnectingIp,
            Some(_) => {
                return Err(invalid(
                    "CLIENT_IP_HEADER",
                    "expected x-forwarded-for or cf-connecting-ip",
                ));
            }
        };

        let auth_code_secret = required("AUTH_CODE_SECRET")?.into_bytes();
        if auth_code_secret.len() < MIN_SECRET_BYTES {
            return Err(invalid("AUTH_CODE_SECRET", "expected at least 32 bytes"));
        }

        Ok(Self {
            database_url,
            bind_address,
            app_env,
            allowed_origins,
            client_ip_header,
            auth_code_secret,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    const SECRET: &str = "0123456789abcdef0123456789abcdef";

    fn env(overrides: &[(&str, Option<&str>)]) -> Result<Config, ConfigError> {
        let mut values: HashMap<&str, Option<&str>> = HashMap::from([
            ("DATABASE_URL", Some("postgres://localhost/scvc")),
            ("BIND_ADDRESS", Some("0.0.0.0:8080")),
            ("APP_ENV", Some("production")),
            (
                "ALLOWED_ORIGINS",
                Some("https://app.example.com, https://admin.example.com/"),
            ),
            ("AUTH_CODE_SECRET", Some(SECRET)),
        ]);
        for (name, value) in overrides {
            values.insert(name, *value);
        }
        Config::from_env(|name| values.get(name).copied().flatten().map(str::to_string))
    }

    #[test]
    fn reads_a_complete_environment() {
        let config = env(&[]).unwrap();

        assert_eq!(config.bind_address, "0.0.0.0:8080".parse().unwrap());
        assert_eq!(config.app_env, AppEnv::Production);
        assert_eq!(
            config.allowed_origins,
            vec![
                HeaderValue::from_static("https://app.example.com"),
                HeaderValue::from_static("https://admin.example.com")
            ]
        );
        assert_eq!(config.client_ip_header, ClientIpHeader::XForwardedFor);
        assert_eq!(config.auth_code_secret, SECRET.as_bytes());
    }

    #[test]
    fn reports_each_missing_required_variable() {
        for name in [
            "DATABASE_URL",
            "BIND_ADDRESS",
            "APP_ENV",
            "ALLOWED_ORIGINS",
            "AUTH_CODE_SECRET",
        ] {
            assert_eq!(env(&[(name, None)]).err(), Some(ConfigError::Missing(name)));
        }
    }

    #[test]
    fn treats_blank_as_missing() {
        assert_eq!(
            env(&[("DATABASE_URL", Some("  "))]).err(),
            Some(ConfigError::Missing("DATABASE_URL"))
        );
    }

    #[test]
    fn rejects_invalid_bind_address() {
        assert!(matches!(
            env(&[("BIND_ADDRESS", Some("localhost"))]),
            Err(ConfigError::Invalid {
                name: "BIND_ADDRESS",
                ..
            })
        ));
    }

    #[test]
    fn reads_development_env() {
        assert_eq!(
            env(&[("APP_ENV", Some("development"))]).unwrap().app_env,
            AppEnv::Development
        );
    }

    #[test]
    fn rejects_unknown_app_env() {
        assert!(matches!(
            env(&[("APP_ENV", Some("staging"))]),
            Err(ConfigError::Invalid {
                name: "APP_ENV",
                ..
            })
        ));
    }

    #[test]
    fn rejects_wildcard_origin() {
        assert!(matches!(
            env(&[("ALLOWED_ORIGINS", Some("*"))]),
            Err(ConfigError::Invalid {
                name: "ALLOWED_ORIGINS",
                ..
            })
        ));
    }

    #[test]
    fn rejects_origin_without_scheme() {
        assert!(matches!(
            env(&[("ALLOWED_ORIGINS", Some("app.example.com"))]),
            Err(ConfigError::Invalid {
                name: "ALLOWED_ORIGINS",
                ..
            })
        ));
    }

    #[test]
    fn rejects_empty_origin_list() {
        assert!(matches!(
            env(&[("ALLOWED_ORIGINS", Some(" , "))]),
            Err(ConfigError::Invalid {
                name: "ALLOWED_ORIGINS",
                ..
            })
        ));
    }

    #[test]
    fn reads_cloudflare_client_ip_header() {
        assert_eq!(
            env(&[("CLIENT_IP_HEADER", Some("CF-Connecting-IP"))])
                .unwrap()
                .client_ip_header,
            ClientIpHeader::CfConnectingIp
        );
    }

    #[test]
    fn rejects_unknown_client_ip_header() {
        assert!(matches!(
            env(&[("CLIENT_IP_HEADER", Some("x-real-ip"))]),
            Err(ConfigError::Invalid {
                name: "CLIENT_IP_HEADER",
                ..
            })
        ));
    }

    #[test]
    fn rejects_short_auth_code_secret() {
        assert!(matches!(
            env(&[("AUTH_CODE_SECRET", Some("too-short"))]),
            Err(ConfigError::Invalid {
                name: "AUTH_CODE_SECRET",
                ..
            })
        ));
    }

    #[test]
    fn debug_hides_secret_and_database_url() {
        let output = format!("{:?}", env(&[]).unwrap());

        assert!(!output.contains(SECRET));
        assert!(!output.contains("postgres://"));
    }
}
