use std::collections::BTreeSet;
use std::convert::Infallible;

use chrono::{DateTime, Utc};
use shared_kernel::Actor;
use uuid::Uuid;

use super::camera::PublishEndpoint;
use super::viewer_token::ViewerKey;
use crate::application::gateways::media_server::LivePath;
use crate::enterprise::entities::camera::Camera;
use crate::enterprise::value_objects::publish_secret::PublishSecret;

pub const RTMP_URL: &str = "rtmp://media.exemplo.com.br:1935";
pub const PUBLIC_URL: &str = "https://media.exemplo.com.br";
pub const REMUX_SECRET: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
pub const READER_TOKEN: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

pub fn owner(company_id: Uuid) -> Actor {
    Actor::user(None, Uuid::now_v7(), company_id, true, BTreeSet::new())
}

pub fn restricted(company_id: Uuid, permissions: &[&str]) -> Actor {
    Actor::user(
        None,
        Uuid::now_v7(),
        company_id,
        false,
        permissions.iter().map(|value| value.to_string()).collect(),
    )
}

pub fn integration(company_id: Uuid, permissions: &[&str]) -> Actor {
    Actor::integration(
        None,
        Uuid::now_v7(),
        company_id,
        permissions.iter().map(|value| value.to_string()).collect(),
    )
}

pub fn secret(byte: u8) -> PublishSecret {
    PublishSecret::generate(|bytes| {
        bytes.fill(byte);
        Ok::<_, Infallible>(())
    })
    .unwrap()
}

pub fn camera(company_id: Uuid, name: &str) -> Camera {
    camera_at(company_id, name, &secret(1), shared_kernel::now())
}

pub fn camera_at(
    company_id: Uuid,
    name: &str,
    secret: &PublishSecret,
    now: DateTime<Utc>,
) -> Camera {
    Camera::new(company_id, name, None, None, secret, now).unwrap()
}

pub fn endpoint() -> PublishEndpoint {
    PublishEndpoint::new(RTMP_URL)
}

pub fn viewer_key() -> ViewerKey {
    ViewerKey::new(&[9; 32]).unwrap()
}

pub fn live(camera_id: Uuid) -> LivePath {
    let since = shared_kernel::now();
    LivePath {
        camera_id,
        online_since: Some(since),
        publisher_since: Some(since),
        video_codec: Some("H264".to_string()),
        has_audio: false,
        remote_ip: Some("198.51.100.20".to_string()),
        publisher_conn_id: Some("conn-1".to_string()),
    }
}
