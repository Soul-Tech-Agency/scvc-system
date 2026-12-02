use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use super::require_member;
use crate::application::repositories::traits::camera_repository::CameraRepository;
use crate::enterprise::entities::camera::Camera;

pub struct ListCamerasRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListCamerasResponse {
    pub data: Vec<Camera>,
    pub meta: PageMeta,
}

pub struct ListCamerasUseCase {
    camera_repository: Arc<dyn CameraRepository>,
}

impl ListCamerasUseCase {
    pub fn new(camera_repository: Arc<dyn CameraRepository>) -> Self {
        Self { camera_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListCamerasRequest,
    ) -> Result<ListCamerasResponse, UseCaseError> {
        require_member(actor, "camera:read")?;

        let page = PageRequest::new(request.page, request.per_page)?;
        let cameras = self
            .camera_repository
            .list(actor.company_id(), &page)
            .await?;

        Ok(ListCamerasResponse {
            meta: PageMeta::new(&page, cameras.total),
            data: cameras.items,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use shared_kernel::DomainError;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::camera_repository::FakeCameraRepository;
    use crate::application::usecases::fixtures::{camera_at, owner, restricted, secret};

    fn request() -> ListCamerasRequest {
        ListCamerasRequest {
            page: None,
            per_page: None,
        }
    }

    #[tokio::test]
    async fn lists_the_company_cameras_not_removed_newest_first() {
        let company_id = Uuid::now_v7();
        let now = shared_kernel::now();
        let older = camera_at(company_id, "A", &secret(1), now - TimeDelta::hours(1));
        let newer = camera_at(company_id, "B", &secret(1), now);
        let mut removed = camera_at(company_id, "C", &secret(1), now);
        removed.remove(now);
        let foreign = camera_at(Uuid::now_v7(), "D", &secret(1), now);
        let repository = Arc::new(FakeCameraRepository::with(vec![
            older.clone(),
            newer.clone(),
            removed,
            foreign,
        ]));

        let response = ListCamerasUseCase::new(repository)
            .handle(&restricted(company_id, &["camera:read"]), request())
            .await
            .unwrap();

        let ids: Vec<Uuid> = response.data.iter().map(|camera| camera.id()).collect();
        assert_eq!(ids, vec![newer.id(), older.id()]);
        assert_eq!(response.meta.total, 2);
        assert_eq!(response.meta.per_page, 20);
    }

    #[tokio::test]
    async fn needs_camera_read() {
        let usecase = ListCamerasUseCase::new(Arc::new(FakeCameraRepository::default()));

        assert!(matches!(
            usecase
                .handle(&restricted(Uuid::now_v7(), &["camera:update"]), request())
                .await,
            Err(UseCaseError::Forbidden("camera:read"))
        ));
    }

    #[tokio::test]
    async fn camera_watch_alone_lists_through_the_implied_camera_read() {
        let company_id = Uuid::now_v7();
        let stored = camera_at(company_id, "Portaria", &secret(1), shared_kernel::now());
        let usecase =
            ListCamerasUseCase::new(Arc::new(FakeCameraRepository::with(vec![stored.clone()])));

        let response = usecase
            .handle(&restricted(company_id, &["camera:watch"]), request())
            .await
            .unwrap();

        let ids: Vec<Uuid> = response.data.iter().map(|camera| camera.id()).collect();
        assert_eq!(ids, vec![stored.id()]);
    }

    #[tokio::test]
    async fn rejects_an_invalid_page() {
        let usecase = ListCamerasUseCase::new(Arc::new(FakeCameraRepository::default()));

        assert!(matches!(
            usecase
                .handle(
                    &owner(Uuid::now_v7()),
                    ListCamerasRequest {
                        page: Some(0),
                        per_page: None
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid { .. }))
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
            crate::application::usecases::fixtures::integration(company_id, &["camera:read"]);

        assert!(matches!(
            ListCamerasUseCase::new(repository.clone())
                .handle(
                    &actor,
                    ListCamerasRequest {
                        page: None,
                        per_page: None
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("integration_key"))
        ));
        assert!(repository.actions().is_empty());
    }
}
