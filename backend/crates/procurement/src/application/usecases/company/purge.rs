use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::company_data_repository::{
    CompanyDataRepository, CompanyProcurementCounts,
};
use crate::application::usecases::require_system;
use crate::enterprise::entities::quote_file::company_folder;

pub struct PurgeCompanyProcurementRequest {
    pub inbox: InboxEntry,
}

pub struct PurgeCompanyProcurementResponse {
    pub data: Option<CompanyProcurementCounts>,
}

pub struct PurgeCompanyProcurementUseCase {
    company_data: Arc<dyn CompanyDataRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl PurgeCompanyProcurementUseCase {
    pub fn new(
        company_data: Arc<dyn CompanyDataRepository>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            company_data,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeCompanyProcurementRequest,
    ) -> Result<PurgeCompanyProcurementResponse, UseCaseError> {
        require_system(actor)?;

        self.file_storage
            .delete_prefix(&company_folder(actor.company_id()))
            .await?;
        let counts = self.company_data.count(actor.company_id()).await?;
        if counts.is_empty() {
            self.company_data.receive(&request.inbox).await?;
            return Ok(PurgeCompanyProcurementResponse { data: None });
        }

        let action = ActionPerformed::new(
            actor,
            "procurement.company_purged",
            "company",
            actor.company_id(),
        )
        .after(json!({
            "purchase_requests": counts.purchase_requests,
            "quotes": counts.quotes,
            "quote_files": counts.quote_files,
            "request_marks": counts.request_marks,
            "settings": counts.settings,
        }));
        let purged = self
            .company_data
            .purge(actor.company_id(), &action, &request.inbox)
            .await?;
        Ok(PurgeCompanyProcurementResponse {
            data: purged.then_some(counts),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, inbox};

    const SUBSCRIBER: &str = "procurement.CompanyPurged";

    fn usecase(kit: &Kit) -> PurgeCompanyProcurementUseCase {
        PurgeCompanyProcurementUseCase::new(
            kit.store.clone(),
            Arc::new(shared_kernel::storage::InMemoryFileStorage::default()),
        )
    }

    #[tokio::test]
    async fn purges_every_record_of_the_company_and_only_of_it() {
        let kit = Kit::new();
        let (mut marked, [a, ..]) = kit.quoted_request();
        marked
            .mark_quote(a, None, None, chrono::Utc::now())
            .unwrap();
        kit.seed(&marked);
        kit.require_approval();
        let other = Kit::new();
        let foreign = other.new_request(1, "Areia");
        kit.seed(&foreign);

        let counts = usecase(&kit)
            .handle(
                &kit.system(),
                PurgeCompanyProcurementRequest {
                    inbox: inbox(SUBSCRIBER),
                },
            )
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(counts.purchase_requests, 1);
        assert_eq!(counts.quotes, 3);
        assert_eq!(counts.request_marks, 1);
        assert_eq!(counts.settings, 1);
        let state = kit.store.state();
        assert_eq!(state.requests.len(), 1);
        assert_eq!(state.requests[0].id(), foreign.id());
        assert!(state.settings.is_empty());
        assert_eq!(state.actions[0].action, "procurement.company_purged");
        assert!(state.actions[0].personal_fields.is_empty());
    }

    #[tokio::test]
    async fn a_company_without_data_records_only_the_event() {
        let kit = Kit::new();

        let response = usecase(&kit)
            .handle(
                &kit.system(),
                PurgeCompanyProcurementRequest {
                    inbox: inbox(SUBSCRIBER),
                },
            )
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(kit.store.actions().is_empty());
        assert_eq!(kit.store.state().inbox.len(), 1);
    }

    #[tokio::test]
    async fn the_same_event_twice_purges_once() {
        let kit = Kit::new();
        kit.quoted();
        let entry = inbox(SUBSCRIBER);

        usecase(&kit)
            .handle(
                &kit.system(),
                PurgeCompanyProcurementRequest {
                    inbox: InboxEntry {
                        event_id: entry.event_id,
                        subscriber: SUBSCRIBER,
                    },
                },
            )
            .await
            .unwrap();
        kit.quoted();
        let again = usecase(&kit)
            .handle(
                &kit.system(),
                PurgeCompanyProcurementRequest { inbox: entry },
            )
            .await
            .unwrap();

        assert!(again.data.is_none());
        assert_eq!(kit.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_purges() {
        let kit = Kit::new();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                PurgeCompanyProcurementRequest {
                    inbox: inbox(SUBSCRIBER),
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
    }
}
