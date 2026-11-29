use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::stream_event_kind::{StreamEventKind, StreamEventReason};

pub const MAX_CODEC_LENGTH: usize = 32;
pub const MAX_REMOTE_IP_LENGTH: usize = 64;

#[derive(Clone, PartialEq, Eq)]
pub struct StreamEvent {
    id: Uuid,
    company_id: Uuid,
    camera_id: Uuid,
    kind: StreamEventKind,
    reason: Option<StreamEventReason>,
    codec: Option<String>,
    has_audio: Option<bool>,
    remote_ip: Option<String>,
    occurred_at: DateTime<Utc>,
}

impl std::fmt::Debug for StreamEvent {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StreamEvent")
            .field("id", &self.id)
            .field("company_id", &self.company_id)
            .field("camera_id", &self.camera_id)
            .field("kind", &self.kind)
            .field("reason", &self.reason)
            .field("codec", &self.codec)
            .field("has_audio", &self.has_audio)
            .field("remote_ip", &self.remote_ip.as_ref().map(|_| "[redacted]"))
            .field("occurred_at", &self.occurred_at)
            .finish()
    }
}

impl StreamEvent {
    pub fn started(
        company_id: Uuid,
        camera_id: Uuid,
        codec: Option<&str>,
        has_audio: bool,
        remote_ip: Option<&str>,
        occurred_at: DateTime<Utc>,
    ) -> Self {
        Self::of(
            company_id,
            camera_id,
            StreamEventKind::Started,
            None,
            codec,
            Some(has_audio),
            remote_ip,
            occurred_at,
        )
    }

    pub fn stopped(
        company_id: Uuid,
        camera_id: Uuid,
        media_server_unreachable: bool,
        occurred_at: DateTime<Utc>,
    ) -> Self {
        Self::of(
            company_id,
            camera_id,
            StreamEventKind::Stopped,
            media_server_unreachable.then_some(StreamEventReason::MediaServerUnreachable),
            None,
            None,
            None,
            occurred_at,
        )
    }

    pub fn rejected(
        company_id: Uuid,
        camera_id: Uuid,
        reason: StreamEventReason,
        codec: Option<&str>,
        remote_ip: Option<&str>,
        occurred_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if !reason.is_rejection() {
            return Err(invalid("reason"));
        }
        Ok(Self::of(
            company_id,
            camera_id,
            StreamEventKind::Rejected,
            Some(reason),
            codec,
            None,
            remote_ip,
            occurred_at,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn of(
        company_id: Uuid,
        camera_id: Uuid,
        kind: StreamEventKind,
        reason: Option<StreamEventReason>,
        codec: Option<&str>,
        has_audio: Option<bool>,
        remote_ip: Option<&str>,
        occurred_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            camera_id,
            kind,
            reason,
            codec: codec
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(|value| value.chars().take(MAX_CODEC_LENGTH).collect()),
            has_audio,
            remote_ip: remote_ip
                .map(str::trim)
                .filter(|value| !value.is_empty() && value.len() <= MAX_REMOTE_IP_LENGTH)
                .map(str::to_string),
            occurred_at,
        }
    }

    #[cfg(test)]
    pub fn erase_remote_ip(&mut self) {
        self.remote_ip = None;
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn camera_id(&self) -> Uuid {
        self.camera_id
    }

    pub fn kind(&self) -> StreamEventKind {
        self.kind
    }

    pub fn reason(&self) -> Option<StreamEventReason> {
        self.reason
    }

    pub fn codec(&self) -> Option<&str> {
        self.codec.as_deref()
    }

    pub fn has_audio(&self) -> Option<bool> {
        self.has_audio
    }

    pub fn remote_ip(&self) -> Option<&str> {
        self.remote_ip.as_deref()
    }

    pub fn occurred_at(&self) -> DateTime<Utc> {
        self.occurred_at
    }
}

fn invalid(field: &'static str) -> DomainError {
    DomainError::Invalid {
        field,
        message: "Evento inválido.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> (Uuid, Uuid) {
        (Uuid::now_v7(), Uuid::now_v7())
    }

    #[test]
    fn a_start_carries_the_audio_flag_and_no_reason() {
        let (company_id, camera_id) = ids();
        let event = StreamEvent::started(
            company_id,
            camera_id,
            Some("H264"),
            true,
            Some("198.51.100.20"),
            shared_kernel::now(),
        );

        assert_eq!(event.kind(), StreamEventKind::Started);
        assert_eq!(event.reason(), None);
        assert_eq!(event.has_audio(), Some(true));
        assert_eq!(event.codec(), Some("H264"));
        assert_eq!(event.remote_ip(), Some("198.51.100.20"));
    }

    #[test]
    fn a_stop_has_no_audio_flag_and_names_an_unreachable_media_server() {
        let (company_id, camera_id) = ids();
        let event = StreamEvent::stopped(company_id, camera_id, true, shared_kernel::now());

        assert_eq!(event.has_audio(), None);
        assert_eq!(
            event.reason(),
            Some(StreamEventReason::MediaServerUnreachable)
        );
    }

    #[test]
    fn a_rejection_needs_a_rejection_reason() {
        let (company_id, camera_id) = ids();

        assert!(
            StreamEvent::rejected(
                company_id,
                camera_id,
                StreamEventReason::MediaServerUnreachable,
                None,
                None,
                shared_kernel::now()
            )
            .is_err()
        );
        let event = StreamEvent::rejected(
            company_id,
            camera_id,
            StreamEventReason::CodecNotSupported,
            Some("MPEG4"),
            None,
            shared_kernel::now(),
        )
        .unwrap();
        assert_eq!(event.has_audio(), None);
        assert_eq!(event.codec(), Some("MPEG4"));
    }

    #[test]
    fn debug_hides_the_remote_ip() {
        let (company_id, camera_id) = ids();
        let event = StreamEvent::started(
            company_id,
            camera_id,
            Some("H264"),
            false,
            Some("198.51.100.20"),
            shared_kernel::now(),
        );

        assert!(!format!("{event:?}").contains("198.51.100.20"));
    }

    #[test]
    fn bounds_the_codec_and_drops_an_ip_too_long() {
        let (company_id, camera_id) = ids();
        let event = StreamEvent::started(
            company_id,
            camera_id,
            Some(&"x".repeat(40)),
            false,
            Some(&"1".repeat(65)),
            shared_kernel::now(),
        );

        assert_eq!(event.codec().map(str::len), Some(MAX_CODEC_LENGTH));
        assert_eq!(event.remote_ip(), None);
    }
}
