mod cached_scale_program;
mod local_file_storage;
mod media_alert;
mod s3_file_storage;
mod scale_program_host;
#[cfg(test)]
mod scratch_storage;
pub mod staged_uploads;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::BoxError;
use crate::adapters::time_clock_limits::TimeClockLimits;
use crate::config::{Config, Environment, FileStorageSettings, MediaConfig};

pub use cached_scale_program::CachedScaleProgramSource;
pub use local_file_storage::LocalFileStorage;
pub use media_alert::MediaAlert;
pub use s3_file_storage::{S3FileStorage, S3Settings};
pub use scale_program_host::{HttpScaleProgramHost, UnconfiguredScaleProgramHost};
#[cfg(test)]
pub use scratch_storage::ScratchStorage;

#[derive(Clone)]
pub struct Gateways {
    pub file_storage: Arc<dyn shared_kernel::storage::FileStorage>,
    pub fiscal: Option<fiscal::FiscalGateways>,
    pub client_metadata: Arc<dyn auth::ClientMetadataGateway>,
    pub scale_program: Arc<dyn weighing::ScaleProgramSource>,
    pub media_server: Option<Arc<dyn monitoring::MediaServer>>,
    pub typesetter: shared_kernel::typeset::Typesetter,
    pub time_clock_limits: Arc<TimeClockLimits>,
}

impl Gateways {
    pub fn build(config: &Config) -> Result<Self, BoxError> {
        Ok(Self {
            file_storage: file_storage(&config.file_storage)?,
            fiscal: fiscal_gateways(
                config.environment,
                fiscal::FiscalGateways::new(
                    config.certificate_key,
                    config.technical_supplier.clone(),
                ),
            )?,
            client_metadata: Arc::new(
                auth::HttpClientMetadataGateway::new()
                    .map_err(|error| crate::gateway_setup("ASSISTANT_*", &error))?,
            ),
            scale_program: scale_program(config.scale_app_download_base_url.as_deref())?,
            media_server: config.cameras().map(media_server).transpose()?,
            typesetter: typesetter(config.typeset_concurrency)?,
            time_clock_limits: Arc::new(TimeClockLimits::new()),
        })
    }
}

fn typesetter(concurrency: usize) -> Result<shared_kernel::typeset::Typesetter, BoxError> {
    shared_kernel::typeset::Typesetter::new(concurrency).map_err(|error| {
        format!("the document renderer could not start (TYPESET_CONCURRENCY): {error}").into()
    })
}

fn local_storage_root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .unwrap_or(manifest_dir)
        .join(".local-storage")
}

pub fn file_storage(
    settings: &FileStorageSettings,
) -> Result<Arc<dyn shared_kernel::storage::FileStorage>, BoxError> {
    match settings {
        FileStorageSettings::S3(settings) => Ok(Arc::new(
            S3FileStorage::new(settings.clone())
                .map_err(|error| crate::gateway_setup("S3_*", &error))?,
        )),
        FileStorageSettings::Local => {
            let root = local_storage_root();
            tracing::warn!(
                folder = %root.display(),
                "S3_* are not set: the files (company exports, photos and videos) are kept in a local folder (development only)"
            );
            Ok(Arc::new(LocalFileStorage::new(root)))
        }
    }
}

fn scale_program(
    base_url: Option<&str>,
) -> Result<Arc<dyn weighing::ScaleProgramSource>, BoxError> {
    match base_url {
        Some(base_url) => {
            let host = HttpScaleProgramHost::new(base_url.to_string())
                .map_err(|error| crate::gateway_setup("SCALE_APP_DOWNLOAD_BASE_URL", &error))?;
            Ok(Arc::new(CachedScaleProgramSource::new(Arc::new(host))))
        }
        None => Ok(Arc::new(UnconfiguredScaleProgramHost)),
    }
}

fn media_server(media: &MediaConfig) -> Result<Arc<dyn monitoring::MediaServer>, BoxError> {
    let gateway = monitoring::MediaMtxGateway::new(&media.api_url, media.proxy_url.as_deref())
        .map_err(|_| "invalid MEDIA_API_URL or MEDIA_PROXY_URL settings: the media gateway could not start")?;
    Ok(Arc::new(gateway))
}

fn fiscal_gateways(
    environment: Environment,
    built: Result<fiscal::FiscalGateways, String>,
) -> Result<Option<fiscal::FiscalGateways>, BoxError> {
    match (built, environment) {
        (Ok(gateways), _) => Ok(Some(gateways)),
        (Err(error), Environment::Production) => {
            Err(format!("the fiscal NF-e gateway could not start: {error}").into())
        }
        (Err(error), Environment::Development) => {
            tracing::warn!(
                error = %error,
                "the fiscal NF-e gateway could not start: the fiscal routes and the check of notes in processing are off (development only; production refuses to start)"
            );
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_refuses_to_start_without_the_fiscal_gateway_and_says_why_once() {
        let error = fiscal_gateways(
            Environment::Production,
            Err("no ICP-Brasil root certificate is bundled in crates/fiscal/certs/icp-brasil (see its README.md)".to_string()),
        )
        .err()
        .unwrap()
        .to_string();

        assert!(error.contains("no ICP-Brasil root certificate is bundled"));
        assert_eq!(error.matches("crates/fiscal/certs/icp-brasil").count(), 1);
        assert_eq!(error.matches("README.md").count(), 1);
    }

    #[test]
    fn development_starts_with_the_fiscal_gateway_off() {
        assert!(
            fiscal_gateways(
                Environment::Development,
                Err("no ICP-Brasil root certificate is bundled".to_string()),
            )
            .unwrap()
            .is_none()
        );
    }

    #[test]
    fn an_invalid_s3_setting_stops_the_startup_without_showing_the_secret() {
        let settings = FileStorageSettings::S3(S3Settings {
            endpoint: "not an url".to_string(),
            region: "auto".to_string(),
            bucket: "safra-exports".to_string(),
            access_key_id: "access-key-id".to_string(),
            secret_access_key: "s3-secret".to_string(),
            server_side_encryption: false,
        });

        let error = file_storage(&settings).err().unwrap().to_string();

        assert!(error.contains("S3_*"));
        assert!(!error.contains("s3-secret"));
        assert!(!error.contains("access-key-id"));
    }

    #[test]
    fn valid_s3_settings_build_the_s3_storage() {
        let settings = FileStorageSettings::S3(S3Settings {
            endpoint: "https://storage.example.com".to_string(),
            region: "auto".to_string(),
            bucket: "safra-exports".to_string(),
            access_key_id: "access-key-id".to_string(),
            secret_access_key: "s3-secret".to_string(),
            server_side_encryption: true,
        });

        assert!(file_storage(&settings).is_ok());
    }

    #[tokio::test]
    async fn without_a_download_address_the_scale_program_is_not_configured() {
        let source = scale_program(None).unwrap();

        assert_eq!(
            source.latest().await.unwrap(),
            weighing::ScaleProgramManifest::NotConfigured
        );
    }

    #[test]
    fn a_download_address_builds_the_http_host() {
        assert!(scale_program(Some("https://downloads.example.com/scale-app")).is_ok());
    }

    fn media_config(proxy_url: &str) -> MediaConfig {
        let a = "3f9a1c7e5b2d8046af13c9e7d5b20864e1f7a3c9b5d20e86f4a1c7e3b9d50827";
        let b = "8c2e4a6f0b1d3957ce8a2f4b6d0193e57a9c1e3f5b7d2048c6e0a2f4b8d1936e";
        let c = "d71b3f5a9e2c4086b1d73f5e9a0c2468fb3d5179e1a3c50d7f9b2e4a6c8013f5";
        let variables = [
            ("DATABASE_URL", "postgres://nobody@localhost:1/none"),
            ("BIND_ADDRESS", "127.0.0.1:0"),
            ("APP_ENV", "development"),
            ("ALLOWED_ORIGINS", "http://localhost:3000"),
            (
                "AUTH_CODE_SECRET",
                "YS1kZXZlbG9wbWVudC1zZWNyZXQtb2YtYXQtbGVhc3QtMzItYnl0ZXM=",
            ),
            ("APP_NAME", "Safra"),
            (
                "CERTIFICATE_KEY",
                "eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHg=",
            ),
            ("MEDIA_INTERNAL_BIND_ADDRESS", "127.0.0.1:0"),
            ("FEATURE_CAMERAS", "true"),
            ("MEDIA_AUTH_SECRET", a),
            ("MEDIA_REMUX_SECRET", b),
            ("MEDIA_VIEWER_TOKEN_SECRET", c),
            ("MEDIA_PUBLIC_URL", "http://localhost:8889"),
            ("MEDIA_RTMP_URL", "rtmp://localhost:1935"),
            ("MEDIA_API_URL", "http://100.64.0.1:9997"),
            ("MEDIA_PROXY_URL", proxy_url),
        ];
        Config::from_lookup(|name| {
            variables
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        })
        .unwrap()
        .media
        .unwrap()
    }

    #[test]
    fn the_media_gateway_starts_with_its_proxy_and_a_bad_proxy_stops_the_startup() {
        assert!(media_server(&media_config("http://tailscale:1055")).is_ok());
        assert!(media_server(&media_config("::not a proxy::")).is_err());
    }

    #[test]
    fn the_local_storage_is_the_gitignored_folder_of_the_backend() {
        let root = local_storage_root();

        assert_eq!(root.file_name().unwrap(), ".local-storage");
        assert!(root.parent().unwrap().join("Cargo.toml").is_file());
        assert!(root.parent().unwrap().join("app").is_dir());
    }
}
