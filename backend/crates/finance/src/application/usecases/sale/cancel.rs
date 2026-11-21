use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{Changes, OperationWriter, SaleRepository, Write};
use crate::application::usecases::{accepted, snapshot};
use crate::enterprise::entities::Sale;
use crate::enterprise::value_objects::CommercialStatus;

pub(crate) struct CancelSaleRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct CancelSaleResponse {
    pub(crate) data: Sale,
}

pub(crate) struct CancelSaleUseCase {
    sales: Arc<dyn SaleRepository>,
    writer: Arc<dyn OperationWriter>,
}

impl CancelSaleUseCase {
    pub(crate) fn new(sales: Arc<dyn SaleRepository>, writer: Arc<dyn OperationWriter>) -> Self {
        Self { sales, writer }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: CancelSaleRequest,
    ) -> Result<CancelSaleResponse, UseCaseError> {
        actor.require("sale:update")?;

        let mut sale = self
            .sales
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("sale"))?;
        let before = snapshot::sale(&sale);
        sale.cancel()?;

        let action = ActionPerformed::new(actor, "finance.sale.cancel", "sale", sale.id())
            .before(before)
            .after(snapshot::sale(&sale))
            .subject_ids(sale.buyer_id());
        accepted(
            self.writer
                .commit(Changes {
                    sales: vec![Write::Update(sale.clone(), CommercialStatus::Pending)],
                    actions: vec![action],
                    ..Changes::default()
                })
                .await?,
        )?;

        Ok(CancelSaleResponse { data: sale })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{owner, rule_code};
    use crate::enterprise::entities::sale::tests::sale;
    use crate::enterprise::value_objects::SaleSource;

    #[tokio::test]
    async fn cancels_a_pending_sale_once() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let sold = sale(company_id, SaleSource::Exit, None);
        fake.add_sale(sold.clone());
        let usecase = CancelSaleUseCase::new(fake.clone(), fake.clone());

        let canceled = usecase
            .handle(&owner(company_id), CancelSaleRequest { id: sold.id() })
            .await;
        let again = usecase
            .handle(&owner(company_id), CancelSaleRequest { id: sold.id() })
            .await;

        assert_eq!(canceled.unwrap().data.status(), CommercialStatus::Canceled);
        assert_eq!(
            fake.sale(sold.id()).unwrap().status(),
            CommercialStatus::Canceled
        );
        assert_eq!(rule_code(&again), Some("sale_not_pending"));
    }
}
