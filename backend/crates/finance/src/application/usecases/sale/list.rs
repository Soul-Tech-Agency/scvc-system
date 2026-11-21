use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{CommercialFilter, SaleRepository};
use crate::enterprise::entities::Sale;
use crate::enterprise::value_objects::CommercialStatus;

pub(crate) struct ListSalesRequest {
    pub(crate) buyer_id: Option<Uuid>,
    pub(crate) product_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) status: Option<String>,
    pub(crate) from: Option<NaiveDate>,
    pub(crate) to: Option<NaiveDate>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListSalesResponse {
    pub(crate) data: Vec<Sale>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListSalesUseCase {
    sale_repository: Arc<dyn SaleRepository>,
}

impl ListSalesUseCase {
    pub(crate) fn new(sale_repository: Arc<dyn SaleRepository>) -> Self {
        Self { sale_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListSalesRequest,
    ) -> Result<ListSalesResponse, UseCaseError> {
        actor.require("sale:read")?;

        let filter = CommercialFilter {
            partner_id: request.buyer_id,
            product_id: request.product_id,
            harvest_id: request.harvest_id,
            status: request
                .status
                .as_deref()
                .map(CommercialStatus::parse)
                .transpose()?,
            from: request.from,
            to: request.to,
        };
        let page = self
            .sale_repository
            .list(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListSalesResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::owner;
    use crate::enterprise::entities::sale::tests::sale;
    use crate::enterprise::value_objects::SaleSource;

    #[tokio::test]
    async fn filters_by_buyer() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let buyer = Uuid::now_v7();
        fake.add_sale(sale(company_id, SaleSource::Exit, Some(buyer)));
        fake.add_sale(sale(company_id, SaleSource::Exit, None));

        let response = ListSalesUseCase::new(fake)
            .handle(
                &owner(company_id),
                ListSalesRequest {
                    buyer_id: Some(buyer),
                    product_id: None,
                    harvest_id: None,
                    status: None,
                    from: None,
                    to: None,
                    page: PageRequest::new(None, None).unwrap(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.meta.total, 1);
    }
}
