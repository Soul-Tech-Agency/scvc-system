use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::company_fiscal_repository::{
    CompanyFiscalCounts, CompanyFiscalRepository,
};
use crate::application::usecases::require_system;
use crate::enterprise::value_objects::file_location::company_folder;

pub struct PurgeCompanyFiscalRequest {
    pub inbox: InboxEntry,
}

pub struct PurgeCompanyFiscalResponse {
    pub data: Option<CompanyFiscalCounts>,
}

pub struct PurgeCompanyFiscalUseCase {
    company_fiscal_repository: Arc<dyn CompanyFiscalRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl PurgeCompanyFiscalUseCase {
    pub fn new(
        company_fiscal_repository: Arc<dyn CompanyFiscalRepository>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            company_fiscal_repository,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeCompanyFiscalRequest,
    ) -> Result<PurgeCompanyFiscalResponse, UseCaseError> {
        require_system(actor)?;

        self.file_storage
            .delete_prefix(&company_folder(actor.company_id()))
            .await?;
        let counts = self
            .company_fiscal_repository
            .count(actor.company_id())
            .await?;
        if counts.is_empty() {
            self.company_fiscal_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(PurgeCompanyFiscalResponse { data: None });
        }

        let action = ActionPerformed::new(
            actor,
            "fiscal.company_purged",
            "company",
            actor.company_id(),
        )
        .after(json!({
            "profiles": counts.profiles,
            "product_taxes": counts.product_taxes,
            "tax_profiles": counts.tax_profiles,
            "partner_tax_profiles": counts.partner_tax_profiles,
            "tax_rules": counts.tax_rules,
            "invoices": counts.invoices,
            "invoice_imports": counts.invoice_imports,
            "invoice_import_idempotency": counts.invoice_import_idempotency,
            "write_idempotency": counts.write_idempotency,
            "number_voidings": counts.number_voidings,
        }));
        let purged = self
            .company_fiscal_repository
            .purge(actor.company_id(), &action, &request.inbox)
            .await?;
        self.file_storage
            .delete_prefix(&company_folder(actor.company_id()))
            .await?;

        Ok(PurgeCompanyFiscalResponse {
            data: purged.then_some(counts),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_fiscal_repository::FakeCompanyFiscalRepository;
    use crate::application::usecases::fixtures::{inbox, owner, system};
    use shared_kernel::storage::InMemoryFileStorage;

    fn counts() -> CompanyFiscalCounts {
        CompanyFiscalCounts {
            profiles: 1,
            product_taxes: 2,
            tax_profiles: 4,
            partner_tax_profiles: 1,
            tax_rules: 3,
            invoices: 7,
            invoice_imports: 2,
            invoice_import_idempotency: 5,
            write_idempotency: 4,
            number_voidings: 5,
        }
    }

    #[tokio::test]
    async fn purges_every_fiscal_record_once_with_only_counts_in_the_audit() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeCompanyFiscalRepository::holding(company_id, counts()));
        let storage = Arc::new(InMemoryFileStorage::default());
        let other = Uuid::now_v7();
        storage.insert(
            &format!("fiscal/{company_id}/{}", Uuid::now_v7()),
            b"<NFe/>",
        );
        storage.insert(&format!("fiscal/{other}/{}", Uuid::now_v7()), b"<NFe/>");
        let usecase = PurgeCompanyFiscalUseCase::new(repository.clone(), storage.clone());
        let entry = inbox("fiscal.CompanyPurged");

        let first = usecase
            .handle(
                &system(company_id),
                PurgeCompanyFiscalRequest { inbox: entry },
            )
            .await
            .unwrap();
        let again = usecase
            .handle(
                &system(company_id),
                PurgeCompanyFiscalRequest { inbox: entry },
            )
            .await
            .unwrap();

        assert_eq!(first.data, Some(counts()));
        assert_eq!(storage.keys().len(), 1);
        assert!(storage.keys()[0].starts_with(&format!("fiscal/{other}/")));
        assert_eq!(again.data, None);
        assert_eq!(repository.purged(), [company_id]);
        let action = &repository.actions()[0];
        assert_eq!(action.action, "fiscal.company_purged");
        assert_eq!(action.entity_id, company_id);
        assert_eq!(action.after.as_ref().unwrap()["invoices"], 7);
        assert_eq!(
            action.after.as_ref().unwrap()["invoice_import_idempotency"],
            5
        );
        assert_eq!(action.after.as_ref().unwrap()["write_idempotency"], 4);
        assert_eq!(action.after.as_ref().unwrap()["number_voidings"], 5);
        assert!(action.before.is_none());
    }

    #[tokio::test]
    async fn a_company_without_fiscal_data_only_records_the_event() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeCompanyFiscalRepository::default());
        let entry = inbox("fiscal.CompanyPurged");

        let response = PurgeCompanyFiscalUseCase::new(
            repository.clone(),
            Arc::new(InMemoryFileStorage::default()),
        )
        .handle(
            &system(company_id),
            PurgeCompanyFiscalRequest { inbox: entry },
        )
        .await
        .unwrap();

        assert_eq!(response.data, None);
        assert!(repository.recorded(&entry));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_purges() {
        let company_id = Uuid::now_v7();
        let storage = Arc::new(InMemoryFileStorage::with(
            &format!("fiscal/{company_id}/{}", Uuid::now_v7()),
            b"<NFe/>",
        ));
        let usecase = PurgeCompanyFiscalUseCase::new(
            Arc::new(FakeCompanyFiscalRepository::holding(company_id, counts())),
            storage.clone(),
        );

        assert!(matches!(
            usecase
                .handle(
                    &owner(company_id),
                    PurgeCompanyFiscalRequest {
                        inbox: inbox("fiscal.CompanyPurged")
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert_eq!(storage.keys().len(), 1);
    }

    #[tokio::test]
    async fn a_bucket_failure_stops_before_any_row_so_the_event_is_tried_again() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeCompanyFiscalRepository::holding(company_id, counts()));
        let storage = Arc::new(InMemoryFileStorage::default());
        storage.fail_deletes(true);
        let usecase = PurgeCompanyFiscalUseCase::new(repository.clone(), storage);

        let result = usecase
            .handle(
                &system(company_id),
                PurgeCompanyFiscalRequest {
                    inbox: inbox("fiscal.CompanyPurged"),
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
        assert!(repository.purged().is_empty());
        assert!(repository.actions().is_empty());
    }
}
