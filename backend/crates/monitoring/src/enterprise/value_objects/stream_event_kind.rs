use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StreamEventKind {
    PublishStarted,
    PublishStopped,
    PublishRejected,
}

impl StreamEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PublishStarted => "publish_started",
            Self::PublishStopped => "publish_stopped",
            Self::PublishRejected => "publish_rejected",
        }
    }

    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "publish_started" => Ok(Self::PublishStarted),
            "publish_stopped" => Ok(Self::PublishStopped),
            "publish_rejected" => Ok(Self::PublishRejected),
            _ => Err(invalid("kind")),
        }
    }

    pub fn is_state(self) -> bool {
        matches!(self, Self::PublishStarted | Self::PublishStopped)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StreamEventReason {
    InvalidCredential,
    CameraRemoved,
    CodecNotSupported,
    MediaServerUnreachable,
}

pub const REJECTION_REASONS: [StreamEventReason; 3] = [
    StreamEventReason::InvalidCredential,
    StreamEventReason::CameraRemoved,
    StreamEventReason::CodecNotSupported,
];

impl StreamEventReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidCredential => "invalid_credential",
            Self::CameraRemoved => "camera_removed",
            Self::CodecNotSupported => "codec_not_supported",
            Self::MediaServerUnreachable => "media_server_unreachable",
        }
    }

    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "invalid_credential" => Ok(Self::InvalidCredential),
            "camera_removed" => Ok(Self::CameraRemoved),
            "codec_not_supported" => Ok(Self::CodecNotSupported),
            "media_server_unreachable" => Ok(Self::MediaServerUnreachable),
            _ => Err(invalid("reason")),
        }
    }

    pub fn is_rejection(self) -> bool {
        REJECTION_REASONS.contains(&self)
    }
}

fn invalid(field: &'static str) -> DomainError {
    DomainError::Invalid {
        field,
        message: "Valor inválido.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_round_trip_through_their_text() {
        for kind in [
            StreamEventKind::PublishStarted,
            StreamEventKind::PublishStopped,
            StreamEventKind::PublishRejected,
        ] {
            assert_eq!(StreamEventKind::parse(kind.as_str()).unwrap(), kind);
        }
        assert!(StreamEventKind::parse("publish").is_err());
    }

    #[test]
    fn reasons_round_trip_through_their_text() {
        for reason in [
            StreamEventReason::InvalidCredential,
            StreamEventReason::CameraRemoved,
            StreamEventReason::CodecNotSupported,
            StreamEventReason::MediaServerUnreachable,
        ] {
            assert_eq!(StreamEventReason::parse(reason.as_str()).unwrap(), reason);
        }
        assert!(StreamEventReason::parse("other").is_err());
    }

    #[test]
    fn only_starts_and_stops_are_state_events() {
        assert!(StreamEventKind::PublishStarted.is_state());
        assert!(StreamEventKind::PublishStopped.is_state());
        assert!(!StreamEventKind::PublishRejected.is_state());
    }

    #[test]
    fn the_unreachable_media_server_is_not_a_rejection_reason() {
        assert!(!StreamEventReason::MediaServerUnreachable.is_rejection());
        assert!(StreamEventReason::CodecNotSupported.is_rejection());
    }
}
