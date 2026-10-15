use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::company_fiscal_repository::{
    CompanyFiscalCounts, CompanyFiscalRepository,
};
use crate::application::usecases::require_system;

pub struct PurgeCompanyFiscalRequest {
    pub inbox: InboxEntry,
}

pub struct PurgeCompanyFiscalResponse {
    pub data: Option<CompanyFiscalCounts>,
}

pub struct PurgeCompanyFiscalUseCase {
    company_fiscal_repository: Arc<dyn CompanyFiscalRepository>,
}

impl PurgeCompanyFiscalUseCase {
    pub fn new(company_fiscal_repository: Arc<dyn CompanyFiscalRepository>) -> Self {
        Self {
            company_fiscal_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeCompanyFiscalRequest,
    ) -> Result<PurgeCompanyFiscalResponse, UseCaseError> {
        require_system(actor)?;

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
        }));
        let purged = self
            .company_fiscal_repository
            .purge(actor.company_id(), &action, &request.inbox)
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

    fn counts() -> CompanyFiscalCounts {
        CompanyFiscalCounts {
            profiles: 1,
            product_taxes: 2,
            tax_profiles: 4,
            partner_tax_profiles: 1,
            tax_rules: 3,
            invoices: 7,
        }
    }

    #[tokio::test]
    async fn purges_every_fiscal_record_once_with_only_counts_in_the_audit() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeCompanyFiscalRepository::holding(company_id, counts()));
        let usecase = PurgeCompanyFiscalUseCase::new(repository.clone());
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
        assert_eq!(again.data, None);
        assert_eq!(repository.purged(), [company_id]);
        let action = &repository.actions()[0];
        assert_eq!(action.action, "fiscal.company_purged");
        assert_eq!(action.entity_id, company_id);
        assert_eq!(action.after.as_ref().unwrap()["invoices"], 7);
        assert!(action.before.is_none());
    }

    #[tokio::test]
    async fn a_company_without_fiscal_data_only_records_the_event() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeCompanyFiscalRepository::default());
        let entry = inbox("fiscal.CompanyPurged");

        let response = PurgeCompanyFiscalUseCase::new(repository.clone())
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
        let usecase = PurgeCompanyFiscalUseCase::new(Arc::new(
            FakeCompanyFiscalRepository::holding(company_id, counts()),
        ));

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
    }
}
