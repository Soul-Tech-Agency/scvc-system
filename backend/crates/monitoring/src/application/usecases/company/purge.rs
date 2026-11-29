use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::camera_repository::{
    CameraRepository, CompanyCounts,
};
use crate::application::usecases::require_system;

pub struct PurgeCompanyRequest {
    pub inbox: InboxEntry,
}

pub struct PurgeCompanyResponse {
    pub data: CompanyCounts,
}

pub struct PurgeCompanyUseCase {
    camera_repository: Arc<dyn CameraRepository>,
}

impl PurgeCompanyUseCase {
    pub fn new(camera_repository: Arc<dyn CameraRepository>) -> Self {
        Self { camera_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeCompanyRequest,
    ) -> Result<PurgeCompanyResponse, UseCaseError> {
        require_system(actor.caller())?;

        let counts = self
            .camera_repository
            .counts_of_company(actor.company_id())
            .await?;
        let action = ActionPerformed::new(
            actor,
            "monitoring.company_purged",
            "company",
            actor.company_id(),
        )
        .after(json!({ "cameras": counts.cameras, "stream_events": counts.stream_events }));
        self.camera_repository
            .purge_company(actor.company_id(), &action, &request.inbox)
            .await?;

        Ok(PurgeCompanyResponse { data: counts })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::camera_repository::FakeCameraRepository;
    use crate::application::usecases::fixtures::camera;
    use crate::enterprise::entities::stream_event::StreamEvent;

    fn entry() -> InboxEntry {
        InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "monitoring.CompanyPurged",
        }
    }

    #[tokio::test]
    async fn deletes_the_company_cameras_and_events_with_one_action_of_counts() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let foreign = camera(Uuid::now_v7(), "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![
            stored.clone(),
            foreign.clone(),
        ]));
        repository.add_event(StreamEvent::stopped(
            company_id,
            stored.id(),
            false,
            shared_kernel::now(),
        ));
        let inbox = entry();

        let counts = PurgeCompanyUseCase::new(repository.clone())
            .handle(
                &Actor::system(None, company_id),
                PurgeCompanyRequest { inbox },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(
            counts,
            CompanyCounts {
                cameras: 1,
                stream_events: 1
            }
        );
        assert!(repository.stored(stored.id()).is_none());
        assert!(repository.stored(foreign.id()).is_some());
        assert!(repository.events().is_empty());
        assert!(repository.inbox_contains(&inbox));
        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "monitoring.company_purged");
        assert_eq!(
            actions[0].after.as_ref().unwrap(),
            &json!({ "cameras": 1, "stream_events": 1 })
        );
    }

    #[tokio::test]
    async fn a_company_without_cameras_writes_no_action() {
        let repository = Arc::new(FakeCameraRepository::default());

        PurgeCompanyUseCase::new(repository.clone())
            .handle(
                &Actor::system(None, Uuid::now_v7()),
                PurgeCompanyRequest { inbox: entry() },
            )
            .await
            .unwrap();

        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        assert!(matches!(
            PurgeCompanyUseCase::new(Arc::new(FakeCameraRepository::default()))
                .handle(
                    &crate::application::usecases::fixtures::owner(Uuid::now_v7()),
                    PurgeCompanyRequest { inbox: entry() }
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
