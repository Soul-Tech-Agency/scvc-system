use std::net::{IpAddr, SocketAddr};

use axum::http::HeaderValue;
use base64::Engine;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};

mod media;
mod technical_supplier;

pub use media::MediaConfig;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IpRange {
    network: IpAddr,
    prefix: u8,
}

impl IpRange {
    pub fn parse(value: &str) -> Option<Self> {
        let (address, prefix) = value.trim().split_once('/')?;
        let network: IpAddr = address.parse().ok()?;
        let prefix: u8 = prefix.parse().ok()?;
        let bits = if network.is_ipv4() { 32 } else { 128 };
        (prefix <= bits).then_some(Self { network, prefix })
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self.network, ip.to_canonical()) {
            (IpAddr::V4(network), IpAddr::V4(ip)) => {
                let mask = u32::MAX
                    .checked_shl(32 - u32::from(self.prefix))
                    .unwrap_or(0);
                u32::from(network) & mask == u32::from(ip) & mask
            }
            (IpAddr::V6(network), IpAddr::V6(ip)) => {
                let mask = u128::MAX
                    .checked_shl(128 - u32::from(self.prefix))
                    .unwrap_or(0);
                u128::from(network) & mask == u128::from(ip) & mask
            }
            _ => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientIpSource {
    pub header: ClientIpHeader,
    pub trusted_proxy_hops: usize,
    pub cloudflare_ranges: Vec<IpRange>,
}

pub const DEFAULT_DATABASE_MAX_CONNECTIONS: u32 = 20;
pub const MIN_DATABASE_MAX_CONNECTIONS: u32 = 10;
const MIN_IPV4_PREFIX: u8 = 8;
const MIN_IPV6_PREFIX: u8 = 16;

pub enum Messaging {
    Log,
    Providers {
        smtp: notification::SmtpSettings,
        evolution: notification::EvolutionSettings,
    },
}

pub enum FileStorageSettings {
    Local,
    S3(crate::gateways::S3Settings),
}

const S3_VARIABLES: [&str; 5] = [
    "S3_ENDPOINT",
    "S3_REGION",
    "S3_BUCKET",
    "S3_ACCESS_KEY_ID",
    "S3_SECRET_ACCESS_KEY",
];

const ASSISTANT_VARIABLES: [&str; 4] = [
    "ASSISTANT_ISSUER_URL",
    "APP_URL",
    "MCP_PUBLIC_URL",
    "MCP_INTROSPECTION_SECRET",
];
const DEFAULT_ASSISTANT_REDIRECT_URIS: &str =
    "https://claude.ai/api/mcp/auth_callback,http://localhost/callback,http://127.0.0.1/callback";
const MIN_INTROSPECTION_SECRET: usize = 32;

pub struct Config {
    pub assistant: Option<auth::AssistantSettings>,
    pub database_url: String,
    pub database_max_connections: u32,
    pub bind_address: SocketAddr,
    pub environment: Environment,
    pub allowed_origins: Vec<HeaderValue>,
    pub client_ip_header: ClientIpHeader,
    pub trusted_proxy_hops: usize,
    pub cloudflare_ranges: Vec<IpRange>,
    pub auth: auth::Settings,
    pub not_charged_preview_key: finance::NotChargedPreviewKey,
    pub notification: notification::Settings,
    pub awaiting_alert_mode: weighing::AwaitingAlertMode,
    pub messaging: Messaging,
    pub certificate_key: [u8; 32],
    pub technical_supplier: fiscal::TechnicalSupplier,
    pub file_storage: FileStorageSettings,
    pub scale_app_download_base_url: Option<String>,
    pub fiscal_retention_purge_enabled: bool,
    pub inventory_batch: inventory::BatchLimits,
    pub cameras_enabled: bool,
    pub media: Option<MediaConfig>,
    pub typeset_concurrency: usize,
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

    pub(crate) fn from_lookup(
        lookup: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, ConfigError> {
        let environment = environment(&lookup)?;
        let client_ip_header = client_ip_header(&lookup)?;
        let awaiting_alert_mode = awaiting_alert_mode(&lookup)?;
        let cameras_enabled = cameras_enabled(&lookup)?;
        let code_secret_bytes = code_secret_bytes(&lookup)?;
        Ok(Self {
            assistant: assistant(&lookup, environment)?,
            database_url: required(&lookup, "DATABASE_URL")?,
            database_max_connections: database_max_connections(&lookup)?,
            bind_address: bind_address(&lookup)?,
            environment,
            allowed_origins: allowed_origins(&lookup)?,
            client_ip_header,
            trusted_proxy_hops: trusted_proxy_hops(&lookup, environment)?,
            cloudflare_ranges: cloudflare_ranges(&lookup, environment, client_ip_header)?,
            auth: auth::Settings {
                code_secret: code_secret(&code_secret_bytes)?,
                log_codes: environment == Environment::Development,
            },
            not_charged_preview_key: not_charged_preview_key(&code_secret_bytes)?,
            notification: notification::Settings {
                app_name: required(&lookup, "APP_NAME")?,
                app_url: app_url(&lookup, environment, awaiting_alert_mode)?,
            },
            awaiting_alert_mode,
            messaging: messaging(&lookup, environment)?,
            certificate_key: certificate_key(&lookup)?,
            technical_supplier: technical_supplier::technical_supplier(&lookup),
            file_storage: file_storage(&lookup, environment)?,
            scale_app_download_base_url: scale_app_download_base_url(&lookup, environment)?,
            fiscal_retention_purge_enabled: fiscal_retention_purge_enabled(&lookup)?,
            inventory_batch: inventory_batch(&lookup)?,
            cameras_enabled,
            media: if cameras_enabled {
                media::media(&lookup, environment)?
            } else {
                None
            },
            typeset_concurrency: typeset_concurrency(&lookup)?,
        })
    }

    pub fn cameras(&self) -> Option<&MediaConfig> {
        self.media.as_ref().filter(|_| self.cameras_enabled)
    }

    pub fn client_ip(&self) -> ClientIpSource {
        ClientIpSource {
            header: self.client_ip_header,
            trusted_proxy_hops: self.trusted_proxy_hops,
            cloudflare_ranges: self.cloudflare_ranges.clone(),
        }
    }
}

pub fn database_url_from_env() -> Result<String, ConfigError> {
    required(&|name: &str| std::env::var(name).ok(), "DATABASE_URL")
}

pub fn file_storage_from_env() -> Result<FileStorageSettings, ConfigError> {
    let lookup = |name: &str| std::env::var(name).ok();
    file_storage(&lookup, environment(&lookup)?)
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

fn milliseconds(
    lookup: &impl Fn(&str) -> Option<String>,
    variable: &'static str,
    default: std::time::Duration,
) -> Result<std::time::Duration, ConfigError> {
    optional(lookup, variable).map_or(Ok(default), |value| {
        value
            .parse::<u64>()
            .ok()
            .filter(|milliseconds| (1..=600_000).contains(milliseconds))
            .map(std::time::Duration::from_millis)
            .ok_or_else(|| invalid(variable, "expected milliseconds between 1 and 600000"))
    })
}

fn inventory_batch(
    lookup: &impl Fn(&str) -> Option<String>,
) -> Result<inventory::BatchLimits, ConfigError> {
    let default = inventory::BatchLimits::default();
    let limits = inventory::BatchLimits {
        lock_timeout: milliseconds(
            lookup,
            "INVENTORY_BATCH_LOCK_TIMEOUT_MS",
            default.lock_timeout,
        )?,
        deadline: milliseconds(lookup, "INVENTORY_BATCH_DEADLINE_MS", default.deadline)?,
    };
    if limits.lock_timeout > limits.deadline {
        return Err(invalid(
            "INVENTORY_BATCH_LOCK_TIMEOUT_MS",
            "expected at most INVENTORY_BATCH_DEADLINE_MS",
        ));
    }
    Ok(limits)
}

const MAX_TYPESET_CONCURRENCY: usize = 64;

fn typeset_concurrency(lookup: &impl Fn(&str) -> Option<String>) -> Result<usize, ConfigError> {
    optional(lookup, "TYPESET_CONCURRENCY").map_or(
        Ok(shared_kernel::typeset::DEFAULT_CONCURRENCY),
        |value| {
            value
                .parse::<usize>()
                .ok()
                .filter(|slots| (1..=MAX_TYPESET_CONCURRENCY).contains(slots))
                .ok_or_else(|| {
                    invalid(
                        "TYPESET_CONCURRENCY",
                        "expected a whole number from 1 to 64, such as 2",
                    )
                })
        },
    )
}

fn database_max_connections(lookup: &impl Fn(&str) -> Option<String>) -> Result<u32, ConfigError> {
    optional(lookup, "DATABASE_MAX_CONNECTIONS").map_or(
        Ok(DEFAULT_DATABASE_MAX_CONNECTIONS),
        |value| {
            value
                .parse()
                .ok()
                .filter(|connections| *connections >= MIN_DATABASE_MAX_CONNECTIONS)
                .ok_or_else(|| {
                    invalid(
                        "DATABASE_MAX_CONNECTIONS",
                        "expected at least 10 connections, such as 20: the two dispatchers' LISTEN and the jobs' advisory locks each hold one, and the requests need the rest",
                    )
                })
        },
    )
}

fn trusted_proxy_hops(
    lookup: &impl Fn(&str) -> Option<String>,
    environment: Environment,
) -> Result<usize, ConfigError> {
    match optional(lookup, "TRUSTED_PROXY_HOPS") {
        Some(value) => value.parse().map_err(|_| {
            invalid(
                "TRUSTED_PROXY_HOPS",
                "expected the number of proxies in front of the API, such as 0 or 1",
            )
        }),
        None if environment == Environment::Production => Err(invalid(
            "TRUSTED_PROXY_HOPS",
            "required in production: how many proxies in front of the API append the address they received the request from to X-Forwarded-For (e.g., 1 behind a single reverse proxy, 0 when clients connect straight to the API); it picks the address the API trusts, in both CLIENT_IP_HEADER modes",
        )),
        None => Ok(0),
    }
}

fn cloudflare_ranges(
    lookup: &impl Fn(&str) -> Option<String>,
    environment: Environment,
    client_ip_header: ClientIpHeader,
) -> Result<Vec<IpRange>, ConfigError> {
    let ranges = optional(lookup, "CLOUDFLARE_IP_RANGES")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|range| !range.is_empty())
        .map(cloudflare_range)
        .collect::<Result<Vec<_>, _>>()?;

    if ranges.is_empty()
        && environment == Environment::Production
        && client_ip_header == ClientIpHeader::CfConnectingIp
    {
        return Err(invalid(
            "CLOUDFLARE_IP_RANGES",
            "required in production with CLIENT_IP_HEADER=cf-connecting-ip, with at least one range: Cloudflare's published ranges (https://www.cloudflare.com/ips/), comma-separated, such as 173.245.48.0/20,2400:cb00::/32",
        ));
    }
    Ok(ranges)
}

fn cloudflare_range(range: &str) -> Result<IpRange, ConfigError> {
    let parsed = IpRange::parse(range).ok_or_else(|| {
        invalid(
            "CLOUDFLARE_IP_RANGES",
            format!("{range} is not a range such as 173.245.48.0/20 or 2400:cb00::/32"),
        )
    })?;
    if parsed.prefix == 0 {
        return Err(invalid(
            "CLOUDFLARE_IP_RANGES",
            format!(
                "{range} covers every address, so any client could set its own CF-Connecting-IP: list only Cloudflare's published ranges"
            ),
        ));
    }
    let floor = if parsed.network.is_ipv4() {
        MIN_IPV4_PREFIX
    } else {
        MIN_IPV6_PREFIX
    };
    if parsed.prefix < floor {
        return Err(invalid(
            "CLOUDFLARE_IP_RANGES",
            format!(
                "{range} is wider than /{floor}, so it would trust CF-Connecting-IP from far beyond Cloudflare, whose widest ranges are /13 (IPv4) and /29 (IPv6): list only Cloudflare's published ranges"
            ),
        ));
    }
    Ok(parsed)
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

fn code_secret_rejected() -> ConfigError {
    invalid(
        "AUTH_CODE_SECRET",
        "expected base64 of at least 32 random bytes, such as the output of `openssl rand -base64 48`",
    )
}

fn code_secret_bytes(lookup: &impl Fn(&str) -> Option<String>) -> Result<Vec<u8>, ConfigError> {
    BASE64
        .decode(required(lookup, "AUTH_CODE_SECRET")?)
        .map_err(|_| code_secret_rejected())
}

fn code_secret(bytes: &[u8]) -> Result<auth::CodeSecret, ConfigError> {
    auth::CodeSecret::new(bytes).map_err(|_| code_secret_rejected())
}

const NOT_CHARGED_PREVIEW_LABEL: &[u8] = b"not-charged-preview";

fn sub_key(secret: &[u8], label: &[u8]) -> Option<[u8; 32]> {
    let mut key = [0u8; 32];
    hkdf::Hkdf::<sha2::Sha256>::new(None, secret)
        .expand(label, &mut key)
        .ok()?;
    Some(key)
}

fn not_charged_preview_key(bytes: &[u8]) -> Result<finance::NotChargedPreviewKey, ConfigError> {
    let key = sub_key(bytes, NOT_CHARGED_PREVIEW_LABEL).ok_or_else(code_secret_rejected)?;
    finance::NotChargedPreviewKey::new(&key).map_err(|_| code_secret_rejected())
}

fn messaging(
    lookup: &impl Fn(&str) -> Option<String>,
    environment: Environment,
) -> Result<Messaging, ConfigError> {
    if environment == Environment::Development {
        return Ok(Messaging::Log);
    }

    Ok(Messaging::Providers {
        smtp: notification::SmtpSettings {
            host: required(lookup, "SMTP_HOST")?,
            port: smtp_port(lookup)?,
            username: required(lookup, "SMTP_USERNAME")?,
            password: required(lookup, "SMTP_PASSWORD")?,
            from: required(lookup, "SMTP_FROM")?,
        },
        evolution: notification::EvolutionSettings {
            api_url: evolution_api_url(lookup)?,
            instance: required(lookup, "EVOLUTION_INSTANCE")?,
            instance_token: required(lookup, "EVOLUTION_INSTANCE_TOKEN")?,
        },
    })
}

fn smtp_port(lookup: &impl Fn(&str) -> Option<String>) -> Result<u16, ConfigError> {
    required(lookup, "SMTP_PORT")?
        .parse()
        .ok()
        .filter(|port| *port > 0)
        .ok_or_else(|| invalid("SMTP_PORT", "expected a port such as 465 or 587"))
}

fn assistant(
    lookup: &impl Fn(&str) -> Option<String>,
    environment: Environment,
) -> Result<Option<auth::AssistantSettings>, ConfigError> {
    if ASSISTANT_VARIABLES
        .iter()
        .filter(|variable| **variable != "APP_URL")
        .all(|variable| optional(lookup, variable).is_none())
    {
        return Ok(None);
    }
    let url = |variable: &'static str| {
        let value = required(lookup, variable)?;
        if environment == Environment::Production && !is_https(&value) {
            return Err(invalid(variable, "expected an https:// URL in production"));
        }
        Ok(value)
    };
    let introspection_secret = required(lookup, "MCP_INTROSPECTION_SECRET")?;
    if introspection_secret.len() < MIN_INTROSPECTION_SECRET {
        return Err(invalid(
            "MCP_INTROSPECTION_SECRET",
            "expected at least 32 characters, such as the output of openssl rand -base64 48",
        ));
    }
    Ok(Some(auth::AssistantSettings {
        issuer: url("ASSISTANT_ISSUER_URL")?,
        app_url: url("APP_URL")?,
        resource: reqwest::Url::parse(url("MCP_PUBLIC_URL")?.trim())
            .map_err(|_| invalid("MCP_PUBLIC_URL", "expected a URL"))?
            .as_str()
            .to_string(),
        redirect_uris: optional(lookup, "ASSISTANT_REDIRECT_URIS")
            .as_deref()
            .unwrap_or(DEFAULT_ASSISTANT_REDIRECT_URIS)
            .split(',')
            .map(str::trim)
            .filter(|uri| !uri.is_empty())
            .map(str::to_string)
            .collect(),
        introspection_secret,
        multi_company: multi_company(lookup)?,
    }))
}

fn multi_company(lookup: &impl Fn(&str) -> Option<String>) -> Result<bool, ConfigError> {
    match optional(lookup, "ASSISTANT_MULTI_COMPANY")
        .map(|value| value.to_ascii_lowercase())
        .as_deref()
    {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(_) => Err(invalid("ASSISTANT_MULTI_COMPANY", "expected true or false")),
    }
}

fn is_https(url: &str) -> bool {
    url.get(.."https://".len())
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
}

fn evolution_api_url(lookup: &impl Fn(&str) -> Option<String>) -> Result<String, ConfigError> {
    let api_url = required(lookup, "EVOLUTION_API_URL")?;
    if is_https(&api_url) {
        Ok(api_url)
    } else {
        Err(invalid(
            "EVOLUTION_API_URL",
            "expected an https:// URL in production, so the instance token, the phone numbers, and the codes never travel in clear text",
        ))
    }
}

fn certificate_key(lookup: &impl Fn(&str) -> Option<String>) -> Result<[u8; 32], ConfigError> {
    let rejected = || {
        invalid(
            "CERTIFICATE_KEY",
            "expected base64 of exactly 32 random bytes, such as the output of `openssl rand -base64 32`",
        )
    };
    let bytes = BASE64
        .decode(required(lookup, "CERTIFICATE_KEY")?)
        .map_err(|_| rejected())?;
    <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| rejected())
}

fn file_storage(
    lookup: &impl Fn(&str) -> Option<String>,
    environment: Environment,
) -> Result<FileStorageSettings, ConfigError> {
    if environment == Environment::Development
        && S3_VARIABLES
            .iter()
            .all(|variable| optional(lookup, variable).is_none())
    {
        return Ok(FileStorageSettings::Local);
    }

    Ok(FileStorageSettings::S3(crate::gateways::S3Settings {
        endpoint: s3_endpoint(lookup, environment)?,
        region: required(lookup, "S3_REGION")?,
        bucket: required(lookup, "S3_BUCKET")?,
        access_key_id: required(lookup, "S3_ACCESS_KEY_ID")?,
        secret_access_key: required(lookup, "S3_SECRET_ACCESS_KEY")?,
        server_side_encryption: server_side_encryption(lookup)?,
    }))
}

fn s3_endpoint(
    lookup: &impl Fn(&str) -> Option<String>,
    environment: Environment,
) -> Result<String, ConfigError> {
    let endpoint = required(lookup, "S3_ENDPOINT")?;
    if environment == Environment::Production && !is_https(&endpoint) {
        return Err(invalid(
            "S3_ENDPOINT",
            "expected an https:// URL in production, so the signed requests and the companies' files never travel in clear text",
        ));
    }
    Ok(endpoint)
}

fn scale_app_download_base_url(
    lookup: &impl Fn(&str) -> Option<String>,
    environment: Environment,
) -> Result<Option<String>, ConfigError> {
    const VARIABLE: &str = "SCALE_APP_DOWNLOAD_BASE_URL";
    let Some(value) = optional(lookup, VARIABLE) else {
        return Ok(None);
    };
    let url = reqwest::Url::parse(&value).map_err(|_| {
        invalid(
            VARIABLE,
            "expected the URL of the scale app's releases on the downloads host, such as https://github.com/Lv--Ex/scvc-balanca-releases/releases",
        )
    })?;
    let scheme_allowed = match environment {
        Environment::Production => url.scheme() == "https",
        Environment::Development => matches!(url.scheme(), "https" | "http"),
    };
    if !scheme_allowed {
        return Err(invalid(
            VARIABLE,
            "expected an https:// URL (http:// only in development), so the version and the SHA-256 shown to users come from the downloads host unchanged",
        ));
    }
    let plain = url
        .as_str()
        .strip_suffix('/')
        .filter(|_| url.path() == "/")
        .unwrap_or(url.as_str());
    let safe_path = url.path().bytes().all(|byte| {
        byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'.' | b'_' | b'-' | b'~')
    });
    if plain != value
        || !safe_path
        || url.path().contains("//")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || (url.path().ends_with('/') && url.path() != "/")
    {
        return Err(invalid(
            VARIABLE,
            "expected a plain URL without a user, query, fragment, or trailing slash, with a lowercase host and a path of letters, digits, '.', '_', '-', and '/', such as https://github.com/Lv--Ex/scvc-balanca-releases/releases",
        ));
    }
    Ok(Some(value))
}

fn fiscal_retention_purge_enabled(
    lookup: &impl Fn(&str) -> Option<String>,
) -> Result<bool, ConfigError> {
    match optional(lookup, "FISCAL_RETENTION_PURGE_ENABLED")
        .map(|value| value.to_ascii_lowercase())
        .as_deref()
    {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(_) => Err(invalid(
            "FISCAL_RETENTION_PURGE_ENABLED",
            "expected true or false",
        )),
    }
}

fn cameras_enabled(lookup: &impl Fn(&str) -> Option<String>) -> Result<bool, ConfigError> {
    match optional(lookup, "FEATURE_CAMERAS")
        .map(|value| value.to_ascii_lowercase())
        .as_deref()
    {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(_) => Err(invalid("FEATURE_CAMERAS", "expected true or false")),
    }
}

fn server_side_encryption(lookup: &impl Fn(&str) -> Option<String>) -> Result<bool, ConfigError> {
    match optional(lookup, "S3_SERVER_SIDE_ENCRYPTION")
        .map(|value| value.to_ascii_lowercase())
        .as_deref()
    {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(_) => Err(invalid(
            "S3_SERVER_SIDE_ENCRYPTION",
            "expected true or false",
        )),
    }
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

fn awaiting_alert_mode(
    lookup: &impl Fn(&str) -> Option<String>,
) -> Result<weighing::AwaitingAlertMode, ConfigError> {
    match optional(lookup, "AWAITING_ALERT_MODE")
        .map(|value| value.to_ascii_lowercase())
        .as_deref()
    {
        None | Some("hourly") => Ok(weighing::AwaitingAlertMode::Hourly),
        Some("immediate") => Ok(weighing::AwaitingAlertMode::Immediate),
        Some(_) => Err(invalid(
            "AWAITING_ALERT_MODE",
            "expected hourly or immediate",
        )),
    }
}

fn app_url(
    lookup: &impl Fn(&str) -> Option<String>,
    environment: Environment,
    awaiting_alert_mode: weighing::AwaitingAlertMode,
) -> Result<Option<String>, ConfigError> {
    let Some(value) = optional(lookup, "APP_URL") else {
        return match awaiting_alert_mode {
            weighing::AwaitingAlertMode::Hourly => Ok(None),
            weighing::AwaitingAlertMode::Immediate => Err(ConfigError::Missing("APP_URL")),
        };
    };
    if environment == Environment::Production && !is_https(&value) {
        return Err(invalid("APP_URL", "expected an https:// URL in production"));
    }
    Ok(Some(value.trim().trim_end_matches('/').to_string()))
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
            ("TRUSTED_PROXY_HOPS", "1"),
            ("CLOUDFLARE_IP_RANGES", "173.245.48.0/20, 2400:cb00::/32"),
            (
                "AUTH_CODE_SECRET",
                "YS1kZXZlbG9wbWVudC1zZWNyZXQtb2YtYXQtbGVhc3QtMzItYnl0ZXM=",
            ),
            ("APP_NAME", "Safra"),
            ("SMTP_HOST", "smtp.example.com"),
            ("SMTP_PORT", "587"),
            ("SMTP_USERNAME", "sender"),
            ("SMTP_PASSWORD", "smtp-password"),
            ("SMTP_FROM", "Safra <nao-responda@example.com>"),
            ("EVOLUTION_API_URL", "https://evolution.example.com"),
            ("EVOLUTION_INSTANCE", "safra"),
            ("EVOLUTION_INSTANCE_TOKEN", "instance-token"),
            (
                "CERTIFICATE_KEY",
                "eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHg=",
            ),
            ("S3_ENDPOINT", "https://storage.example.com"),
            ("S3_REGION", "auto"),
            ("S3_BUCKET", "safra-exports"),
            ("S3_ACCESS_KEY_ID", "access-key-id"),
            ("S3_SECRET_ACCESS_KEY", "s3-secret"),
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
    fn trusted_proxy_hops_read_a_count_and_accept_zero() {
        assert_eq!(
            load(variables(&[("TRUSTED_PROXY_HOPS", " 1 ")]))
                .unwrap()
                .trusted_proxy_hops,
            1
        );
        assert_eq!(
            load(variables(&[("TRUSTED_PROXY_HOPS", "0")]))
                .unwrap()
                .trusted_proxy_hops,
            0
        );
    }

    #[test]
    fn production_refuses_to_start_without_trusted_proxy_hops() {
        for set in [
            without("TRUSTED_PROXY_HOPS"),
            variables(&[("TRUSTED_PROXY_HOPS", " ")]),
        ] {
            match load(set) {
                Err(ConfigError::Invalid { variable, reason }) => {
                    assert_eq!(variable, "TRUSTED_PROXY_HOPS");
                    assert!(reason.contains("required in production"), "{reason}");
                }
                _ => panic!("expected TRUSTED_PROXY_HOPS to be required"),
            }
        }
    }

    #[test]
    fn development_defaults_trusted_proxy_hops_to_zero() {
        let mut variables = without("TRUSTED_PROXY_HOPS");
        variables.insert("APP_ENV".to_string(), "development".to_string());

        assert_eq!(load(variables).unwrap().trusted_proxy_hops, 0);
    }

    #[test]
    fn the_client_ip_source_joins_the_header_and_the_hops() {
        assert_eq!(
            load(variables(&[
                ("CLIENT_IP_HEADER", "x-forwarded-for"),
                ("TRUSTED_PROXY_HOPS", "2"),
            ]))
            .unwrap()
            .client_ip(),
            ClientIpSource {
                header: ClientIpHeader::XForwardedFor,
                trusted_proxy_hops: 2,
                cloudflare_ranges: vec![
                    IpRange::parse("173.245.48.0/20").unwrap(),
                    IpRange::parse("2400:cb00::/32").unwrap(),
                ],
            }
        );
    }

    #[test]
    fn production_behind_cloudflare_refuses_to_start_without_its_ranges() {
        let mut set = without("CLOUDFLARE_IP_RANGES");
        set.insert(
            "CLIENT_IP_HEADER".to_string(),
            "cf-connecting-ip".to_string(),
        );

        match load(set) {
            Err(ConfigError::Invalid { variable, reason }) => {
                assert_eq!(variable, "CLOUDFLARE_IP_RANGES");
                assert!(reason.contains("required in production"), "{reason}");
            }
            _ => panic!("expected CLOUDFLARE_IP_RANGES to be required"),
        }
    }

    #[test]
    fn the_ranges_are_optional_without_cloudflare_or_in_development() {
        assert!(
            load(without("CLOUDFLARE_IP_RANGES"))
                .unwrap()
                .cloudflare_ranges
                .is_empty()
        );
        let mut set = without("CLOUDFLARE_IP_RANGES");
        set.insert(
            "CLIENT_IP_HEADER".to_string(),
            "cf-connecting-ip".to_string(),
        );
        set.insert("APP_ENV".to_string(), "development".to_string());
        assert!(load(set).unwrap().cloudflare_ranges.is_empty());
    }

    fn cloudflare_in_production(ranges: &str) -> Result<Config, ConfigError> {
        load(variables(&[
            ("CLIENT_IP_HEADER", "cf-connecting-ip"),
            ("CLOUDFLARE_IP_RANGES", ranges),
        ]))
    }

    #[test]
    fn production_behind_cloudflare_refuses_a_list_without_ranges() {
        for ranges in [",", " , ,", ", "] {
            match cloudflare_in_production(ranges) {
                Err(ConfigError::Invalid { variable, reason }) => {
                    assert_eq!(variable, "CLOUDFLARE_IP_RANGES", "{ranges:?}");
                    assert!(reason.contains("at least one range"), "{reason}");
                }
                _ => panic!("expected {ranges:?} to be refused"),
            }
        }
    }

    #[test]
    fn a_range_that_covers_every_address_is_refused() {
        for ranges in [
            "0.0.0.0/0",
            "::/0",
            "173.245.48.0/20, 0.0.0.0/0",
            "2400:cb00::/32,::/0",
        ] {
            match cloudflare_in_production(ranges) {
                Err(ConfigError::Invalid { variable, reason }) => {
                    assert_eq!(variable, "CLOUDFLARE_IP_RANGES", "{ranges}");
                    assert!(reason.contains("covers every address"), "{reason}");
                }
                _ => panic!("expected {ranges} to be refused"),
            }
        }
        let mut development = variables(&[("CLOUDFLARE_IP_RANGES", "::/0")]);
        development.insert("APP_ENV".to_string(), "development".to_string());
        assert_eq!(
            match load(development) {
                Err(ConfigError::Invalid { variable, .. }) => Some(variable),
                _ => None,
            },
            Some("CLOUDFLARE_IP_RANGES")
        );
    }

    #[test]
    fn a_range_wider_than_slash_8_or_slash_16_is_refused() {
        for (ranges, floor) in [
            ("0.0.0.0/1", "/8"),
            ("128.0.0.0/7", "/8"),
            ("::/1", "/16"),
            ("2400::/15", "/16"),
            ("173.245.48.0/20, 104.0.0.0/2", "/8"),
        ] {
            match cloudflare_in_production(ranges) {
                Err(ConfigError::Invalid { variable, reason }) => {
                    assert_eq!(variable, "CLOUDFLARE_IP_RANGES", "{ranges}");
                    assert!(reason.contains(&format!("wider than {floor}")), "{reason}");
                }
                _ => panic!("expected {ranges} to be refused"),
            }
        }
    }

    #[test]
    fn the_narrowest_accepted_ranges_and_cloudflares_widest_pass() {
        let config =
            cloudflare_in_production("10.0.0.0/8, 2400::/16, 104.16.0.0/13, 2a06:98c0::/29")
                .unwrap();

        assert_eq!(config.cloudflare_ranges.len(), 4);
    }

    #[test]
    fn the_floor_is_exactly_slash_8_for_ipv4_and_slash_16_for_ipv6() {
        for (range, accepted) in [
            ("10.0.0.0/7", false),
            ("10.0.0.0/8", true),
            ("10.0.0.0/9", true),
            ("0.0.0.0/7", false),
            ("0.0.0.0/8", true),
            ("128.0.0.0/7", false),
            ("128.0.0.0/8", true),
            ("2400::/15", false),
            ("2400::/16", true),
            ("2400::/17", true),
            ("2400:cb00::/32", true),
            ("::/15", false),
            ("::/16", true),
            ("8000::/15", false),
            ("173.245.48.0/20", true),
            ("104.16.0.0/13", true),
            ("2a06:98c0::/29", true),
            ("  104.16.0.0/13  ", true),
            ("::ffff:0:0/96", true),
            ("::ffff:0.0.0.0/8", false),
        ] {
            assert_eq!(cloudflare_in_production(range).is_ok(), accepted, "{range}");
        }
    }

    #[test]
    fn a_slash_zero_keeps_its_own_message_and_the_floor_names_the_range_it_refuses() {
        for range in ["0.0.0.0/0", "::/0"] {
            match cloudflare_in_production(range) {
                Err(ConfigError::Invalid { reason, .. }) => {
                    assert!(reason.contains("covers every address"), "{reason}");
                    assert!(!reason.contains("wider than"), "{reason}");
                }
                _ => panic!("expected {range} to be refused"),
            }
        }
        match cloudflare_in_production("173.245.48.0/20, 2400:cb00::/32, 64.0.0.0/2, 104.16.0.0/13")
        {
            Err(ConfigError::Invalid { reason, .. }) => {
                assert!(
                    reason.starts_with("64.0.0.0/2 is wider than /8"),
                    "{reason}"
                );
                assert!(!reason.contains("173.245.48.0"), "{reason}");
            }
            _ => panic!("expected the wide range to be refused"),
        }
    }

    #[test]
    fn the_floor_holds_in_development_and_without_the_cloudflare_header_too() {
        let mut development = variables(&[("CLOUDFLARE_IP_RANGES", "64.0.0.0/2")]);
        development.insert("APP_ENV".to_string(), "development".to_string());
        assert!(load(development).is_err());
        assert!(load(variables(&[("CLOUDFLARE_IP_RANGES", "64.0.0.0/2")])).is_err());
    }

    #[test]
    fn the_cloudflare_list_of_the_example_file_stays_above_the_floor() {
        let widest_v4 = example_value("CLOUDFLARE_IP_RANGES")
            .split(',')
            .filter_map(IpRange::parse)
            .filter(|range| range.network.is_ipv4())
            .map(|range| range.prefix)
            .min()
            .unwrap();
        let widest_v6 = example_value("CLOUDFLARE_IP_RANGES")
            .split(',')
            .filter_map(IpRange::parse)
            .filter(|range| range.network.is_ipv6())
            .map(|range| range.prefix)
            .min()
            .unwrap();

        assert_eq!((widest_v4, widest_v6), (13, 29));
    }

    #[test]
    fn an_empty_list_is_fine_where_the_ranges_are_not_required() {
        assert!(
            load(variables(&[("CLOUDFLARE_IP_RANGES", ",")]))
                .unwrap()
                .cloudflare_ranges
                .is_empty()
        );
    }

    #[test]
    fn rejects_cloudflare_ranges_that_are_not_ranges() {
        for value in [
            "173.245.48.0",
            "173.245.48.0/33",
            "2400:cb00::/129",
            "cloudflare",
            "173.245.48.0/20, 10.0.0.0",
        ] {
            assert_eq!(
                invalid_variable(&[("CLOUDFLARE_IP_RANGES", value)]),
                Some("CLOUDFLARE_IP_RANGES"),
                "{value}"
            );
        }
    }

    #[test]
    fn a_range_holds_the_addresses_of_its_prefix_only() {
        let v4 = IpRange::parse("173.245.48.0/20").unwrap();
        let v6 = IpRange::parse("2400:cb00::/32").unwrap();

        assert!(v4.contains("173.245.48.1".parse().unwrap()));
        assert!(v4.contains("173.245.63.255".parse().unwrap()));
        assert!(v4.contains("::ffff:173.245.50.9".parse().unwrap()));
        assert!(!v4.contains("173.245.64.0".parse().unwrap()));
        assert!(!v4.contains("2400:cb00::1".parse().unwrap()));
        assert!(v6.contains("2400:cb00:1234::1".parse().unwrap()));
        assert!(!v6.contains("2400:cb01::1".parse().unwrap()));
        assert!(
            IpRange::parse("0.0.0.0/0")
                .unwrap()
                .contains("203.0.113.7".parse().unwrap())
        );
        assert!(
            IpRange::parse("203.0.113.7/32")
                .unwrap()
                .contains("203.0.113.7".parse().unwrap())
        );
    }

    #[test]
    fn rejects_trusted_proxy_hops_that_are_not_a_count() {
        for value in ["-1", "one", "1.5"] {
            assert_eq!(
                invalid_variable(&[("TRUSTED_PROXY_HOPS", value)]),
                Some("TRUSTED_PROXY_HOPS"),
                "{value}"
            );
        }
    }

    #[test]
    fn database_max_connections_default_to_twenty_and_read_a_count() {
        assert_eq!(load(variables(&[])).unwrap().database_max_connections, 20);
        assert_eq!(
            load(variables(&[("DATABASE_MAX_CONNECTIONS", "40")]))
                .unwrap()
                .database_max_connections,
            40
        );
    }

    #[test]
    fn rejects_database_max_connections_below_ten() {
        assert_eq!(
            load(variables(&[("DATABASE_MAX_CONNECTIONS", "10")]))
                .unwrap()
                .database_max_connections,
            10
        );
        for value in ["9", "1", "0", "-5", "many"] {
            assert_eq!(
                invalid_variable(&[("DATABASE_MAX_CONNECTIONS", value)]),
                Some("DATABASE_MAX_CONNECTIONS"),
                "{value}"
            );
        }
    }

    #[test]
    fn typeset_concurrency_defaults_to_the_kernel_default_and_reads_a_count() {
        assert_eq!(
            load(variables(&[])).unwrap().typeset_concurrency,
            shared_kernel::typeset::DEFAULT_CONCURRENCY
        );
        assert_eq!(
            load(variables(&[("TYPESET_CONCURRENCY", "4")]))
                .unwrap()
                .typeset_concurrency,
            4
        );
        assert_eq!(
            load(variables(&[("TYPESET_CONCURRENCY", "64")]))
                .unwrap()
                .typeset_concurrency,
            64
        );
    }

    #[test]
    fn rejects_a_typeset_concurrency_that_is_not_a_positive_whole_number() {
        for value in ["0", "65", "-1", "two", "1.5"] {
            assert_eq!(
                invalid_variable(&[("TYPESET_CONCURRENCY", value)]),
                Some("TYPESET_CONCURRENCY"),
                "{value}"
            );
        }
    }

    #[test]
    fn typeset_concurrency_ignores_blanks_and_rejects_an_overflowing_number() {
        for blank in ["", "   "] {
            assert_eq!(
                load(variables(&[("TYPESET_CONCURRENCY", blank)]))
                    .unwrap()
                    .typeset_concurrency,
                shared_kernel::typeset::DEFAULT_CONCURRENCY,
                "{blank:?}"
            );
        }
        assert_eq!(
            load(variables(&[("TYPESET_CONCURRENCY", " 3 ")]))
                .unwrap()
                .typeset_concurrency,
            3
        );
        assert_eq!(
            invalid_variable(&[("TYPESET_CONCURRENCY", "99999999999999999999999")]),
            Some("TYPESET_CONCURRENCY")
        );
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
            "APP_NAME",
            "SMTP_HOST",
            "SMTP_PORT",
            "SMTP_USERNAME",
            "SMTP_PASSWORD",
            "SMTP_FROM",
            "EVOLUTION_API_URL",
            "EVOLUTION_INSTANCE",
            "EVOLUTION_INSTANCE_TOKEN",
            "CERTIFICATE_KEY",
            "S3_ENDPOINT",
            "S3_REGION",
            "S3_BUCKET",
            "S3_ACCESS_KEY_ID",
            "S3_SECRET_ACCESS_KEY",
        ] {
            assert_eq!(load(without(name)).err(), Some(ConfigError::Missing(name)));
        }
    }

    #[test]
    fn reads_the_certificate_key() {
        assert_eq!(load(variables(&[])).unwrap().certificate_key, [b'x'; 32]);
    }

    #[test]
    fn a_half_filled_technical_supplier_never_stops_the_startup() {
        let config = load(variables(&[
            ("NFE_SUPPLIER_CNPJ", "11222333000182"),
            ("NFE_CSRT_PR_PRODUCTION_CODE", "curto"),
        ]))
        .unwrap();

        assert!(
            config
                .technical_supplier
                .group_for("PR", fiscal::NfeEnvironment::Production)
                .is_err()
        );
    }

    #[test]
    fn the_certificate_key_is_base64_of_exactly_32_bytes() {
        for value in [
            "eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eA==",
            "eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4",
            "not base64!",
        ] {
            assert_eq!(
                invalid_variable(&[("CERTIFICATE_KEY", value)]),
                Some("CERTIFICATE_KEY"),
                "{value}"
            );
        }
        assert!(
            load(variables(&[(
                "CERTIFICATE_KEY",
                "eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHg"
            )]))
            .is_ok()
        );
    }

    #[test]
    fn the_certificate_key_is_required_in_development_too() {
        let mut variables = variables(&[("APP_ENV", "development")]);
        variables.remove("CERTIFICATE_KEY");

        assert_eq!(
            load(variables).err(),
            Some(ConfigError::Missing("CERTIFICATE_KEY"))
        );
    }

    #[test]
    fn the_certificate_key_error_says_how_to_make_one_without_showing_it() {
        let error = load(variables(&[("CERTIFICATE_KEY", "c2VjcmV0LWtleQ==")]))
            .err()
            .unwrap()
            .to_string();

        assert!(error.contains("CERTIFICATE_KEY"));
        assert!(error.contains("32"));
        assert!(!error.contains("c2VjcmV0LWtleQ=="));
    }

    #[test]
    fn reads_the_file_storage_in_production_without_encryption_by_default() {
        match load(variables(&[])).unwrap().file_storage {
            FileStorageSettings::S3(settings) => {
                assert_eq!(settings.endpoint, "https://storage.example.com");
                assert_eq!(settings.region, "auto");
                assert_eq!(settings.bucket, "safra-exports");
                assert_eq!(settings.access_key_id, "access-key-id");
                assert_eq!(settings.secret_access_key, "s3-secret");
                assert!(!settings.server_side_encryption);
            }
            FileStorageSettings::Local => panic!("expected S3 in production"),
        }
    }

    fn server_side_encryption_of(value: &str) -> Option<bool> {
        match load(variables(&[("S3_SERVER_SIDE_ENCRYPTION", value)]))
            .ok()?
            .file_storage
        {
            FileStorageSettings::S3(settings) => Some(settings.server_side_encryption),
            FileStorageSettings::Local => None,
        }
    }

    #[test]
    fn the_fiscal_retention_purge_is_off_unless_set_to_true() {
        let enabled = |value: &str| {
            load(variables(&[("FISCAL_RETENTION_PURGE_ENABLED", value)]))
                .map(|config| config.fiscal_retention_purge_enabled)
        };

        assert!(!load(variables(&[])).unwrap().fiscal_retention_purge_enabled);
        assert_eq!(enabled("true").ok(), Some(true));
        assert_eq!(enabled(" TRUE ").ok(), Some(true));
        assert_eq!(enabled("false").ok(), Some(false));
        assert!(enabled("yes").is_err());
    }

    const MEDIA: [(&str, &str); 8] = [
        ("MEDIA_INTERNAL_BIND_ADDRESS", "172.31.255.2:8082"),
        (
            "MEDIA_AUTH_SECRET",
            "3f9a1c7e5b2d8046af13c9e7d5b20864e1f7a3c9b5d20e86f4a1c7e3b9d50827",
        ),
        (
            "MEDIA_REMUX_SECRET",
            "8c2e4a6f0b1d3957ce8a2f4b6d0193e57a9c1e3f5b7d2048c6e0a2f4b8d1936e",
        ),
        (
            "MEDIA_VIEWER_TOKEN_SECRET",
            "d71b3f5a9e2c4086b1d73f5e9a0c2468fb3d5179e1a3c50d7f9b2e4a6c8013f5",
        ),
        ("MEDIA_PUBLIC_URL", "https://media.example.com"),
        ("MEDIA_RTMP_URL", "rtmp://media.example.com:1935"),
        ("MEDIA_API_URL", "http://100.101.102.103:9997"),
        ("MEDIA_PROXY_URL", "http://tailscale:1055"),
    ];

    fn with_media(overrides: &[(&str, &str)]) -> HashMap<String, String> {
        let mut variables = variables(&MEDIA);
        for (name, value) in overrides {
            variables.insert(name.to_string(), value.to_string());
        }
        variables
    }

    #[test]
    fn the_cameras_flag_is_off_unless_set_to_true() {
        let enabled = |value: &str| {
            load(variables(&[("FEATURE_CAMERAS", value)])).map(|config| config.cameras_enabled)
        };

        assert!(!load(variables(&[])).unwrap().cameras_enabled);
        assert_eq!(enabled("true").ok(), Some(true));
        assert_eq!(enabled(" TRUE ").ok(), Some(true));
        assert_eq!(enabled("false").ok(), Some(false));
        assert_eq!(enabled("").ok(), Some(false));
        assert_eq!(
            invalid_variable(&[("FEATURE_CAMERAS", "yes")]),
            Some("FEATURE_CAMERAS")
        );
    }

    #[test]
    fn the_api_starts_without_media_settings_while_the_cameras_flag_is_off() {
        let config = load(variables(&[])).unwrap();

        assert!(!config.cameras_enabled);
        assert!(config.media.is_none());
        assert!(config.cameras().is_none());
    }

    #[test]
    fn the_media_settings_are_ignored_while_the_cameras_flag_is_off() {
        for variables in [
            with_media(&[]),
            with_media(&[("FEATURE_CAMERAS", "false")]),
            with_media(&[("MEDIA_AUTH_SECRET", "short")]),
            variables(&[("MEDIA_PUBLIC_URL", "https://media.example.com")]),
        ] {
            let config = load(variables).unwrap();
            assert!(config.media.is_none());
            assert!(config.cameras().is_none());
        }
    }

    #[test]
    fn the_media_settings_are_read_and_checked_while_the_cameras_flag_is_on() {
        let config = load(with_media(&[("FEATURE_CAMERAS", "true")])).unwrap();
        assert!(config.cameras().is_some());

        assert_eq!(
            load(variables(&[
                ("FEATURE_CAMERAS", "true"),
                ("MEDIA_PUBLIC_URL", "https://media.example.com"),
            ]))
            .err(),
            Some(ConfigError::Missing("MEDIA_AUTH_SECRET"))
        );
        assert!(matches!(
            load(with_media(&[
                ("FEATURE_CAMERAS", "true"),
                ("MEDIA_AUTH_SECRET", "short"),
            ])),
            Err(ConfigError::Invalid {
                variable: "MEDIA_AUTH_SECRET",
                ..
            })
        ));
    }

    #[test]
    fn the_cameras_stay_off_with_the_flag_on_and_no_media_settings() {
        let config = load(variables(&[("FEATURE_CAMERAS", "true")])).unwrap();

        assert!(config.cameras_enabled);
        assert!(config.cameras().is_none());
    }

    #[test]
    fn server_side_encryption_takes_true_or_false() {
        assert_eq!(server_side_encryption_of("true"), Some(true));
        assert_eq!(server_side_encryption_of(" TRUE "), Some(true));
        assert_eq!(server_side_encryption_of("false"), Some(false));
        assert_eq!(server_side_encryption_of(""), Some(false));
        assert_eq!(
            invalid_variable(&[("S3_SERVER_SIDE_ENCRYPTION", "yes")]),
            Some("S3_SERVER_SIDE_ENCRYPTION")
        );
    }

    #[test]
    fn production_rejects_an_s3_endpoint_that_is_not_https_without_showing_it() {
        for value in ["http://storage.example.com", "storage.example.com"] {
            assert_eq!(
                invalid_variable(&[("S3_ENDPOINT", value)]),
                Some("S3_ENDPOINT"),
                "{value}"
            );
        }
        let error = load(variables(&[("S3_ENDPOINT", "http://internal-minio:9000")]))
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("https://"));
        assert!(!error.contains("internal-minio"));
        assert!(!error.contains("s3-secret"));
    }

    #[test]
    fn development_without_s3_keeps_the_exports_in_local_storage() {
        let mut variables = variables(&[("APP_ENV", "development")]);
        for name in S3_VARIABLES {
            variables.remove(name);
        }

        assert!(matches!(
            load(variables).unwrap().file_storage,
            FileStorageSettings::Local
        ));
    }

    #[test]
    fn development_with_s3_uses_it_and_accepts_http() {
        match load(variables(&[
            ("APP_ENV", "development"),
            ("S3_ENDPOINT", "http://localhost:9000"),
        ]))
        .unwrap()
        .file_storage
        {
            FileStorageSettings::S3(settings) => {
                assert_eq!(settings.endpoint, "http://localhost:9000")
            }
            FileStorageSettings::Local => panic!("expected S3 when it is configured"),
        }
    }

    #[test]
    fn development_with_only_part_of_s3_stops_the_startup() {
        let mut variables = variables(&[("APP_ENV", "development")]);
        variables.remove("S3_BUCKET");

        assert_eq!(
            load(variables).err(),
            Some(ConfigError::Missing("S3_BUCKET"))
        );
    }

    #[test]
    fn reads_the_app_name_and_the_providers_in_production() {
        let config = load(variables(&[])).unwrap();

        assert_eq!(config.notification.app_name, "Safra");
        match config.messaging {
            Messaging::Providers { smtp, evolution } => {
                assert_eq!(smtp.host, "smtp.example.com");
                assert_eq!(smtp.port, 587);
                assert_eq!(smtp.username, "sender");
                assert_eq!(smtp.password, "smtp-password");
                assert_eq!(smtp.from, "Safra <nao-responda@example.com>");
                assert_eq!(evolution.api_url, "https://evolution.example.com");
                assert_eq!(evolution.instance, "safra");
                assert_eq!(evolution.instance_token, "instance-token");
            }
            Messaging::Log => panic!("expected the providers in production"),
        }
    }

    #[test]
    fn messages_go_to_the_log_in_development_without_the_provider_variables() {
        let mut variables = variables(&[("APP_ENV", "development")]);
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
            variables.remove(name);
        }

        assert!(matches!(load(variables).unwrap().messaging, Messaging::Log));
    }

    #[test]
    fn the_app_name_is_required_in_development_too() {
        let mut variables = variables(&[("APP_ENV", "development")]);
        variables.remove("APP_NAME");

        assert_eq!(
            load(variables).err(),
            Some(ConfigError::Missing("APP_NAME"))
        );
    }

    #[test]
    fn rejects_an_smtp_port_that_is_not_a_port() {
        for value in ["smtp", "0", "70000", "-1"] {
            assert_eq!(
                invalid_variable(&[("SMTP_PORT", value)]),
                Some("SMTP_PORT"),
                "{value}"
            );
        }
    }

    #[test]
    fn the_error_of_an_invalid_smtp_port_does_not_show_the_password() {
        let error = load(variables(&[("SMTP_PORT", "smtp")])).err().unwrap();

        assert!(!error.to_string().contains("smtp-password"));
    }

    #[test]
    fn production_rejects_an_evolution_api_url_that_is_not_https() {
        for value in [
            "http://evolution.example.com",
            "evolution.example.com",
            "ftp://evolution.example.com",
            "https:/evolution.example.com",
        ] {
            assert_eq!(
                invalid_variable(&[("EVOLUTION_API_URL", value)]),
                Some("EVOLUTION_API_URL"),
                "{value}"
            );
        }
    }

    #[test]
    fn production_accepts_an_https_evolution_api_url_in_any_case() {
        assert!(
            load(variables(&[(
                "EVOLUTION_API_URL",
                "HTTPS://Evolution.example.com"
            )]))
            .is_ok()
        );
    }

    #[test]
    fn production_accepts_an_https_evolution_api_url_with_surrounding_spaces() {
        assert!(
            load(variables(&[(
                "EVOLUTION_API_URL",
                "  https://evolution.example.com  "
            )]))
            .is_ok()
        );
    }

    #[test]
    fn the_https_error_says_why_without_showing_the_url_or_the_token() {
        let error = load(variables(&[(
            "EVOLUTION_API_URL",
            "http://internal-evolution:8080",
        )]))
        .err()
        .unwrap()
        .to_string();

        assert!(error.contains("EVOLUTION_API_URL"));
        assert!(error.contains("https://"));
        assert!(!error.contains("internal-evolution"));
        assert!(!error.contains("instance-token"));
    }

    #[test]
    fn development_does_not_read_the_evolution_api_url() {
        assert!(matches!(
            load(variables(&[
                ("APP_ENV", "development"),
                ("EVOLUTION_API_URL", "http://localhost:8081"),
            ]))
            .unwrap()
            .messaging,
            Messaging::Log
        ));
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
    fn the_stock_batch_limits_default_to_three_and_ten_seconds_and_read_milliseconds() {
        let limits = load(variables(&[])).unwrap().inventory_batch;
        assert_eq!(limits, inventory::BatchLimits::default());
        assert_eq!(limits.lock_timeout, std::time::Duration::from_secs(3));
        assert_eq!(limits.deadline, std::time::Duration::from_secs(10));

        let set = load(variables(&[
            ("INVENTORY_BATCH_LOCK_TIMEOUT_MS", "500"),
            ("INVENTORY_BATCH_DEADLINE_MS", "2000"),
        ]))
        .unwrap()
        .inventory_batch;
        assert_eq!(set.lock_timeout, std::time::Duration::from_millis(500));
        assert_eq!(set.deadline, std::time::Duration::from_millis(2000));

        for (variable, value) in [
            ("INVENTORY_BATCH_LOCK_TIMEOUT_MS", "0"),
            ("INVENTORY_BATCH_LOCK_TIMEOUT_MS", "3s"),
            ("INVENTORY_BATCH_DEADLINE_MS", "600001"),
            ("INVENTORY_BATCH_LOCK_TIMEOUT_MS", "20000"),
        ] {
            assert_eq!(
                invalid_variable(&[(variable, value)]),
                Some(variable),
                "{variable}={value}"
            );
        }
    }

    #[test]
    fn the_scale_app_download_address_is_optional() {
        assert_eq!(
            load(variables(&[])).unwrap().scale_app_download_base_url,
            None
        );
        assert_eq!(
            load(variables(&[("SCALE_APP_DOWNLOAD_BASE_URL", "  ")]))
                .unwrap()
                .scale_app_download_base_url,
            None
        );
    }

    #[test]
    fn reads_a_plain_https_scale_app_download_address() {
        for value in [
            "https://downloads.example.com/scale-app",
            "https://downloads.example.com",
            "https://downloads.example.com:8443/scvc/scale-app",
        ] {
            assert_eq!(
                load(variables(&[("SCALE_APP_DOWNLOAD_BASE_URL", value)]))
                    .unwrap()
                    .scale_app_download_base_url
                    .as_deref(),
                Some(value)
            );
        }
        assert_eq!(
            load(variables(&[(
                "SCALE_APP_DOWNLOAD_BASE_URL",
                " https://downloads.example.com/scale-app "
            )]))
            .unwrap()
            .scale_app_download_base_url
            .as_deref(),
            Some("https://downloads.example.com/scale-app")
        );
    }

    #[test]
    fn an_invalid_scale_app_download_address_stops_the_startup() {
        for value in [
            "downloads.example.com/scale-app",
            "http://downloads.example.com/scale-app",
            "ftp://downloads.example.com/scale-app",
            "file:///srv/scale-app",
            "https://downloads.example.com/scale-app/",
            "https://downloads.example.com/",
            "https://downloads.example.com/scale-app?token=1",
            "https://downloads.example.com/scale-app?",
            "https://downloads.example.com/scale-app#latest",
            "https://user:secret@downloads.example.com/scale-app",
            "https://user@downloads.example.com/scale-app",
            "https://Downloads.Example.com/scale-app",
            "https://downloads.example.com:443/scale-app",
            "https://downloads.example.com/a/../scale-app",
            "https://downloads.example.com/scale%20app",
            "https://downloads.example.com/scale app",
            "https://downloads.example.com//scale-app",
        ] {
            assert_eq!(
                invalid_variable(&[("SCALE_APP_DOWNLOAD_BASE_URL", value)]),
                Some("SCALE_APP_DOWNLOAD_BASE_URL"),
                "{value}"
            );
        }
        let error = load(variables(&[(
            "SCALE_APP_DOWNLOAD_BASE_URL",
            "https://user:secret@downloads.example.com/scale-app",
        )]))
        .err()
        .unwrap()
        .to_string();
        assert!(error.starts_with("invalid environment variable SCALE_APP_DOWNLOAD_BASE_URL"));
        assert!(!error.contains("secret"));
    }

    #[test]
    fn development_accepts_an_http_scale_app_download_address() {
        assert_eq!(
            load(variables(&[
                ("APP_ENV", "development"),
                (
                    "SCALE_APP_DOWNLOAD_BASE_URL",
                    "http://localhost:9000/scale-app"
                ),
            ]))
            .unwrap()
            .scale_app_download_base_url
            .as_deref(),
            Some("http://localhost:9000/scale-app")
        );
        assert_eq!(
            invalid_variable(&[
                ("APP_ENV", "development"),
                ("SCALE_APP_DOWNLOAD_BASE_URL", "ftp://localhost/scale-app"),
            ]),
            Some("SCALE_APP_DOWNLOAD_BASE_URL")
        );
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
    fn a_sub_key_is_hkdf_sha256_of_the_secret() {
        let key = sub_key(&[0x0b; 22], b"").unwrap();

        assert_eq!(
            key.iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>(),
            "8da4e775a563c18f715f802a063c5a31b8a11f5c5ee1879ec3454e5f3c738d2d"
        );
    }

    #[test]
    fn the_not_charged_preview_key_is_a_sub_key_of_the_code_secret_never_the_secret_itself() {
        let secret = [7u8; 48];
        let key = sub_key(&secret, NOT_CHARGED_PREVIEW_LABEL).unwrap();

        assert_ne!(key[..], secret[..32]);
        assert_ne!(key, sub_key(&secret, b"other-label").unwrap());
        assert_eq!(key, sub_key(&secret, NOT_CHARGED_PREVIEW_LABEL).unwrap());
    }

    #[test]
    fn errors_name_the_variable_without_its_value() {
        let error = load(variables(&[("BIND_ADDRESS", "secret-value")]))
            .err()
            .unwrap();

        assert!(error.to_string().contains("BIND_ADDRESS"));
        assert!(!error.to_string().contains("secret-value"));
    }

    const ENV_EXAMPLE: &str = include_str!("../../.env.example");
    const APP_DOC: &str = include_str!("../CLAUDE.md");

    fn example_value(variable: &str) -> &'static str {
        ENV_EXAMPLE
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{variable}=")))
            .unwrap_or_else(|| panic!("{variable} is not in .env.example"))
    }

    #[test]
    fn the_cloudflare_ranges_in_the_example_file_are_all_ranges() {
        let ranges: Vec<_> = example_value("CLOUDFLARE_IP_RANGES").split(',').collect();

        assert!(ranges.len() >= 20, "{ranges:?}");
        for range in ranges {
            assert!(IpRange::parse(range).is_some(), "{range}");
        }
        let mut set = variables(&[(
            "CLOUDFLARE_IP_RANGES",
            example_value("CLOUDFLARE_IP_RANGES"),
        )]);
        set.insert(
            "CLIENT_IP_HEADER".to_string(),
            "cf-connecting-ip".to_string(),
        );
        assert!(load(set).is_ok());
    }

    #[test]
    fn the_cloudflare_ranges_in_the_example_file_hold_cloudflare_and_not_the_neighbors() {
        let ranges: Vec<IpRange> = example_value("CLOUDFLARE_IP_RANGES")
            .split(',')
            .filter_map(IpRange::parse)
            .collect();
        let holds = |address: &str| {
            ranges
                .iter()
                .any(|range| range.contains(address.parse().unwrap()))
        };

        assert!(holds("173.245.48.1"));
        assert!(holds("104.16.0.1"));
        assert!(holds("172.67.1.1"));
        assert!(holds("2606:4700::1"));
        assert!(!holds("203.0.113.7"));
        assert!(!holds("10.0.0.2"));
        assert!(!holds("127.0.0.1"));
        assert!(!holds("192.168.0.1"));
        assert!(!holds("2001:db8::1"));
        assert!(!holds("::1"));
    }

    #[test]
    fn every_variable_of_the_example_file_is_documented_with_the_app() {
        let variables: Vec<&str> = ENV_EXAMPLE
            .lines()
            .filter(|line| !line.starts_with('#') && line.contains('='))
            .filter_map(|line| line.split('=').next())
            .collect();

        assert!(variables.len() >= 25, "{variables:?}");
        for variable in variables {
            assert!(
                APP_DOC.contains(&format!("`{variable}`")),
                "{variable} is not in app/CLAUDE.md"
            );
        }
    }

    #[test]
    fn the_example_file_holds_no_value_for_a_secret() {
        for variable in [
            "DATABASE_URL",
            "AUTH_CODE_SECRET",
            "SMTP_PASSWORD",
            "EVOLUTION_INSTANCE_TOKEN",
            "CERTIFICATE_KEY",
            "S3_ACCESS_KEY_ID",
            "S3_SECRET_ACCESS_KEY",
        ] {
            assert_eq!(example_value(variable), "", "{variable}");
        }
    }

    #[test]
    fn malformed_ranges_are_refused() {
        assert!(IpRange::parse("173.245.48.0/").is_none());
        assert!(IpRange::parse("/20").is_none());
        assert!(IpRange::parse("173.245.48.0/-1").is_none());
        assert!(IpRange::parse("173.245.48.0/20/20").is_none());
        assert!(IpRange::parse("").is_none());
    }

    const SECRET: &str = "an-introspection-secret-of-at-least-32-chars";

    fn assistant_variables(overrides: &[(&str, &str)]) -> HashMap<String, String> {
        let mut all = vec![
            ("ASSISTANT_ISSUER_URL", "https://api.example.com"),
            ("APP_URL", "https://app.example.com"),
            ("MCP_PUBLIC_URL", "https://mcp.example.com/mcp"),
            ("MCP_INTROSPECTION_SECRET", SECRET),
        ];
        all.extend_from_slice(overrides);
        variables(&all)
    }

    #[test]
    fn the_assistant_is_off_without_its_variables() {
        assert!(load(variables(&[])).unwrap().assistant.is_none());
    }

    #[test]
    fn reads_the_assistant_with_claude_redirects_by_default() {
        let assistant = load(assistant_variables(&[])).unwrap().assistant.unwrap();

        assert_eq!(assistant.issuer, "https://api.example.com");
        assert_eq!(assistant.app_url, "https://app.example.com");
        assert_eq!(assistant.resource, "https://mcp.example.com/mcp");
        assert_eq!(assistant.introspection_secret, SECRET);
        assert_eq!(
            assistant.redirect_uris,
            [
                "https://claude.ai/api/mcp/auth_callback",
                "http://localhost/callback",
                "http://127.0.0.1/callback",
            ]
        );
        let custom = load(assistant_variables(&[(
            "ASSISTANT_REDIRECT_URIS",
            " https://claude.ai/api/mcp/auth_callback , ",
        )]))
        .unwrap()
        .assistant
        .unwrap();
        assert_eq!(
            custom.redirect_uris,
            ["https://claude.ai/api/mcp/auth_callback"]
        );
    }

    #[test]
    fn several_companies_per_connection_are_off_unless_turned_on() {
        let multi_company = |value: Option<&str>| {
            let overrides: Vec<(&str, &str)> = value
                .map(|value| vec![("ASSISTANT_MULTI_COMPANY", value)])
                .unwrap_or_default();
            load(assistant_variables(&overrides))
                .map(|config| config.assistant.unwrap().multi_company)
        };

        assert_eq!(multi_company(None).ok(), Some(false));
        assert_eq!(multi_company(Some("false")).ok(), Some(false));
        assert_eq!(multi_company(Some(" TRUE ")).ok(), Some(true));
        for value in ["yes", "1"] {
            assert!(multi_company(Some(value)).is_err(), "{value}");
        }
    }

    #[test]
    fn the_mcp_url_is_normalized_as_the_mcp_server_does() {
        let resource = |value| {
            load(assistant_variables(&[("MCP_PUBLIC_URL", value)]))
                .unwrap()
                .assistant
                .unwrap()
                .resource
        };

        assert_eq!(
            resource(" https://MCP.Example.com/mcp "),
            "https://mcp.example.com/mcp"
        );
        assert_eq!(
            resource("https://mcp.example.com"),
            "https://mcp.example.com/"
        );
    }

    #[test]
    fn the_awaiting_alerts_are_hourly_by_default_and_need_no_app_url() {
        let config = load(variables(&[])).unwrap();

        assert_eq!(
            config.awaiting_alert_mode,
            weighing::AwaitingAlertMode::Hourly
        );
        assert_eq!(config.notification.app_url, None);
        assert_eq!(
            load(variables(&[("AWAITING_ALERT_MODE", "hourly")]))
                .unwrap()
                .awaiting_alert_mode,
            weighing::AwaitingAlertMode::Hourly
        );
    }

    #[test]
    fn the_immediate_awaiting_alerts_need_the_app_url() {
        let config = load(variables(&[
            ("AWAITING_ALERT_MODE", "Immediate"),
            ("APP_URL", " https://app.example.com/ "),
        ]))
        .unwrap();

        assert_eq!(
            config.awaiting_alert_mode,
            weighing::AwaitingAlertMode::Immediate
        );
        assert_eq!(
            config.notification.app_url.as_deref(),
            Some("https://app.example.com")
        );
        assert_eq!(
            load(variables(&[("AWAITING_ALERT_MODE", "immediate")])).err(),
            Some(ConfigError::Missing("APP_URL"))
        );
    }

    #[test]
    fn an_unknown_awaiting_alert_mode_stops_the_startup() {
        assert!(matches!(
            load(variables(&[("AWAITING_ALERT_MODE", "daily")])).err(),
            Some(ConfigError::Invalid {
                variable: "AWAITING_ALERT_MODE",
                ..
            })
        ));
    }

    #[test]
    fn the_app_url_must_be_https_in_production() {
        assert!(matches!(
            load(variables(&[
                ("AWAITING_ALERT_MODE", "immediate"),
                ("APP_URL", "http://app.example.com"),
            ]))
            .err(),
            Some(ConfigError::Invalid {
                variable: "APP_URL",
                ..
            })
        ));
    }

    #[test]
    fn the_app_url_alone_does_not_turn_the_assistant_on() {
        let config = load(variables(&[
            ("AWAITING_ALERT_MODE", "immediate"),
            ("APP_URL", "https://app.example.com"),
        ]))
        .unwrap();

        assert!(config.assistant.is_none());
        assert_eq!(
            config.notification.app_url.as_deref(),
            Some("https://app.example.com")
        );
    }

    #[test]
    fn the_assistant_hands_its_app_url_to_the_notifications() {
        assert_eq!(
            load(assistant_variables(&[]))
                .unwrap()
                .notification
                .app_url
                .as_deref(),
            Some("https://app.example.com")
        );
    }

    #[test]
    fn a_partial_assistant_stops_the_startup() {
        let mut variables = assistant_variables(&[]);
        variables.remove("APP_URL");

        assert_eq!(load(variables).err(), Some(ConfigError::Missing("APP_URL")));
    }

    #[test]
    fn the_assistant_needs_a_long_secret_and_https_in_production() {
        assert_eq!(
            match load(assistant_variables(&[(
                "MCP_INTROSPECTION_SECRET",
                "short"
            )])) {
                Err(ConfigError::Invalid { variable, .. }) => Some(variable),
                _ => None,
            },
            Some("MCP_INTROSPECTION_SECRET")
        );
        assert_eq!(
            match load(assistant_variables(&[(
                "MCP_PUBLIC_URL",
                "http://mcp.example.com/mcp"
            )])) {
                Err(ConfigError::Invalid { variable, .. }) => Some(variable),
                _ => None,
            },
            Some("MCP_PUBLIC_URL")
        );
    }
}
