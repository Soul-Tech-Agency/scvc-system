use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Clone, PartialEq, Eq)]
pub struct LivePath {
    pub camera_id: Uuid,
    pub online_since: Option<DateTime<Utc>>,
    pub publisher_since: Option<DateTime<Utc>>,
    pub video_codec: Option<String>,
    pub has_audio: bool,
    pub remote_ip: Option<String>,
    pub publisher_conn_id: Option<String>,
}

impl std::fmt::Debug for LivePath {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LivePath")
            .field("camera_id", &self.camera_id)
            .field("online_since", &self.online_since)
            .field("publisher_since", &self.publisher_since)
            .field("video_codec", &self.video_codec)
            .field("has_audio", &self.has_audio)
            .field("remote_ip", &self.remote_ip.as_ref().map(|_| "[redacted]"))
            .field("publisher_conn_id", &self.publisher_conn_id)
            .finish()
    }
}

#[async_trait]
pub trait MediaServer: Send + Sync {
    async fn live_paths(&self) -> Result<Vec<LivePath>, UseCaseError>;

    async fn kick_publisher(&self, camera_id: Uuid) -> Result<(), UseCaseError>;
}
