use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PublishEndpoint, PublishUrls, kick_best_effort, require_member};
use crate::application::gateways::media_server::MediaServer;
use crate::application::ports::clock::Clock;
use crate::application::repositories::traits::camera_repository::CameraRepository;
use crate::application::usecases::random_secret;
use crate::enterprise::entities::camera::Camera;

pub struct RotateCameraKeyRequest {
    pub id: Uuid,
}

pub struct RotateCameraKeyResponse {
    pub data: Camera,
    pub publish: PublishUrls,
}

pub struct RotateCameraKeyUseCase {
    camera_repository: Arc<dyn CameraRepository>,
    media_server: Arc<dyn MediaServer>,
    endpoint: PublishEndpoint,
    clock: Arc<dyn Clock>,
}

impl RotateCameraKeyUseCase {
    pub fn new(
        camera_repository: Arc<dyn CameraRepository>,
        media_server: Arc<dyn MediaServer>,
        endpoint: PublishEndpoint,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            camera_repository,
            media_server,
            endpoint,
            clock,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RotateCameraKeyRequest,
    ) -> Result<RotateCameraKeyResponse, UseCaseError> {
        require_member(actor, "camera:update")?;

        let mut camera = self
            .camera_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("camera"))?;
        let secret = random_secret()?;
        let previous_hash = camera.publish_secret_hash().clone();
        camera.rotate_key(&secret, self.clock.now());

        let action =
            ActionPerformed::new(actor, "monitoring.camera.rotate_key", "camera", camera.id())
                .after(json!({ "secret_rotated_at": camera.secret_rotated_at() }));
        self.camera_repository
            .rotate_key(&camera, &previous_hash, &action)
            .await?;

        kick_best_effort(self.media_server.as_ref(), camera.id(), "rotate_key").await;

        Ok(RotateCameraKeyResponse {
            publish: self.endpoint.urls(camera.id(), &secret),
            data: camera,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::*;
    use crate::application::gateways::fakes::media_server::FakeMediaServer;
    use crate::application::ports::fakes::clock::FixedClock;
    use crate::application::repositories::fakes::camera_repository::FakeCameraRepository;
    use crate::application::usecases::fixtures::{camera, endpoint, owner, restricted, secret};

    fn usecase(
        repository: &Arc<FakeCameraRepository>,
        media_server: &Arc<FakeMediaServer>,
        clock: Arc<FixedClock>,
    ) -> RotateCameraKeyUseCase {
        RotateCameraKeyUseCase::new(repository.clone(), media_server.clone(), endpoint(), clock)
    }

    #[tokio::test]
    async fn the_old_secret_stops_matching_and_the_new_one_is_shown_once() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));
        let media_server = Arc::new(FakeMediaServer::default());
        let clock = Arc::new(FixedClock::at(stored.created_at() + TimeDelta::hours(1)));

        let response = usecase(&repository, &media_server, clock.clone())
            .handle(
                &restricted(company_id, &["camera:update"]),
                RotateCameraKeyRequest { id: stored.id() },
            )
            .await
            .unwrap();

        let saved = repository.stored(stored.id()).unwrap();
        let new_secret = response.publish.url.rsplit_once("pass=").unwrap().1;
        assert!(!saved.credential_matches(secret(1).as_str()));
        assert!(saved.credential_matches(new_secret));
        assert_eq!(saved.secret_rotated_at(), clock.now());
        assert_eq!(media_server.kicked(), vec![stored.id()]);
    }

    #[tokio::test]
    async fn audits_only_the_rotation_time() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));
        let actor = owner(company_id);

        let response = usecase(
            &repository,
            &Arc::new(FakeMediaServer::default()),
            Arc::new(FixedClock::default()),
        )
        .handle(&actor, RotateCameraKeyRequest { id: stored.id() })
        .await
        .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.action, "monitoring.camera.rotate_key");
        assert_eq!(action.actor, *actor.caller().kind());
        assert!(action.subject_ids.is_empty());
        let after = action.after.as_ref().unwrap();
        assert_eq!(after.as_object().unwrap().len(), 1);
        assert!(after.get("secret_rotated_at").is_some());
        let audited = serde_json::to_string(action).unwrap();
        assert!(!audited.contains(response.publish.url.rsplit_once("pass=").unwrap().1));
        assert!(!audited.contains(response.data.publish_secret_hash().as_str()));
    }

    #[tokio::test]
    async fn a_failing_kick_still_rotates_the_key() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));

        let result = usecase(
            &repository,
            &Arc::new(FakeMediaServer::failing()),
            Arc::new(FixedClock::default()),
        )
        .handle(
            &owner(company_id),
            RotateCameraKeyRequest { id: stored.id() },
        )
        .await;

        assert!(result.is_ok());
        assert!(
            !repository
                .stored(stored.id())
                .unwrap()
                .credential_matches(secret(1).as_str())
        );
    }

    #[tokio::test]
    async fn needs_camera_update_and_a_camera_of_the_company() {
        let company_id = Uuid::now_v7();
        let foreign = camera(Uuid::now_v7(), "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![foreign.clone()]));
        let media_server = Arc::new(FakeMediaServer::default());
        let usecase = usecase(&repository, &media_server, Arc::new(FixedClock::default()));

        assert!(matches!(
            usecase
                .handle(
                    &restricted(company_id, &["camera:read"]),
                    RotateCameraKeyRequest { id: foreign.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("camera:update"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &owner(company_id),
                    RotateCameraKeyRequest { id: foreign.id() }
                )
                .await,
            Err(UseCaseError::NotFound("camera"))
        ));
        assert!(media_server.kicked().is_empty());
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn an_integration_key_holding_the_permission_is_refused() {
        let company_id = uuid::Uuid::now_v7();
        let stored = crate::application::usecases::fixtures::camera(company_id, "Portaria");
        let repository = std::sync::Arc::new(
            crate::application::repositories::fakes::camera_repository::FakeCameraRepository::with(
                vec![stored.clone()],
            ),
        );
        let actor =
            crate::application::usecases::fixtures::integration(company_id, &["camera:update"]);

        assert!(matches!(
            RotateCameraKeyUseCase::new(
                repository.clone(),
                Arc::new(
                    crate::application::gateways::fakes::media_server::FakeMediaServer::default()
                ),
                crate::application::usecases::fixtures::endpoint(),
                Arc::new(crate::application::ports::fakes::clock::FixedClock::default())
            )
            .handle(&actor, RotateCameraKeyRequest { id: stored.id() })
            .await,
            Err(UseCaseError::Forbidden("integration_key"))
        ));
        assert!(repository.actions().is_empty());
    }
}
