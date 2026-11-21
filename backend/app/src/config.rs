use std::fmt;
use std::net::SocketAddr;

use axum::http::HeaderValue;

const MIN_SECRET_BYTES: usize = 32;
const DEFAULT_MAX_CONNECTIONS: u32 = 20;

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
    pub database_max_connections: u32,
    pub bind_address: SocketAddr,
    pub app_env: AppEnv,
    pub app_name: String,
    pub allowed_origins: Vec<HeaderValue>,
    pub client_ip_header: ClientIpHeader,
    pub auth_code_secret: Vec<u8>,
    pub messaging: Option<Messaging>,
}

#[derive(Clone)]
pub struct Messaging {
    pub smtp_host: String,
    pub smtp_port: u16,
    pub smtp_username: String,
    pub smtp_password: String,
    pub smtp_from: String,
    pub evolution_api_url: String,
    pub evolution_instance: String,
    pub evolution_instance_token: String,
}

impl fmt::Debug for Messaging {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Messaging")
            .field("smtp_host", &self.smtp_host)
            .field("smtp_port", &self.smtp_port)
            .field(
                "evolution_api_host",
                &self
                    .evolution_api_url
                    .split_once("://")
                    .map(|(_, rest)| rest)
                    .unwrap_or_default()
                    .split(['/', '?', '#'])
                    .next()
                    .and_then(|authority| authority.rsplit('@').next()),
            )
            .field("evolution_instance", &self.evolution_instance)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("database_max_connections", &self.database_max_connections)
            .field("bind_address", &self.bind_address)
            .field("app_env", &self.app_env)
            .field("app_name", &self.app_name)
            .field("allowed_origins", &self.allowed_origins)
            .field("client_ip_header", &self.client_ip_header)
            .field("messaging", &self.messaging)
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

        let database_max_connections = match lookup("DATABASE_MAX_CONNECTIONS")
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
        {
            None => DEFAULT_MAX_CONNECTIONS,
            Some(value) => value
                .parse::<u32>()
                .ok()
                .filter(|count| *count > 0)
                .ok_or_else(|| {
                    invalid(
                        "DATABASE_MAX_CONNECTIONS",
                        "expected a whole number greater than 0",
                    )
                })?,
        };

        let bind_address = required("BIND_ADDRESS")?
            .trim()
            .parse()
            .map_err(|_| invalid("BIND_ADDRESS", "expected an address such as 0.0.0.0:8080"))?;

        let app_env = match required("APP_ENV")?.trim() {
            "development" => AppEnv::Development,
            "production" => AppEnv::Production,
            _ => return Err(invalid("APP_ENV", "expected development or production")),
        };

        let app_name = required("APP_NAME")?.trim().to_string();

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

        let messaging = match app_env {
            AppEnv::Development => None,
            AppEnv::Production => Some(Messaging {
                smtp_host: required("SMTP_HOST")?.trim().to_string(),
                smtp_port: required("SMTP_PORT")?
                    .trim()
                    .parse::<u16>()
                    .ok()
                    .filter(|port| *port > 0)
                    .ok_or_else(|| invalid("SMTP_PORT", "expected a port such as 465 or 587"))?,
                smtp_username: required("SMTP_USERNAME")?,
                smtp_password: required("SMTP_PASSWORD")?,
                smtp_from: required("SMTP_FROM")?.trim().to_string(),
                evolution_api_url: required("EVOLUTION_API_URL")?.trim().to_string(),
                evolution_instance: required("EVOLUTION_INSTANCE")?.trim().to_string(),
                evolution_instance_token: required("EVOLUTION_INSTANCE_TOKEN")?,
            }),
        };

        Ok(Self {
            database_url,
            database_max_connections,
            bind_address,
            app_env,
            app_name,
            allowed_origins,
            client_ip_header,
            auth_code_secret,
            messaging,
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
            ("APP_NAME", Some("Armazém")),
            ("SMTP_HOST", Some("smtp.example.com")),
            ("SMTP_PORT", Some("587")),
            ("SMTP_USERNAME", Some("mailer")),
            ("SMTP_PASSWORD", Some("smtp-password-value")),
            ("SMTP_FROM", Some("Armazém <no-reply@example.com>")),
            ("EVOLUTION_API_URL", Some("https://evolution.example.com")),
            ("EVOLUTION_INSTANCE", Some("armazem")),
            ("EVOLUTION_INSTANCE_TOKEN", Some("evolution-token-value")),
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
        assert_eq!(config.app_name, "Armazém");
        assert_eq!(config.database_max_connections, 20);
        let messaging = config.messaging.unwrap();
        assert_eq!(messaging.smtp_host, "smtp.example.com");
        assert_eq!(messaging.smtp_port, 587);
        assert_eq!(messaging.smtp_from, "Armazém <no-reply@example.com>");
        assert_eq!(messaging.evolution_api_url, "https://evolution.example.com");
        assert_eq!(messaging.evolution_instance, "armazem");
        assert_eq!(messaging.evolution_instance_token, "evolution-token-value");
    }

    #[test]
    fn production_needs_every_messaging_variable() {
        for name in [
            "SMTP_HOST",
            "SMTP_PORT",
            "SMTP_USERNAME",
            "SMTP_PASSWORD",
            "SMTP_FROM",
            "EVOLUTION_API_URL",
            "EVOLUTION_INSTANCE",
            "EVOLUTION_INSTANCE_TOKEN",
        ] {
            assert_eq!(env(&[(name, None)]).err(), Some(ConfigError::Missing(name)));
        }
    }

    #[test]
    fn development_ignores_the_messaging_variables() {
        let config = env(&[
            ("APP_ENV", Some("development")),
            ("SMTP_HOST", None),
            ("SMTP_PORT", Some("not a port")),
            ("EVOLUTION_INSTANCE_TOKEN", None),
        ])
        .unwrap();

        assert!(config.messaging.is_none());
    }

    #[test]
    fn rejects_an_invalid_smtp_port() {
        for port in ["0", "70000", "smtp"] {
            assert!(matches!(
                env(&[("SMTP_PORT", Some(port))]),
                Err(ConfigError::Invalid {
                    name: "SMTP_PORT",
                    ..
                })
            ));
        }
    }

    #[test]
    fn reads_the_pool_size() {
        assert_eq!(
            env(&[("DATABASE_MAX_CONNECTIONS", Some(" 50 "))])
                .unwrap()
                .database_max_connections,
            50
        );
        assert_eq!(
            env(&[("DATABASE_MAX_CONNECTIONS", Some(""))])
                .unwrap()
                .database_max_connections,
            20
        );
        for value in ["0", "-1", "many"] {
            assert!(matches!(
                env(&[("DATABASE_MAX_CONNECTIONS", Some(value))]),
                Err(ConfigError::Invalid {
                    name: "DATABASE_MAX_CONNECTIONS",
                    ..
                })
            ));
        }
    }

    #[test]
    fn reports_each_missing_required_variable() {
        for name in [
            "DATABASE_URL",
            "BIND_ADDRESS",
            "APP_ENV",
            "ALLOWED_ORIGINS",
            "AUTH_CODE_SECRET",
            "APP_NAME",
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
        assert!(!output.contains("smtp-password-value"));
        assert!(!output.contains("evolution-token-value"));
        assert!(!output.contains("mailer"));
        assert!(output.contains("evolution.example.com"));
    }

    #[test]
    fn debug_shows_only_the_evolution_host() {
        let output = format!(
            "{:?}",
            env(&[(
                "EVOLUTION_API_URL",
                Some("https://evouser:url-secret@evolution.example.com/api?key=abc")
            )])
            .unwrap()
        );

        assert!(output.contains("evolution.example.com"));
        assert!(!output.contains("url-secret"));
        assert!(!output.contains("evouser"));
        assert!(!output.contains("key=abc"));
    }
}
