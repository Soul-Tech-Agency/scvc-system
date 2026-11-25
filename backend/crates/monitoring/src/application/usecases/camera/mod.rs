pub mod get;
pub mod issue_viewer_token;
pub mod list;
pub mod register;
pub mod remove;
pub mod rotate_key;
pub mod update;

use std::fmt;

use serde_json::json;
use shared_kernel::{Actor, CallerKind, UseCaseError};
use uuid::Uuid;

use crate::application::gateways::media_server::MediaServer;
use crate::enterprise::entities::camera::Camera;
use crate::enterprise::value_objects::publish_secret::PublishSecret;

const PERSONAL_FIELDS: [&str; 1] = ["/location"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishEndpoint {
    rtmp_url: String,
}

impl PublishEndpoint {
    pub fn new(rtmp_url: &str) -> Self {
        Self {
            rtmp_url: rtmp_url.trim_end_matches('/').to_string(),
        }
    }

    pub fn urls(&self, camera_id: Uuid, secret: &PublishSecret) -> PublishUrls {
        let base = format!("{}/in/{camera_id}", self.rtmp_url);
        PublishUrls {
            url: format!("{base}?user=scvc&pass={}", secret.as_str()),
            path_form_url: format!("{base}/{}", secret.as_str()),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct PublishUrls {
    pub url: String,
    pub path_form_url: String,
}

impl fmt::Debug for PublishUrls {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PublishUrls([redacted])")
    }
}

fn require_member(actor: &Actor, permission: &'static str) -> Result<(), UseCaseError> {
    actor.require(permission)?;
    match actor.caller().kind() {
        CallerKind::Integration(_) => Err(UseCaseError::Forbidden("integration_key")),
        _ => Ok(()),
    }
}

fn camera_json(camera: &Camera) -> serde_json::Value {
    json!({
        "id": camera.id(),
        "name": camera.name(),
        "location": camera.location(),
        "retention_days": camera.retention_days(),
        "deleted_at": camera.deleted_at(),
    })
}

fn name_in_use() -> UseCaseError {
    UseCaseError::Conflict {
        code: "camera_name_in_use",
        message: "Já existe uma câmera com este nome nesta companhia.".to_string(),
    }
}

pub(crate) async fn kick_best_effort(
    media_server: &dyn MediaServer,
    camera_id: Uuid,
    operation: &str,
) {
    if media_server.kick_publisher(camera_id).await.is_err() {
        tracing::warn!(%camera_id, operation, "kick of the camera's publisher failed; the stream watch retries it");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{RTMP_URL, camera, secret};

    #[test]
    fn builds_both_url_forms_from_the_rtmp_address() {
        let id = Uuid::now_v7();
        let urls = PublishEndpoint::new(&format!("{RTMP_URL}/")).urls(id, &secret(1));

        assert_eq!(
            urls.url,
            format!("{RTMP_URL}/in/{id}?user=scvc&pass={}", secret(1).as_str())
        );
        assert_eq!(
            urls.path_form_url,
            format!("{RTMP_URL}/in/{id}/{}", secret(1).as_str())
        );
        assert!(!format!("{urls:?}").contains(secret(1).as_str()));
    }

    #[test]
    fn the_audited_camera_carries_no_secret_nor_hash() {
        let camera = camera(Uuid::now_v7(), "Portaria");
        let json = camera_json(&camera).to_string();

        assert!(!json.contains(camera.publish_secret_hash().as_str()));
        assert!(!json.contains(secret(1).as_str()));
        assert!(!json.contains("secret"));
    }
}
