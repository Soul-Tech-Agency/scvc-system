use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, camera_json, kick_best_effort, require_member};
use crate::application::gateways::media_server::MediaServer;
use crate::application::ports::clock::Clock;
use crate::application::repositories::traits::camera_repository::CameraRepository;
use crate::enterprise::entities::camera::Camera;

pub struct RemoveCameraRequest {
    pub id: Uuid,
}

pub struct RemoveCameraResponse {
    pub data: Camera,
}

pub struct RemoveCameraUseCase {
    camera_repository: Arc<dyn CameraRepository>,
    media_server: Arc<dyn MediaServer>,
    clock: Arc<dyn Clock>,
}

impl RemoveCameraUseCase {
    pub fn new(
        camera_repository: Arc<dyn CameraRepository>,
        media_server: Arc<dyn MediaServer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            camera_repository,
            media_server,
            clock,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveCameraRequest,
    ) -> Result<RemoveCameraResponse, UseCaseError> {
        require_member(actor, "camera:delete")?;

        let before = self
            .camera_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("camera"))?;
        let mut camera = before.clone();
        camera.remove(self.clock.now());

        let action = ActionPerformed::new(actor, "monitoring.camera.remove", "camera", camera.id())
            .before(camera_json(&before))
            .after(camera_json(&camera))
            .personal_fields(PERSONAL_FIELDS);
        self.camera_repository.remove(&camera, &action).await?;

        kick_best_effort(self.media_server.as_ref(), camera.id(), "remove").await;

        Ok(RemoveCameraResponse { data: camera })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::gateways::fakes::media_server::FakeMediaServer;
    use crate::application::ports::fakes::clock::FixedClock;
    use crate::application::repositories::fakes::camera_repository::FakeCameraRepository;
    use crate::application::usecases::fixtures::{camera, owner, restricted, secret};

    #[tokio::test]
    async fn removes_the_camera_audits_it_and_kicks_its_publisher() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));
        let media_server = Arc::new(FakeMediaServer::default());
        let clock = Arc::new(FixedClock::default());

        let camera =
            RemoveCameraUseCase::new(repository.clone(), media_server.clone(), clock.clone())
                .handle(
                    &restricted(company_id, &["camera:delete"]),
                    RemoveCameraRequest { id: stored.id() },
                )
                .await
                .unwrap()
                .data;

        assert_eq!(camera.deleted_at(), Some(clock.now()));
        let saved = repository.stored(stored.id()).unwrap();
        assert!(saved.is_removed());
        assert!(saved.credential_matches(secret(1).as_str()));
        assert_eq!(repository.actions()[0].action, "monitoring.camera.remove");
        assert_eq!(media_server.kicked(), vec![stored.id()]);
    }

    #[tokio::test]
    async fn a_failing_kick_still_removes() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));

        RemoveCameraUseCase::new(
            repository.clone(),
            Arc::new(FakeMediaServer::failing()),
            Arc::new(FixedClock::default()),
        )
        .handle(&owner(company_id), RemoveCameraRequest { id: stored.id() })
        .await
        .unwrap();

        assert!(repository.stored(stored.id()).unwrap().is_removed());
    }

    #[tokio::test]
    async fn needs_camera_delete_and_a_camera_of_the_company() {
        let company_id = Uuid::now_v7();
        let foreign = camera(Uuid::now_v7(), "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![foreign.clone()]));
        let usecase = RemoveCameraUseCase::new(
            repository.clone(),
            Arc::new(FakeMediaServer::default()),
            Arc::new(FixedClock::default()),
        );

        assert!(matches!(
            usecase
                .handle(
                    &restricted(company_id, &["camera:update"]),
                    RemoveCameraRequest { id: foreign.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("camera:delete"))
        ));
        assert!(matches!(
            usecase
                .handle(&owner(company_id), RemoveCameraRequest { id: foreign.id() })
                .await,
            Err(UseCaseError::NotFound("camera"))
        ));
        assert!(!repository.stored(foreign.id()).unwrap().is_removed());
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
            crate::application::usecases::fixtures::integration(company_id, &["camera:delete"]);

        assert!(matches!(
            RemoveCameraUseCase::new(
                repository.clone(),
                Arc::new(
                    crate::application::gateways::fakes::media_server::FakeMediaServer::default()
                ),
                Arc::new(crate::application::ports::fakes::clock::FixedClock::default())
            )
            .handle(&actor, RemoveCameraRequest { id: stored.id() })
            .await,
            Err(UseCaseError::Forbidden("integration_key"))
        ));
        assert!(repository.actions().is_empty());
    }
}
