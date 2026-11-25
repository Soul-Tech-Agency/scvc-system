use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LivePath {
    pub camera_id: Uuid,
    pub online_since: Option<DateTime<Utc>>,
    pub publisher_since: Option<DateTime<Utc>>,
    pub video_codec: Option<String>,
    pub has_audio: bool,
    pub remote_ip: Option<String>,
    pub publisher_conn_id: Option<String>,
}

#[async_trait]
pub trait MediaServer: Send + Sync {
    async fn live_paths(&self) -> Result<Vec<LivePath>, UseCaseError>;

    async fn kick_publisher(&self, camera_id: Uuid) -> Result<(), UseCaseError>;
}
