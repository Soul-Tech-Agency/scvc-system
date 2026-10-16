use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::sale_json;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::commercial::{fixation_titles, release_fixation_items};
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::title::title_has_settlements;

pub struct CancelSaleRequest {
    pub id: Uuid,
}

pub struct CancelSaleResponse {
    pub data: Sale,
}

pub struct CancelSaleUseCase {
    repositories: Repositories,
}

impl CancelSaleUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CancelSaleRequest,
    ) -> Result<CancelSaleResponse, UseCaseError> {
        actor.require("sale:update")?;

        let stored = self
            .repositories
            .sales
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("sale"))?;
        let mut sale = stored.clone();
        sale.cancel()?;

        let mut changes = Changes::audited(
            ActionPerformed::new(actor, "finance.sale.cancel", "sale", sale.id())
                .before(sale_json(&stored))
                .after(sale_json(&sale))
                .subject_ids(sale.buyer_id()),
        );
        if stored.is_priced_by_fixations() {
            let titles = fixation_titles(&self.repositories, actor.company_id(), &stored).await?;
            changes.titles.extend(
                release_fixation_items(&stored, &titles).ok_or_else(title_has_settlements)?,
            );
        }
        if let Some(contract_id) = stored.contract_id() {
            changes.touched_contracts.extend(
                self.repositories
                    .contracts
                    .find(actor.company_id(), contract_id)
                    .await?,
            );
        }
        changes.sales.push(Stored::Changed(sale.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(CancelSaleResponse { data: sale })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;

    #[tokio::test]
    async fn a_pending_exit_that_is_not_a_sale_is_canceled() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");

        let canceled = CancelSaleUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["sale:update"]),
                CancelSaleRequest { id: sale.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(canceled.status(), CommercialStatus::Canceled);
        assert_eq!(kit.store.action_names(), ["finance.sale.cancel"]);
    }

    #[tokio::test]
    async fn a_priced_sale_is_not_canceled_by_hand() {
        let kit = Kit::new();
        let mut sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        sale.price_typed(6_500).unwrap();
        kit.store_sale(&sale);

        assert!(matches!(
            CancelSaleUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "sale_not_pending",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_sale_update() {
        let kit = Kit::new();

        assert!(matches!(
            CancelSaleUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["sale:read"]),
                    CancelSaleRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("sale:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_names_the_buyer_and_marks_nothing_as_personal() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");

        CancelSaleUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.buyer]);
    }

    #[tokio::test]
    async fn the_audit_of_a_sale_without_a_buyer_names_nobody() {
        let kit = Kit::new();
        let sale = kit.sale_without_buyer(100, "2026-03-10T15:00:00Z");

        CancelSaleUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
            .await
            .unwrap();

        assert!(kit.store.actions()[0].subject_ids.is_empty());
    }
}
