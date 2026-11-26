use std::fmt;
use std::net::IpAddr;
use std::sync::Arc;

use chrono::{DateTime, TimeDelta, Utc};
use shared_kernel::{Actor, Caller, UseCaseError};

use crate::application::ports::clock::Clock;
use crate::application::repositories::traits::camera_repository::{
    CameraCredential, CameraRepository,
};
use crate::application::repositories::traits::stream_event_repository::StreamEventRepository;
use crate::application::usecases::viewer_token::{READ, ViewerKey};
use crate::application::usecases::{require_system, stream_event_action};
use crate::enterprise::entities::stream_event::StreamEvent;
use crate::enterprise::value_objects::media_path::MediaPath;
use crate::enterprise::value_objects::publish_secret::same;
use crate::enterprise::value_objects::stream_event_kind::StreamEventReason;

pub const SESSION_MINUTES: i64 = 15;
const REJECTION_THROTTLE_SECONDS: i64 = 60;
const CODEC_COOLDOWN_SECONDS: i64 = 60;
const REMUXER_USER: &str = "remux";
const INTERNAL_READER_USER: &str = "detector";
const LOOPBACK: [&str; 2] = ["127.0.0.1", "::1"];

#[derive(Default, Clone)]
pub struct AuthorizeMediaRequest {
    pub user: String,
    pub password: String,
    pub token: String,
    pub ip: String,
    pub action: String,
    pub path: String,
    pub protocol: String,
    pub query: String,
}

impl fmt::Debug for AuthorizeMediaRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AuthorizeMediaRequest")
            .field("user", &self.user)
            .field("password", &"[redacted]")
            .field("token", &"[redacted]")
            .field("ip", &"[redacted]")
            .field("action", &self.action)
            .field("path", &"[redacted]")
            .field("protocol", &self.protocol)
            .field("query", &"[redacted]")
            .finish()
    }
}

impl AuthorizeMediaRequest {
    fn query_value(&self, name: &str) -> Option<&str> {
        self.query.split('&').find_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            (key == name && !value.is_empty()).then_some(value)
        })
    }

    fn viewer_token(&self) -> Option<&str> {
        if self.token.is_empty() {
            self.query_value("vt")
        } else {
            Some(&self.token)
        }
    }

    fn has_credential(&self) -> bool {
        !self.user.is_empty()
            || !self.password.is_empty()
            || !self.token.is_empty()
            || self.query_value("vt").is_some()
            || self.query_value("pass").is_some()
    }

    fn is_from_loopback(&self) -> bool {
        LOOPBACK.contains(&self.ip.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaDecision {
    Allow { expire_at: Option<DateTime<Utc>> },
    Unauthorized,
    Forbidden,
}

#[derive(Clone)]
pub struct InternalReader {
    pub token: String,
    pub networks: Vec<IpAddr>,
}

impl fmt::Debug for InternalReader {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("InternalReader")
            .field("token", &"[redacted]")
            .field("networks", &self.networks)
            .finish()
    }
}

#[derive(Clone)]
pub struct MediaAccess {
    pub remux_secret: String,
    pub internal_reader: Option<InternalReader>,
}

impl fmt::Debug for MediaAccess {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MediaAccess")
            .field("remux_secret", &"[redacted]")
            .field("internal_reader", &self.internal_reader)
            .finish()
    }
}

pub struct AuthorizeMediaResponse {
    pub data: MediaDecision,
}

pub struct AuthorizeMediaRequestUseCase {
    camera_repository: Arc<dyn CameraRepository>,
    stream_event_repository: Arc<dyn StreamEventRepository>,
    viewer_key: ViewerKey,
    access: MediaAccess,
    clock: Arc<dyn Clock>,
}

impl AuthorizeMediaRequestUseCase {
    pub fn new(
        camera_repository: Arc<dyn CameraRepository>,
        stream_event_repository: Arc<dyn StreamEventRepository>,
        viewer_key: ViewerKey,
        access: MediaAccess,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            camera_repository,
            stream_event_repository,
            viewer_key,
            access,
            clock,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: AuthorizeMediaRequest,
    ) -> Result<AuthorizeMediaResponse, UseCaseError> {
        require_system(caller)?;

        let path = MediaPath::parse(&request.path);
        let decision = match (request.action.as_str(), path) {
            ("publish", Some(path)) => self.publish(caller, &request, path).await?,
            ("read", Some(path)) => self.read(&request, path).await?,
            _ => MediaDecision::Forbidden,
        };
        Ok(AuthorizeMediaResponse { data: decision })
    }

    async fn camera_ok(
        &self,
        camera_id: uuid::Uuid,
    ) -> Result<Option<CameraCredential>, UseCaseError> {
        Ok(self
            .camera_repository
            .find_credential(camera_id)
            .await?
            .filter(|camera| !camera.removed))
    }

    fn deny(&self, request: &AuthorizeMediaRequest) -> MediaDecision {
        if request.has_credential() {
            MediaDecision::Forbidden
        } else {
            MediaDecision::Unauthorized
        }
    }

    fn is_remuxer(&self, request: &AuthorizeMediaRequest) -> bool {
        request.protocol == "rtsp"
            && request.user == REMUXER_USER
            && same(
                request.password.as_bytes(),
                self.access.remux_secret.as_bytes(),
            )
            && request.is_from_loopback()
    }

    async fn publish(
        &self,
        caller: &Caller,
        request: &AuthorizeMediaRequest,
        path: MediaPath,
    ) -> Result<MediaDecision, UseCaseError> {
        match (request.protocol.as_str(), path) {
            ("rtmp", MediaPath::Ingest { camera_id, secret }) => {
                let Some(camera) = self.camera_repository.find_credential(camera_id).await? else {
                    return Ok(MediaDecision::Forbidden);
                };
                let presented = secret.as_deref().unwrap_or(request.password.as_str());
                let matches = !presented.is_empty() && camera.matches(presented);
                if !matches {
                    self.reject(
                        caller,
                        &camera,
                        StreamEventReason::InvalidCredential,
                        request,
                    )
                    .await?;
                    if secret.is_some() {
                        return Ok(MediaDecision::Forbidden);
                    }
                    return Ok(self.deny(request));
                }
                if camera.removed {
                    self.reject(caller, &camera, StreamEventReason::CameraRemoved, request)
                        .await?;
                    return Ok(MediaDecision::Forbidden);
                }
                if self.in_codec_cooldown(&camera).await? {
                    return Ok(MediaDecision::Forbidden);
                }
                Ok(MediaDecision::Allow { expire_at: None })
            }
            ("rtsp", MediaPath::Live(camera_id)) => {
                if !request.has_credential() {
                    return Ok(MediaDecision::Unauthorized);
                }
                if self.is_remuxer(request) && self.camera_ok(camera_id).await?.is_some() {
                    return Ok(MediaDecision::Allow { expire_at: None });
                }
                Ok(MediaDecision::Forbidden)
            }
            _ => Ok(MediaDecision::Forbidden),
        }
    }

    async fn read(
        &self,
        request: &AuthorizeMediaRequest,
        path: MediaPath,
    ) -> Result<MediaDecision, UseCaseError> {
        match (request.protocol.as_str(), path) {
            ("webrtc" | "hls", MediaPath::Live(camera_id)) => {
                let now = self.clock.now();
                let Some(claims) = request
                    .viewer_token()
                    .and_then(|token| self.viewer_key.verify(token, now))
                else {
                    return Ok(MediaDecision::Forbidden);
                };
                if claims.action != READ || claims.camera_id != camera_id {
                    return Ok(MediaDecision::Forbidden);
                }
                match self.camera_ok(camera_id).await? {
                    Some(camera) if camera.company_id == claims.company_id => {
                        Ok(MediaDecision::Allow {
                            expire_at: Some(now + TimeDelta::minutes(SESSION_MINUTES)),
                        })
                    }
                    _ => Ok(MediaDecision::Forbidden),
                }
            }
            ("rtsp" | "rtmp", MediaPath::Live(_)) => {
                if !request.has_credential() {
                    return Ok(MediaDecision::Unauthorized);
                }
                if self.is_internal_reader(request) {
                    return Ok(MediaDecision::Allow { expire_at: None });
                }
                Ok(MediaDecision::Forbidden)
            }
            ("rtsp", MediaPath::Ingest { camera_id, .. }) => {
                if !request.has_credential() {
                    return Ok(MediaDecision::Unauthorized);
                }
                if self.is_remuxer(request) && self.camera_ok(camera_id).await?.is_some() {
                    return Ok(MediaDecision::Allow { expire_at: None });
                }
                Ok(MediaDecision::Forbidden)
            }
            _ => Ok(MediaDecision::Forbidden),
        }
    }

    fn is_internal_reader(&self, request: &AuthorizeMediaRequest) -> bool {
        let Some(reader) = &self.access.internal_reader else {
            return false;
        };
        let Ok(ip) = request.ip.parse::<IpAddr>() else {
            return false;
        };
        request.user == INTERNAL_READER_USER
            && same(request.password.as_bytes(), reader.token.as_bytes())
            && reader.networks.contains(&ip)
    }

    async fn in_codec_cooldown(&self, camera: &CameraCredential) -> Result<bool, UseCaseError> {
        let latest = self
            .stream_event_repository
            .latest_rejection_at(camera.id, StreamEventReason::CodecNotSupported)
            .await?;
        Ok(latest
            .is_some_and(|at| self.clock.now() - at < TimeDelta::seconds(CODEC_COOLDOWN_SECONDS)))
    }

    async fn reject(
        &self,
        caller: &Caller,
        camera: &CameraCredential,
        reason: StreamEventReason,
        request: &AuthorizeMediaRequest,
    ) -> Result<(), UseCaseError> {
        let now = self.clock.now();
        let event = StreamEvent::rejected(
            camera.company_id,
            camera.id,
            reason,
            None,
            Some(request.ip.as_str()),
            now,
        )?;
        let actor = Actor::system(caller.request_id(), camera.company_id);
        self.stream_event_repository
            .record_rejection(
                &event,
                &stream_event_action(&actor, &event),
                now - TimeDelta::seconds(REJECTION_THROTTLE_SECONDS),
            )
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
