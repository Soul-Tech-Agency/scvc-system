use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{
    PERSONAL_FIELDS, PublishEndpoint, PublishUrls, camera_json, name_in_use, require_member,
};
use crate::application::ports::clock::Clock;
use crate::application::repositories::traits::camera_repository::CameraRepository;
use crate::application::usecases::random_secret;
use crate::enterprise::entities::camera::Camera;

pub struct RegisterCameraRequest {
    pub name: String,
    pub location: Option<String>,
    pub retention_days: Option<i64>,
}

pub struct RegisterCameraResponse {
    pub data: Camera,
    pub publish: PublishUrls,
}

pub struct RegisterCameraUseCase {
    camera_repository: Arc<dyn CameraRepository>,
    endpoint: PublishEndpoint,
    clock: Arc<dyn Clock>,
}

impl RegisterCameraUseCase {
    pub fn new(
        camera_repository: Arc<dyn CameraRepository>,
        endpoint: PublishEndpoint,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            camera_repository,
            endpoint,
            clock,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterCameraRequest,
    ) -> Result<RegisterCameraResponse, UseCaseError> {
        require_member(actor, "camera:create")?;

        let secret = random_secret()?;
        let camera = Camera::new(
            actor.company_id(),
            &request.name,
            request.location.as_deref(),
            request.retention_days,
            &secret,
            self.clock.now(),
        )?;

        if self
            .camera_repository
            .name_taken(actor.company_id(), camera.name(), None)
            .await?
        {
            return Err(name_in_use());
        }

        let action =
            ActionPerformed::new(actor, "monitoring.camera.register", "camera", camera.id())
                .after(camera_json(&camera))
                .personal_fields(PERSONAL_FIELDS);
        self.camera_repository.register(&camera, &action).await?;

        Ok(RegisterCameraResponse {
            publish: self.endpoint.urls(camera.id(), &secret),
            data: camera,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::clock::FixedClock;
    use crate::application::repositories::fakes::camera_repository::FakeCameraRepository;
    use crate::application::usecases::fixtures::{
        RTMP_URL, camera, endpoint, integration, owner, restricted,
    };
    use crate::enterprise::value_objects::camera_stream::StreamState;

    fn request(name: &str) -> RegisterCameraRequest {
        RegisterCameraRequest {
            name: name.to_string(),
            location: Some("Silo 2".to_string()),
            retention_days: None,
        }
    }

    fn usecase(repository: &Arc<FakeCameraRepository>) -> RegisterCameraUseCase {
        RegisterCameraUseCase::new(
            repository.clone(),
            endpoint(),
            Arc::new(FixedClock::default()),
        )
    }

    fn secret_of(url: &str) -> &str {
        url.rsplit_once("pass=").unwrap().1
    }

    #[tokio::test]
    async fn registers_a_camera_and_shows_its_publish_urls_once() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeCameraRepository::default());

        let response = usecase(&repository)
            .handle(&owner(company_id), request(" Portaria "))
            .await
            .unwrap();

        let camera = &response.data;
        assert_eq!(camera.company_id(), company_id);
        assert_eq!(camera.name(), "Portaria");
        assert_eq!(camera.location(), Some("Silo 2"));
        assert_eq!(camera.retention_days(), 7);
        assert_eq!(camera.status().state, StreamState::Offline);
        assert_eq!(camera.secret_rotated_at(), camera.created_at());
        let secret = secret_of(&response.publish.url);
        assert_eq!(secret.len(), 43);
        assert!(camera.credential_matches(secret));
        assert!(
            response
                .publish
                .url
                .starts_with(&format!("{RTMP_URL}/in/{}?user=scvc&pass=", camera.id()))
        );
        assert_eq!(
            response.publish.path_form_url,
            format!("{RTMP_URL}/in/{}/{secret}", camera.id())
        );
        assert!(repository.stored(camera.id()).is_some());
    }

    #[tokio::test]
    async fn audits_the_camera_without_the_secret_and_marks_the_location_personal() {
        let repository = Arc::new(FakeCameraRepository::default());

        let response = usecase(&repository)
            .handle(&owner(Uuid::now_v7()), request("Portaria"))
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.action, "monitoring.camera.register");
        assert_eq!(action.entity_id, response.data.id());
        assert_eq!(action.personal_fields, ["/location"]);
        let audited = serde_json::to_string(action).unwrap();
        assert!(!audited.contains(secret_of(&response.publish.url)));
        assert!(!audited.contains(response.data.publish_secret_hash().as_str()));
        assert!(action.before.is_none());
    }

    #[tokio::test]
    async fn needs_camera_create() {
        let repository = Arc::new(FakeCameraRepository::default());

        assert!(matches!(
            usecase(&repository)
                .handle(
                    &restricted(Uuid::now_v7(), &["camera:read"]),
                    request("Portaria")
                )
                .await,
            Err(UseCaseError::Forbidden("camera:create"))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn a_member_with_camera_create_registers() {
        let repository = Arc::new(FakeCameraRepository::default());

        assert!(
            usecase(&repository)
                .handle(
                    &restricted(Uuid::now_v7(), &["camera:create"]),
                    request("Portaria")
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn an_integration_key_never_registers() {
        let repository = Arc::new(FakeCameraRepository::default());

        assert!(matches!(
            usecase(&repository)
                .handle(&integration(Uuid::now_v7(), &[]), request("Portaria"))
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn rejects_a_name_in_use_in_the_company() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeCameraRepository::with(vec![camera(
            company_id, "Portaria",
        )]));

        match usecase(&repository)
            .handle(&owner(company_id), request(" Portaria"))
            .await
        {
            Err(UseCaseError::Conflict { code, message }) => {
                assert_eq!(code, "camera_name_in_use");
                assert_eq!(
                    message,
                    "Já existe uma câmera com este nome nesta companhia."
                );
            }
            other => panic!("expected a conflict, got {:?}", other.err()),
        }
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn the_name_is_free_in_another_company_and_after_a_removal() {
        let company_id = Uuid::now_v7();
        let mut removed = camera(company_id, "Portaria");
        removed.remove(shared_kernel::now());
        let repository = Arc::new(FakeCameraRepository::with(vec![
            removed,
            camera(Uuid::now_v7(), "Portaria"),
        ]));

        assert!(
            usecase(&repository)
                .handle(&owner(company_id), request("Portaria"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn rejects_invalid_fields() {
        let repository = Arc::new(FakeCameraRepository::default());
        let actor = owner(Uuid::now_v7());

        for (request, field) in [
            (request(" "), "name"),
            (
                RegisterCameraRequest {
                    location: Some("x".repeat(101)),
                    ..request("Portaria")
                },
                "location",
            ),
            (
                RegisterCameraRequest {
                    retention_days: Some(31),
                    ..request("Portaria")
                },
                "retention_days",
            ),
        ] {
            assert!(
                matches!(
                    usecase(&repository).handle(&actor, request).await,
                    Err(UseCaseError::Domain(DomainError::Invalid { field: got, .. })) if got == field
                ),
                "{field}"
            );
        }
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
            crate::application::usecases::fixtures::integration(company_id, &["camera:create"]);

        assert!(matches!(
            RegisterCameraUseCase::new(
                repository.clone(),
                crate::application::usecases::fixtures::endpoint(),
                Arc::new(crate::application::ports::fakes::clock::FixedClock::default())
            )
            .handle(
                &actor,
                RegisterCameraRequest {
                    name: "Silo".to_string(),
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
