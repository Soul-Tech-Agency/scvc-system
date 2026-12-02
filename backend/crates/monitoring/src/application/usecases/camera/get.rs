use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::require_member;
use crate::application::repositories::traits::camera_repository::CameraRepository;
use crate::enterprise::entities::camera::Camera;

pub struct GetCameraRequest {
    pub id: Uuid,
}

pub struct GetCameraResponse {
    pub data: Camera,
}

pub struct GetCameraUseCase {
    camera_repository: Arc<dyn CameraRepository>,
}

impl GetCameraUseCase {
    pub fn new(camera_repository: Arc<dyn CameraRepository>) -> Self {
        Self { camera_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetCameraRequest,
    ) -> Result<GetCameraResponse, UseCaseError> {
        require_member(actor, "camera:read")?;

        let camera = self
            .camera_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("camera"))?;

        Ok(GetCameraResponse { data: camera })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::camera_repository::FakeCameraRepository;
    use crate::application::usecases::fixtures::{camera, owner, restricted};
    use crate::enterprise::entities::stream_event::StreamEvent;
    use crate::enterprise::value_objects::camera_stream::StreamState;

    #[tokio::test]
    async fn gets_a_camera_of_the_company_with_its_derived_status() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));
        let started_at = shared_kernel::now();
        repository.add_event(StreamEvent::started(
            company_id,
            stored.id(),
            Some("H265"),
            true,
            Some("198.51.100.20"),
            started_at,
        ));

        let camera = GetCameraUseCase::new(repository)
            .handle(
                &restricted(company_id, &["camera:read"]),
                GetCameraRequest { id: stored.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(camera.id(), stored.id());
        assert_eq!(camera.status().state, StreamState::Online);
        assert_eq!(camera.status().since, Some(started_at));
        assert_eq!(camera.status().codec.as_deref(), Some("H265"));
        assert!(camera.audio_detected());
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
        let usecase = GetCameraUseCase::new(repository);

        for id in [foreign.id(), removed.id(), Uuid::now_v7()] {
            assert!(matches!(
                usecase
                    .handle(&owner(company_id), GetCameraRequest { id })
                    .await,
                Err(UseCaseError::NotFound("camera"))
            ));
        }
    }

    #[tokio::test]
    async fn needs_camera_read() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let usecase =
            GetCameraUseCase::new(Arc::new(FakeCameraRepository::with(vec![stored.clone()])));

        assert!(matches!(
            usecase
                .handle(
                    &restricted(company_id, &["camera:update"]),
                    GetCameraRequest { id: stored.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("camera:read"))
        ));
    }

    #[tokio::test]
    async fn camera_watch_alone_reads_through_the_implied_camera_read() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let usecase =
            GetCameraUseCase::new(Arc::new(FakeCameraRepository::with(vec![stored.clone()])));

        let response = usecase
            .handle(
                &restricted(company_id, &["camera:watch"]),
                GetCameraRequest { id: stored.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data.id(), stored.id());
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
            crate::application::usecases::fixtures::integration(company_id, &["camera:read"]);

        assert!(matches!(
            GetCameraUseCase::new(repository.clone())
                .handle(&actor, GetCameraRequest { id: stored.id() })
                .await,
            Err(UseCaseError::Forbidden("integration_key"))
        ));
        assert!(repository.actions().is_empty());
    }
}
