use chrono::{DateTime, Utc};

use super::stream_event_kind::StreamEventReason;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamState {
    Online,
    Offline,
}

impl StreamState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Offline => "offline",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraStatus {
    pub state: StreamState,
    pub since: Option<DateTime<Utc>>,
    pub codec: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastRejection {
    pub reason: StreamEventReason,
    pub codec: Option<String>,
    pub occurred_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LatestStart {
    pub occurred_at: DateTime<Utc>,
    pub codec: Option<String>,
    pub has_audio: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LatestState {
    Started,
    Stopped { occurred_at: DateTime<Utc> },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CameraStream {
    latest_state: Option<LatestState>,
    latest_start: Option<LatestStart>,
    latest_rejection: Option<LastRejection>,
}

impl CameraStream {
    pub fn new(
        latest_state: Option<LatestState>,
        latest_start: Option<LatestStart>,
        latest_rejection: Option<LastRejection>,
    ) -> Self {
        Self {
            latest_state,
            latest_start,
            latest_rejection,
        }
    }

    pub fn status(&self) -> CameraStatus {
        let codec = self
            .latest_start
            .as_ref()
            .and_then(|start| start.codec.clone());
        match (&self.latest_state, &self.latest_start) {
            (Some(LatestState::Started), Some(start)) => CameraStatus {
                state: StreamState::Online,
                since: Some(start.occurred_at),
                codec,
            },
            (Some(LatestState::Stopped { occurred_at }), _) => CameraStatus {
                state: StreamState::Offline,
                since: Some(*occurred_at),
                codec,
            },
            _ => CameraStatus {
                state: StreamState::Offline,
                since: None,
                codec,
            },
        }
    }

    pub fn audio_detected(&self) -> bool {
        match (&self.latest_state, &self.latest_start) {
            (Some(LatestState::Started), Some(start)) => start.has_audio,
            _ => false,
        }
    }

    pub fn last_rejection(&self) -> Option<&LastRejection> {
        let rejection = self.latest_rejection.as_ref()?;
        match &self.latest_start {
            Some(start) if rejection.occurred_at <= start.occurred_at => None,
            _ => Some(rejection),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + seconds, 0).unwrap()
    }

    fn start(seconds: i64, codec: &str, has_audio: bool) -> LatestStart {
        LatestStart {
            occurred_at: at(seconds),
            codec: Some(codec.to_string()),
            has_audio,
        }
    }

    fn rejection(seconds: i64) -> LastRejection {
        LastRejection {
            reason: StreamEventReason::InvalidCredential,
            codec: None,
            occurred_at: at(seconds),
        }
    }

    #[test]
    fn a_camera_that_never_connected_is_offline_without_since() {
        let stream = CameraStream::default();

        assert_eq!(
            stream.status(),
            CameraStatus {
                state: StreamState::Offline,
                since: None,
                codec: None
            }
        );
        assert!(!stream.audio_detected());
        assert_eq!(stream.last_rejection(), None);
    }

    #[test]
    fn online_since_the_latest_start_with_its_codec_and_audio() {
        let stream = CameraStream::new(
            Some(LatestState::Started),
            Some(start(10, "H265", true)),
            None,
        );

        assert_eq!(
            stream.status(),
            CameraStatus {
                state: StreamState::Online,
                since: Some(at(10)),
                codec: Some("H265".to_string())
            }
        );
        assert!(stream.audio_detected());
    }

    #[test]
    fn offline_since_the_stop_keeps_the_latest_codec_and_no_audio() {
        let stream = CameraStream::new(
            Some(LatestState::Stopped {
                occurred_at: at(20),
            }),
            Some(start(10, "H264", true)),
            None,
        );

        assert_eq!(
            stream.status(),
            CameraStatus {
                state: StreamState::Offline,
                since: Some(at(20)),
                codec: Some("H264".to_string())
            }
        );
        assert!(!stream.audio_detected());
    }

    #[test]
    fn a_rejection_during_a_live_stream_leaves_the_status_unchanged() {
        let stream = CameraStream::new(
            Some(LatestState::Started),
            Some(start(10, "H264", false)),
            Some(rejection(15)),
        );

        assert_eq!(stream.status().state, StreamState::Online);
        assert_eq!(stream.status().since, Some(at(10)));
        assert_eq!(stream.last_rejection(), Some(&rejection(15)));
    }

    #[test]
    fn the_last_rejection_is_only_one_after_the_latest_start() {
        let stream = CameraStream::new(
            Some(LatestState::Started),
            Some(start(10, "H264", false)),
            Some(rejection(5)),
        );
        assert_eq!(stream.last_rejection(), None);

        let never_started = CameraStream::new(None, None, Some(rejection(5)));
        assert_eq!(never_started.last_rejection(), Some(&rejection(5)));
        assert_eq!(never_started.status().since, None);
    }
}
