use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, camera_json, name_in_use, require_member};
use crate::application::repositories::traits::camera_repository::CameraRepository;
use crate::enterprise::entities::camera::Camera;

pub struct UpdateCameraRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub location: Option<Option<String>>,
    pub retention_days: Option<i64>,
}

pub struct UpdateCameraResponse {
    pub data: Camera,
}

pub struct UpdateCameraUseCase {
    camera_repository: Arc<dyn CameraRepository>,
}

impl UpdateCameraUseCase {
    pub fn new(camera_repository: Arc<dyn CameraRepository>) -> Self {
        Self { camera_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateCameraRequest,
    ) -> Result<UpdateCameraResponse, UseCaseError> {
        require_member(actor, "camera:update")?;

        let before = self
            .camera_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("camera"))?;
        let mut camera = before.clone();
        if let Some(name) = &request.name {
            camera.rename(name)?;
        }
        if let Some(location) = &request.location {
            camera.relocate(location.as_deref())?;
        }
        if let Some(days) = request.retention_days {
            camera.keep_recordings_for(days)?;
        }
        if camera == before {
            return Ok(UpdateCameraResponse { data: camera });
        }

        if camera.name() != before.name()
            && self
                .camera_repository
                .name_taken(actor.company_id(), camera.name(), Some(camera.id()))
                .await?
        {
            return Err(name_in_use());
        }

        let action = ActionPerformed::new(actor, "monitoring.camera.update", "camera", camera.id())
            .before(camera_json(&before))
            .after(camera_json(&camera))
            .personal_fields(PERSONAL_FIELDS);
        self.camera_repository.update(&camera, &action).await?;

        Ok(UpdateCameraResponse { data: camera })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::camera_repository::FakeCameraRepository;
    use crate::application::usecases::fixtures::{camera, owner, restricted};

    fn request(id: Uuid) -> UpdateCameraRequest {
        UpdateCameraRequest {
            id,
            name: None,
            location: None,
            retention_days: None,
        }
    }

    #[tokio::test]
    async fn changes_only_the_fields_sent_and_audits_before_and_after() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));

        let camera = UpdateCameraUseCase::new(repository.clone())
            .handle(
                &restricted(company_id, &["camera:update"]),
                UpdateCameraRequest {
                    location: Some(Some(" Silo 3 ".to_string())),
                    retention_days: Some(14),
                    ..request(stored.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(camera.name(), "Portaria");
        assert_eq!(camera.location(), Some("Silo 3"));
        assert_eq!(camera.retention_days(), 14);
        assert_eq!(repository.stored(stored.id()).unwrap().retention_days(), 14);
        let action = &repository.actions()[0];
        assert_eq!(action.action, "monitoring.camera.update");
        assert_eq!(action.before.as_ref().unwrap()["retention_days"], 7);
        assert_eq!(action.after.as_ref().unwrap()["location"], "Silo 3");
        assert_eq!(action.personal_fields, ["/location"]);
    }

    #[tokio::test]
    async fn a_null_location_clears_it() {
        let company_id = Uuid::now_v7();
        let mut stored = camera(company_id, "Portaria");
        stored.relocate(Some("Silo")).unwrap();
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));

        let camera = UpdateCameraUseCase::new(repository)
            .handle(
                &owner(company_id),
                UpdateCameraRequest {
                    location: Some(None),
                    ..request(stored.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(camera.location(), None);
    }

    #[tokio::test]
    async fn a_change_of_nothing_writes_nothing() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));

        UpdateCameraUseCase::new(repository.clone())
            .handle(
                &owner(company_id),
                UpdateCameraRequest {
                    name: Some(" Portaria ".to_string()),
                    retention_days: Some(7),
                    ..request(stored.id())
                },
            )
            .await
            .unwrap();

        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_a_name_in_use_by_another_camera() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![
            stored.clone(),
            camera(company_id, "Silo"),
        ]));

        assert!(matches!(
            UpdateCameraUseCase::new(repository.clone())
                .handle(
                    &owner(company_id),
                    UpdateCameraRequest {
                        name: Some("Silo".to_string()),
                        ..request(stored.id())
                    }
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "camera_name_in_use",
                ..
            })
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_an_invalid_retention() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));

        assert!(matches!(
            UpdateCameraUseCase::new(repository)
                .handle(
                    &owner(company_id),
                    UpdateCameraRequest {
                        retention_days: Some(0),
                        ..request(stored.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "retention_days",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn needs_camera_update_and_finds_only_the_company_cameras() {
        let company_id = Uuid::now_v7();
        let foreign = camera(Uuid::now_v7(), "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![foreign.clone()]));
        let usecase = UpdateCameraUseCase::new(repository);

        assert!(matches!(
            usecase
                .handle(
                    &restricted(company_id, &["camera:read"]),
                    request(foreign.id())
                )
                .await,
            Err(UseCaseError::Forbidden("camera:update"))
        ));
        assert!(matches!(
            usecase
                .handle(&owner(company_id), request(foreign.id()))
                .await,
            Err(UseCaseError::NotFound("camera"))
        ));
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
            UpdateCameraUseCase::new(repository.clone())
                .handle(
                    &actor,
                    UpdateCameraRequest {
                        id: stored.id(),
                        name: Some("Silo".to_string()),
                        location: None,
                        retention_days: None
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("integration_key"))
        ));
        assert!(repository.actions().is_empty());
    }
}
