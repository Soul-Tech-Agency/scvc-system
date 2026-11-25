use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::stream_event::StreamEvent;
use crate::enterprise::value_objects::stream_event_kind::{StreamEventKind, StreamEventReason};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventMark {
    pub id: Uuid,
    pub kind: StreamEventKind,
    pub occurred_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StreamMarker {
    pub latest_state: Option<Uuid>,
    pub latest_codec_rejection: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchedCamera {
    pub camera_id: Uuid,
    pub company_id: Uuid,
    pub removed: bool,
    pub secret_rotated_at: DateTime<Utc>,
    pub latest_state: Option<EventMark>,
    pub latest_codec_rejection: Option<EventMark>,
}

impl WatchedCamera {
    pub fn marker(&self) -> StreamMarker {
        StreamMarker {
            latest_state: self.latest_state.map(|mark| mark.id),
            latest_codec_rejection: self.latest_codec_rejection.map(|mark| mark.id),
        }
    }

    pub fn is_live(&self) -> bool {
        self.latest_state
            .is_some_and(|mark| mark.kind == StreamEventKind::PublishStarted)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PruneCount {
    pub company_id: Uuid,
    pub deleted: i64,
    pub ips_erased: i64,
}

pub type PruneAction = dyn Fn(PruneCount) -> ActionPerformed + Send + Sync;

#[async_trait]
pub trait StreamEventRepository: Send + Sync {
    async fn latest_rejection_at(
        &self,
        camera_id: Uuid,
        reason: StreamEventReason,
    ) -> Result<Option<DateTime<Utc>>, RepositoryError>;

    async fn record_rejection(
        &self,
        event: &StreamEvent,
        action: &ActionPerformed,
        unless_since: DateTime<Utc>,
    ) -> Result<bool, RepositoryError>;

    async fn live_camera_ids(&self) -> Result<Vec<Uuid>, RepositoryError>;

    async fn watched(&self, ids: &[Uuid]) -> Result<Vec<WatchedCamera>, RepositoryError>;

    async fn append(
        &self,
        camera_id: Uuid,
        expected: StreamMarker,
        writes: &[(StreamEvent, ActionPerformed)],
    ) -> Result<bool, RepositoryError>;

    async fn prune(
        &self,
        cutoff: DateTime<Utc>,
        action: &PruneAction,
    ) -> Result<Vec<PruneCount>, RepositoryError>;
}
