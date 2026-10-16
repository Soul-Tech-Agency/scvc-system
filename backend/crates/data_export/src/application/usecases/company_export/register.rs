use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ENTITY, require_system};
use crate::application::repositories::traits::company_export_repository::CompanyExportRepository;
use crate::enterprise::entities::company_export::{CompanyExport, NewCompanyExport};

pub struct RegisterCompanyExportRequest {
    pub purge_request_id: Uuid,
    pub company_name: String,
    pub requested_by: Uuid,
    pub owner_ids: Vec<Uuid>,
    pub inbox: InboxEntry,
}

pub struct RegisterCompanyExportResponse {
    pub data: Option<CompanyExport>,
}

pub struct RegisterCompanyExportUseCase {
    company_export_repository: Arc<dyn CompanyExportRepository>,
}

impl RegisterCompanyExportUseCase {
    pub fn new(company_export_repository: Arc<dyn CompanyExportRepository>) -> Self {
        Self {
            company_export_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterCompanyExportRequest,
    ) -> Result<RegisterCompanyExportResponse, UseCaseError> {
        require_system(actor)?;

        let export = CompanyExport::new(NewCompanyExport {
            company_id: actor.company_id(),
            purge_request_id: request.purge_request_id,
            company_name: request.company_name,
            requested_by: request.requested_by,
            owner_ids: request.owner_ids,
        })?;
        let action = ActionPerformed::new(
            actor,
            "data_export.company_export.register",
            ENTITY,
            export.id(),
        )
        .after(json!({
            "id": export.id(),
            "company_id": export.company_id(),
            "purge_request_id": export.purge_request_id(),
            "company_name": export.company_name(),
            "requested_by": export.requested_by(),
            "owner_ids": export.owner_ids(),
            "status": export.status().as_str(),
            "attempts": export.attempts(),
        }))
        .subject_ids([export.requested_by()]);

        let registered = self
            .company_export_repository
            .register(&export, &action, &request.inbox)
            .await?;

        Ok(RegisterCompanyExportResponse {
            data: registered.then_some(export),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::company_export_repository::FakeCompanyExportRepository;
    use crate::application::usecases::company_export::fixtures::inbox;
    use crate::enterprise::value_objects::company_export::export_status::ExportStatus;

    const SUBSCRIBER: &str = "data_export.CompanyExportRequested";

    fn request(purge_request_id: Uuid, requested_by: Uuid) -> RegisterCompanyExportRequest {
        RegisterCompanyExportRequest {
            purge_request_id,
            company_name: "Fazenda Santa Rita".to_string(),
            requested_by,
            owner_ids: vec![requested_by],
            inbox: inbox(SUBSCRIBER),
        }
    }

    #[tokio::test]
    async fn registers_the_export_building_for_the_company_of_the_event() {
        let repository = Arc::new(FakeCompanyExportRepository::default());
        let (company_id, purge_request_id, requested_by) =
            (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let request = request(purge_request_id, requested_by);
        let entry = request.inbox;

        let export = RegisterCompanyExportUseCase::new(repository.clone())
            .handle(&Actor::system(None, company_id), request)
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(export.company_id(), company_id);
        assert_eq!(export.purge_request_id(), purge_request_id);
        assert_eq!(export.company_name(), "Fazenda Santa Rita");
        assert_eq!(export.requested_by(), requested_by);
        assert_eq!(export.owner_ids(), [requested_by]);
        assert_eq!(export.status(), ExportStatus::Building);
        assert_eq!(export.attempts(), 0);
        assert_eq!(repository.all(), [export]);
        assert!(repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn records_the_register_action_with_the_requester_as_subject() {
        let repository = Arc::new(FakeCompanyExportRepository::default());
        let (company_id, requested_by) = (Uuid::now_v7(), Uuid::now_v7());

        let export = RegisterCompanyExportUseCase::new(repository.clone())
            .handle(
                &Actor::system(None, company_id),
                request(Uuid::now_v7(), requested_by),
            )
            .await
            .unwrap()
            .data
            .unwrap();

        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "data_export.company_export.register");
        assert_eq!(actions[0].entity, "company_export");
        assert_eq!(actions[0].entity_id, export.id());
        assert_eq!(actions[0].company_id, Some(company_id));
        assert_eq!(actions[0].before, None);
        assert_eq!(actions[0].subject_ids, [requested_by]);
        let after = actions[0].after.as_ref().unwrap();
        assert_eq!(after["status"], "building");
        assert_eq!(after["attempts"], 0);
    }

    #[tokio::test]
    async fn the_same_event_delivered_again_creates_nothing() {
        let repository = Arc::new(FakeCompanyExportRepository::default());
        let usecase = RegisterCompanyExportUseCase::new(repository.clone());
        let actor = Actor::system(None, Uuid::now_v7());
        let first = request(Uuid::now_v7(), Uuid::now_v7());
        let again = RegisterCompanyExportRequest {
            purge_request_id: first.purge_request_id,
            company_name: first.company_name.clone(),
            requested_by: first.requested_by,
            owner_ids: first.owner_ids.clone(),
            inbox: InboxEntry {
                event_id: first.inbox.event_id,
                subscriber: SUBSCRIBER,
            },
        };
        usecase.handle(&actor, first).await.unwrap();

        let response = usecase.handle(&actor, again).await.unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 1);
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn another_event_of_the_same_purge_request_creates_nothing_but_is_recorded() {
        let repository = Arc::new(FakeCompanyExportRepository::default());
        let usecase = RegisterCompanyExportUseCase::new(repository.clone());
        let actor = Actor::system(None, Uuid::now_v7());
        let purge_request_id = Uuid::now_v7();
        usecase
            .handle(&actor, request(purge_request_id, Uuid::now_v7()))
            .await
            .unwrap();
        let second = request(purge_request_id, Uuid::now_v7());
        let entry = second.inbox;

        let response = usecase.handle(&actor, second).await.unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 1);
        assert_eq!(repository.actions().len(), 1);
        assert!(repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn rejects_a_blank_company_name_without_saving() {
        let repository = Arc::new(FakeCompanyExportRepository::default());
        let mut request = request(Uuid::now_v7(), Uuid::now_v7());
        request.company_name = " ".to_string();

        let result = RegisterCompanyExportUseCase::new(repository.clone())
            .handle(&Actor::system(None, Uuid::now_v7()), request)
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "company_name",
                ..
            }))
        ));
        assert!(repository.all().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_registers_an_export() {
        let repository = Arc::new(FakeCompanyExportRepository::default());
        let usecase = RegisterCompanyExportUseCase::new(repository.clone());
        let company_id = Uuid::now_v7();
        let owner = Actor::user(None, Uuid::now_v7(), company_id, true, BTreeSet::new());
        let key = Actor::integration(None, Uuid::now_v7(), company_id, BTreeSet::new());

        for actor in [owner, key] {
            let result = usecase
                .handle(&actor, request(Uuid::now_v7(), Uuid::now_v7()))
                .await;

            assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
        }
        assert!(repository.all().is_empty());
    }
}
