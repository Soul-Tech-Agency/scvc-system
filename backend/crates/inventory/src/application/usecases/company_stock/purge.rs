use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::company_stock_repository::{
    CompanyStockCounts, CompanyStockRepository,
};
use crate::application::usecases::require_system;

pub struct PurgeCompanyStockRequest {
    pub inbox: InboxEntry,
}

pub struct PurgeCompanyStockResponse {
    pub data: Option<CompanyStockCounts>,
}

pub struct PurgeCompanyStockUseCase {
    company_stock_repository: Arc<dyn CompanyStockRepository>,
}

impl PurgeCompanyStockUseCase {
    pub fn new(company_stock_repository: Arc<dyn CompanyStockRepository>) -> Self {
        Self {
            company_stock_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeCompanyStockRequest,
    ) -> Result<PurgeCompanyStockResponse, UseCaseError> {
        require_system(actor)?;

        let counts = self
            .company_stock_repository
            .count(actor.company_id())
            .await?;
        if counts.is_empty() {
            self.company_stock_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(PurgeCompanyStockResponse { data: None });
        }

        let record = |purged: &CompanyStockCounts| {
            ActionPerformed::new(
                actor,
                "inventory.company_purged",
                "company",
                actor.company_id(),
            )
            .after(json!({
                "products": purged.products,
                "harvests": purged.harvests,
                "stock_balances": purged.balances,
                "movements": purged.movements,
                "write_idempotency": purged.write_idempotency,
            }))
        };
        let purged = self
            .company_stock_repository
            .purge(actor.company_id(), &request.inbox, &record)
            .await?;

        Ok(PurgeCompanyStockResponse { data: purged })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_stock_repository::FakeCompanyStockRepository;
    use crate::application::usecases::fixtures::{inbox, owner, system};

    fn counts() -> CompanyStockCounts {
        CompanyStockCounts {
            products: 2,
            harvests: 1,
            balances: 3,
            movements: 4,
            write_idempotency: 1,
        }
    }

    #[tokio::test]
    async fn purges_the_company_stock_once_with_only_counts_in_the_audit() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeCompanyStockRepository::holding(company_id, counts()));
        let usecase = PurgeCompanyStockUseCase::new(repository.clone());
        let entry = inbox("inventory.CompanyPurged");

        let first = usecase
            .handle(
                &system(company_id),
                PurgeCompanyStockRequest { inbox: entry },
            )
            .await
            .unwrap();
        let again = usecase
            .handle(
                &system(company_id),
                PurgeCompanyStockRequest { inbox: entry },
            )
            .await
            .unwrap();

        assert_eq!(first.data, Some(counts()));
        assert_eq!(again.data, None);
        assert_eq!(repository.purged(), [company_id]);
        let action = &repository.actions()[0];
        assert_eq!(action.action, "inventory.company_purged");
        assert_eq!(action.entity, "company");
        assert_eq!(action.entity_id, company_id);
        assert_eq!(action.after.as_ref().unwrap()["movements"], 4);
        assert!(action.before.is_none());
    }

    #[tokio::test]
    async fn a_company_without_stock_only_records_the_event() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeCompanyStockRepository::default());
        let entry = inbox("inventory.CompanyPurged");

        let response = PurgeCompanyStockUseCase::new(repository.clone())
            .handle(
                &system(company_id),
                PurgeCompanyStockRequest { inbox: entry },
            )
            .await
            .unwrap();

        assert_eq!(response.data, None);
        assert!(repository.actions().is_empty());
        assert!(repository.recorded(&entry));
    }

    #[tokio::test]
    async fn only_the_system_purges() {
        let company_id = Uuid::now_v7();

        assert!(matches!(
            PurgeCompanyStockUseCase::new(Arc::new(FakeCompanyStockRepository::default()))
                .handle(
                    &owner(company_id),
                    PurgeCompanyStockRequest {
                        inbox: inbox("inventory.CompanyPurged")
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
