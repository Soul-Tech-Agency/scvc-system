use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::gateways::media_server::MediaServer;
use crate::application::ports::clock::Clock;
use crate::application::repositories::traits::camera_repository::CameraRepository;
use crate::application::usecases::camera::kick_best_effort;
use crate::application::usecases::require_system;

pub struct RemoveCompanyCamerasRequest {
    pub inbox: InboxEntry,
}

pub struct RemoveCompanyCamerasResponse {
    pub data: Vec<Uuid>,
}

pub struct RemoveCompanyCamerasUseCase {
    camera_repository: Arc<dyn CameraRepository>,
    media_server: Option<Arc<dyn MediaServer>>,
    clock: Arc<dyn Clock>,
}

impl RemoveCompanyCamerasUseCase {
    pub fn new(
        camera_repository: Arc<dyn CameraRepository>,
        media_server: Option<Arc<dyn MediaServer>>,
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
        request: RemoveCompanyCamerasRequest,
    ) -> Result<RemoveCompanyCamerasResponse, UseCaseError> {
        require_system(actor.caller())?;

        let ids = self
            .camera_repository
            .active_ids(actor.company_id())
            .await?;
        if ids.is_empty() {
            self.camera_repository.record_inbox(&request.inbox).await?;
            return Ok(RemoveCompanyCamerasResponse { data: ids });
        }

        let action = |removed: u64| {
            ActionPerformed::new(
                actor,
                "monitoring.company_removed",
                "company",
                actor.company_id(),
            )
            .after(json!({ "cameras": removed }))
        };
        let removed = self
            .camera_repository
            .remove_all(
                actor.company_id(),
                &ids,
                self.clock.now(),
                &action,
                &request.inbox,
            )
            .await?;
        if removed.is_none() {
            return Ok(RemoveCompanyCamerasResponse { data: Vec::new() });
        }

        if let Some(media_server) = &self.media_server {
            for id in &ids {
                kick_best_effort(media_server.as_ref(), *id, "company_removed").await;
            }
        }
        Ok(RemoveCompanyCamerasResponse { data: ids })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::gateways::fakes::media_server::FakeMediaServer;
    use crate::application::ports::fakes::clock::FixedClock;
    use crate::application::repositories::fakes::camera_repository::FakeCameraRepository;
    use crate::application::usecases::fixtures::camera;

    fn entry() -> InboxEntry {
        InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "monitoring.CompanyRemoved",
        }
    }

    #[tokio::test]
    async fn with_cameras_off_removes_them_without_calling_the_media_server() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let foreign = camera(Uuid::now_v7(), "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![
            stored.clone(),
            foreign.clone(),
        ]));

        let response = RemoveCompanyCamerasUseCase::new(
            repository.clone(),
            None,
            Arc::new(FixedClock::default()),
        )
        .handle(
            &Actor::system(None, company_id),
            RemoveCompanyCamerasRequest { inbox: entry() },
        )
        .await
        .unwrap();

        assert_eq!(response.data, vec![stored.id()]);
        assert!(repository.stored(stored.id()).unwrap().is_removed());
        assert!(!repository.stored(foreign.id()).unwrap().is_removed());
        let action = &repository.actions()[0];
        assert_eq!(action.action, "monitoring.company_removed");
        assert_eq!(action.after.as_ref().unwrap()["cameras"], 1);
    }

    #[tokio::test]
    async fn with_cameras_on_kicks_each_after_the_commit() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));
        let media_server = Arc::new(FakeMediaServer::default());

        RemoveCompanyCamerasUseCase::new(
            repository.clone(),
            Some(media_server.clone()),
            Arc::new(FixedClock::default()),
        )
        .handle(
            &Actor::system(None, company_id),
            RemoveCompanyCamerasRequest { inbox: entry() },
        )
        .await
        .unwrap();

        assert_eq!(media_server.kicked(), vec![stored.id()]);
    }

    #[tokio::test]
    async fn a_failing_media_server_still_acknowledges_the_message() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));
        let inbox = entry();

        let result = RemoveCompanyCamerasUseCase::new(
            repository.clone(),
            Some(Arc::new(FakeMediaServer::failing())),
            Arc::new(FixedClock::default()),
        )
        .handle(
            &Actor::system(None, company_id),
            RemoveCompanyCamerasRequest { inbox },
        )
        .await;

        assert!(result.is_ok());
        assert!(repository.inbox_contains(&inbox));
        assert!(repository.stored(stored.id()).unwrap().is_removed());
    }

    #[tokio::test]
    async fn a_repeated_message_removes_and_kicks_nothing_more() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeCameraRepository::with(vec![camera(
            company_id, "Portaria",
        )]));
        let media_server = Arc::new(FakeMediaServer::default());
        let usecase = RemoveCompanyCamerasUseCase::new(
            repository.clone(),
            Some(media_server.clone()),
            Arc::new(FixedClock::default()),
        );
        let inbox = entry();

        usecase
            .handle(
                &Actor::system(None, company_id),
                RemoveCompanyCamerasRequest { inbox },
            )
            .await
            .unwrap();
        repository
            .register(
                &camera(company_id, "Silo"),
                &repository.actions()[0].clone(),
            )
            .await
            .unwrap();
        let again = usecase
            .handle(
                &Actor::system(None, company_id),
                RemoveCompanyCamerasRequest { inbox },
            )
            .await
            .unwrap();

        assert!(again.data.is_empty());
        assert_eq!(media_server.kicked().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let company_id = Uuid::now_v7();
        let usecase = RemoveCompanyCamerasUseCase::new(
            Arc::new(FakeCameraRepository::default()),
            None,
            Arc::new(FixedClock::default()),
        );

        assert!(matches!(
            usecase
                .handle(
                    &crate::application::usecases::fixtures::restricted(
                        company_id,
                        &["camera:delete"]
                    ),
                    RemoveCompanyCamerasRequest { inbox: entry() }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
