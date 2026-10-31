use std::sync::Arc;

use serde::Deserialize;
use serde_json::Value;
use shared_kernel::{Actor, UseCaseError};

use crate::application::ports::scale_program_source::{
    MAX_MANIFEST_BYTES, SCALE_PROGRAM_SERVICE, ScaleProgramManifest, ScaleProgramSource,
};
use crate::enterprise::value_objects::scale_program::ScaleProgramRelease;

const MANIFEST_SCHEMA: u64 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScaleProgramState {
    NotConfigured,
    NotPublished,
    Available(ScaleProgramRelease),
}

pub struct GetScaleProgramRequest;

pub struct GetScaleProgramResponse {
    pub data: ScaleProgramState,
}

pub struct GetScaleProgramUseCase {
    scale_program_source: Arc<dyn ScaleProgramSource>,
}

#[derive(Deserialize)]
struct Manifest {
    version: String,
    file: String,
    url: String,
    sha256: String,
}

impl GetScaleProgramUseCase {
    pub fn new(scale_program_source: Arc<dyn ScaleProgramSource>) -> Self {
        Self {
            scale_program_source,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: GetScaleProgramRequest,
    ) -> Result<GetScaleProgramResponse, UseCaseError> {
        actor.require("scale:read")?;
        actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;

        let data = match self.scale_program_source.latest().await? {
            ScaleProgramManifest::NotConfigured => ScaleProgramState::NotConfigured,
            ScaleProgramManifest::NotPublished => ScaleProgramState::NotPublished,
            ScaleProgramManifest::Published { base_url, body } => {
                ScaleProgramState::Available(release(&base_url, &body).map_err(invalid_manifest)?)
            }
        };

        Ok(GetScaleProgramResponse { data })
    }
}

fn release(base_url: &str, body: &[u8]) -> Result<ScaleProgramRelease, &'static str> {
    if body.len() > MAX_MANIFEST_BYTES {
        return Err("the manifest is larger than 16 KiB");
    }
    let value: Value = serde_json::from_slice(body).map_err(|_| "the manifest is not JSON")?;
    if value.get("schema").and_then(Value::as_u64) != Some(MANIFEST_SCHEMA) {
        return Err("the manifest schema is not 1");
    }
    let manifest: Manifest =
        serde_json::from_value(value).map_err(|_| "the manifest misses a text field")?;
    ScaleProgramRelease::new(
        base_url,
        &manifest.version,
        &manifest.file,
        &manifest.url,
        &manifest.sha256,
    )
}

fn invalid_manifest(reason: &'static str) -> UseCaseError {
    UseCaseError::Gateway {
        service: SCALE_PROGRAM_SERVICE,
        source: format!("invalid download.json: {reason}").into(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::scale_program_source::FakeScaleProgramSource;
    use crate::application::usecases::fixtures::{integration, member, owner};

    const BASE: &str = "https://github.com/LvDias/scvc-balanca-releases/releases";
    const FILE: &str = "scvc-balanca_1.2.0_x64-setup.exe";
    const URL: &str = "https://github.com/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe";
    const SHA256: &str = "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881";

    fn manifest() -> Value {
        json!({ "schema": 1, "version": "1.2.0", "file": FILE, "url": URL, "sha256": SHA256 })
    }

    async fn get(
        actor: &Actor,
        source: FakeScaleProgramSource,
    ) -> (
        Result<GetScaleProgramResponse, UseCaseError>,
        Arc<FakeScaleProgramSource>,
    ) {
        let source = Arc::new(source);
        let result = GetScaleProgramUseCase::new(source.clone())
            .handle(actor, GetScaleProgramRequest)
            .await;
        (result, source)
    }

    async fn reason_for(body: &[u8]) -> String {
        let source = FakeScaleProgramSource::answering(ScaleProgramManifest::Published {
            base_url: BASE.to_string(),
            body: body.to_vec(),
        });
        match get(&owner(Uuid::now_v7()), source).await.0 {
            Err(UseCaseError::Gateway { service, source }) => {
                assert_eq!(service, "scale_program_host");
                source.to_string()
            }
            Err(other) => panic!("expected a gateway error, got {other:?}"),
            Ok(response) => panic!("expected a gateway error, got {:?}", response.data),
        }
    }

    fn with(field: &str, value: Value) -> Vec<u8> {
        let mut manifest = manifest();
        manifest[field] = value;
        manifest.to_string().into_bytes()
    }

    #[tokio::test]
    async fn a_valid_manifest_is_available() {
        let source = FakeScaleProgramSource::published(BASE, &manifest().to_string());

        let response = get(&member(Uuid::now_v7(), &["scale:read"]), source)
            .await
            .0
            .unwrap();

        assert_eq!(
            response.data,
            ScaleProgramState::Available(
                ScaleProgramRelease::new(BASE, "1.2.0", FILE, URL, SHA256).unwrap()
            )
        );
    }

    #[tokio::test]
    async fn not_configured_and_not_published_pass_through() {
        for (answer, state) in [
            (
                ScaleProgramManifest::NotConfigured,
                ScaleProgramState::NotConfigured,
            ),
            (
                ScaleProgramManifest::NotPublished,
                ScaleProgramState::NotPublished,
            ),
        ] {
            let (result, source) = get(
                &owner(Uuid::now_v7()),
                FakeScaleProgramSource::answering(answer),
            )
            .await;

            assert_eq!(result.unwrap().data, state);
            assert_eq!(source.calls(), 1);
        }
    }

    #[tokio::test]
    async fn without_scale_read_the_source_is_not_asked() {
        for actor in [
            member(Uuid::now_v7(), &["ticket:read"]),
            integration(Uuid::now_v7(), &["ticket:create"]),
        ] {
            let (result, source) = get(
                &actor,
                FakeScaleProgramSource::published(BASE, &manifest().to_string()),
            )
            .await;

            assert!(matches!(result, Err(UseCaseError::Forbidden(_))));
            assert_eq!(source.calls(), 0);
        }
    }

    #[tokio::test]
    async fn an_integration_key_never_reads_it_even_with_scale_read() {
        let (result, source) = get(
            &integration(Uuid::now_v7(), &["scale:read"]),
            FakeScaleProgramSource::published(BASE, &manifest().to_string()),
        )
        .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("user"))));
        assert_eq!(source.calls(), 0);
    }

    #[tokio::test]
    async fn a_failing_host_is_a_gateway_error() {
        let (result, _) = get(&owner(Uuid::now_v7()), FakeScaleProgramSource::failing()).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Gateway {
                service: "scale_program_host",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn an_invalid_manifest_is_a_gateway_error_with_its_reason() {
        let cases: Vec<(Vec<u8>, &str)> = vec![
            (
                b"<html>not json</html>".to_vec(),
                "the manifest is not JSON",
            ),
            (Vec::new(), "the manifest is not JSON"),
            (b"[1]".to_vec(), "the manifest schema is not 1"),
            (with("schema", json!(2)), "the manifest schema is not 1"),
            (with("schema", json!("1")), "the manifest schema is not 1"),
            (
                with("version", json!(1)),
                "the manifest misses a text field",
            ),
            (with("url", Value::Null), "the manifest misses a text field"),
            (with("version", json!("1.2")), "version is not X.Y.Z"),
            (
                with("sha256", json!("abc")),
                "sha256 is not 64 lowercase hex characters",
            ),
            (
                with("file", json!("scvc-balanca_1.2.0_x64.msi")),
                "file is not an installer name ending in -setup.exe",
            ),
            (
                with("file", json!("other-setup.exe")),
                "file is not the last segment of url",
            ),
            (
                with(
                    "url",
                    json!(
                        "https://evil.example.com/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe"
                    ),
                ),
                "url is not under the base URL",
            ),
            (
                with(
                    "url",
                    json!(
                        "http://github.com/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe"
                    ),
                ),
                "url is not under the base URL",
            ),
            (
                with(
                    "url",
                    json!(
                        "https://github.com/LvDias/scvc-balanca-releases/releases/latest/download/scvc-balanca_1.2.0_x64-setup.exe"
                    ),
                ),
                "url is not the base URL + /download/scale-app-v<version>/<file>",
            ),
            (
                with("version", json!("1.3.0")),
                "url is not the base URL + /download/scale-app-v<version>/<file>",
            ),
        ];
        for (body, reason) in cases {
            assert_eq!(
                reason_for(&body).await,
                format!("invalid download.json: {reason}"),
                "{}",
                String::from_utf8_lossy(&body)
            );
        }
    }

    #[tokio::test]
    async fn a_manifest_over_16_kib_is_refused_before_parsing() {
        let mut manifest = manifest();
        manifest["notes"] = json!("x".repeat(MAX_MANIFEST_BYTES));

        assert_eq!(
            reason_for(manifest.to_string().as_bytes()).await,
            "invalid download.json: the manifest is larger than 16 KiB"
        );
    }

    #[tokio::test]
    async fn unknown_fields_of_the_manifest_are_ignored() {
        let mut manifest = manifest();
        manifest["published_at"] = json!("2026-10-31T12:00:00Z");
        let source = FakeScaleProgramSource::published(BASE, &manifest.to_string());

        let response = get(&owner(Uuid::now_v7()), source).await.0.unwrap();

        assert!(matches!(response.data, ScaleProgramState::Available(_)));
    }
}
