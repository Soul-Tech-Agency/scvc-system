use std::fmt;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::require_member;
use crate::application::ports::clock::Clock;
use crate::application::repositories::traits::camera_repository::CameraRepository;
use crate::application::usecases::viewer_token::{READ, SESSION_SECONDS, ViewerClaims, ViewerKey};
use crate::enterprise::value_objects::camera_stream::CameraStatus;

pub struct IssueViewerTokenRequest {
    pub id: Uuid,
    pub action: String,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ViewerTokenGrant {
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub session_seconds: i64,
    pub whep_url: String,
    pub hls_url: String,
    pub status: CameraStatus,
}

impl fmt::Debug for ViewerTokenGrant {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ViewerTokenGrant")
            .field("token", &"[redacted]")
            .field("expires_at", &self.expires_at)
            .field("session_seconds", &self.session_seconds)
            .field("whep_url", &self.whep_url)
            .field("hls_url", &self.hls_url)
            .field("status", &self.status)
            .finish()
    }
}

pub struct IssueViewerTokenResponse {
    pub data: ViewerTokenGrant,
}

pub struct IssueViewerTokenUseCase {
    camera_repository: Arc<dyn CameraRepository>,
    viewer_key: ViewerKey,
    public_url: String,
    clock: Arc<dyn Clock>,
}

impl IssueViewerTokenUseCase {
    pub fn new(
        camera_repository: Arc<dyn CameraRepository>,
        viewer_key: ViewerKey,
        public_url: &str,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            camera_repository,
            viewer_key,
            public_url: public_url.trim_end_matches('/').to_string(),
            clock,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: IssueViewerTokenRequest,
    ) -> Result<IssueViewerTokenResponse, UseCaseError> {
        require_member(actor, "camera:watch")?;
        let user_id = actor.caller().require_user()?;
        if actor.caller().assistant_connection_id().is_some() {
            return Err(UseCaseError::Forbidden("assistant"));
        }
        if request.action != READ {
            return Err(DomainError::Invalid {
                field: "action",
                message: "Ação inválida.".to_string(),
            }
            .into());
        }

        let camera = self
            .camera_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("camera"))?;

        let claims =
            ViewerClaims::read(camera.id(), camera.company_id(), user_id, self.clock.now());
        let base = format!("{}/cam/{}", self.public_url, camera.id());

        Ok(IssueViewerTokenResponse {
            data: ViewerTokenGrant {
                token: self.viewer_key.sign(&claims),
                expires_at: claims.expires_at,
                session_seconds: SESSION_SECONDS,
                whep_url: format!("{base}/whep"),
                hls_url: format!("{base}/index.m3u8"),
                status: camera.status(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::*;
    use crate::application::ports::fakes::clock::FixedClock;
    use crate::application::repositories::fakes::camera_repository::FakeCameraRepository;
    use crate::application::usecases::fixtures::{
        PUBLIC_URL, camera, integration, owner, restricted, viewer_key,
    };
    use crate::enterprise::value_objects::camera_stream::StreamState;

    fn usecase(
        repository: &Arc<FakeCameraRepository>,
        clock: Arc<FixedClock>,
    ) -> IssueViewerTokenUseCase {
        IssueViewerTokenUseCase::new(repository.clone(), viewer_key(), PUBLIC_URL, clock)
    }

    fn request(id: Uuid, action: &str) -> IssueViewerTokenRequest {
        IssueViewerTokenRequest {
            id,
            action: action.to_string(),
        }
    }

    #[tokio::test]
    async fn issues_a_60_second_read_token_for_an_offline_camera_too() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));
        let clock = Arc::new(FixedClock::default());
        let actor = restricted(company_id, &["camera:watch"]);

        let grant = usecase(&repository, clock.clone())
            .handle(&actor, request(stored.id(), "read"))
            .await
            .unwrap()
            .data;

        let claims = viewer_key().verify(&grant.token, clock.now()).unwrap();
        assert_eq!(claims.camera_id, stored.id());
        assert_eq!(claims.company_id, company_id);
        assert_eq!(Some(claims.user_id), actor.user_id());
        assert_eq!(claims.action, "read");
        assert_eq!(grant.expires_at, claims.expires_at);
        assert_eq!(claims.expires_at - claims.issued_at, TimeDelta::seconds(60));
        assert_eq!(grant.session_seconds, 900);
        assert_eq!(
            grant.whep_url,
            format!("{PUBLIC_URL}/cam/{}/whep", stored.id())
        );
        assert_eq!(
            grant.hls_url,
            format!("{PUBLIC_URL}/cam/{}/index.m3u8", stored.id())
        );
        assert_eq!(grant.status.state, StreamState::Offline);
        assert!(!format!("{grant:?}").contains(&grant.token));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn any_action_but_read_is_invalid_on_action() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));

        for action in ["playback", "READ", "", "write"] {
            match usecase(&repository, Arc::new(FixedClock::default()))
                .handle(&owner(company_id), request(stored.id(), action))
                .await
            {
                Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                    assert_eq!(field, "action");
                    assert_eq!(message, "Ação inválida.");
                }
                other => panic!("{action}: expected invalid, got {:?}", other.err()),
            }
        }
    }

    #[tokio::test]
    async fn needs_camera_watch() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));

        assert!(matches!(
            usecase(&repository, Arc::new(FixedClock::default()))
                .handle(
                    &restricted(company_id, &["camera:read"]),
                    request(stored.id(), "read")
                )
                .await,
            Err(UseCaseError::Forbidden("camera:watch"))
        ));
    }

    #[tokio::test]
    async fn an_integration_key_is_refused_even_holding_camera_watch() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));

        assert!(matches!(
            usecase(&repository, Arc::new(FixedClock::default()))
                .handle(
                    &integration(company_id, &["camera:watch"]),
                    request(stored.id(), "read")
                )
                .await,
            Err(UseCaseError::Forbidden("integration_key"))
        ));
    }

    #[tokio::test]
    async fn the_assistant_never_gets_a_viewer_token() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));
        let actor = owner(company_id).with_assistant_connection(Uuid::now_v7());

        assert!(matches!(
            usecase(&repository, Arc::new(FixedClock::default()))
                .handle(&actor, request(stored.id(), "read"))
                .await,
            Err(UseCaseError::Forbidden("assistant"))
        ));
    }

    #[tokio::test]
    async fn a_camera_of_another_company_or_removed_is_not_found() {
        let company_id = Uuid::now_v7();
        let foreign = camera(Uuid::now_v7(), "Portaria");
        let mut removed = camera(company_id, "Silo");
        removed.remove(shared_kernel::now());
        let repository = Arc::new(FakeCameraRepository::with(vec![
            foreign.clone(),
            removed.clone(),
        ]));

        for id in [foreign.id(), removed.id()] {
            assert!(matches!(
                usecase(&repository, Arc::new(FixedClock::default()))
                    .handle(&owner(company_id), request(id, "read"))
                    .await,
                Err(UseCaseError::NotFound("camera"))
            ));
        }
    }
}
