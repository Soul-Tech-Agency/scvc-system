use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{CommercialFilter, PurchaseRepository};
use crate::enterprise::entities::Purchase;
use crate::enterprise::value_objects::CommercialStatus;

pub(crate) struct ListPurchasesRequest {
    pub(crate) producer_id: Option<Uuid>,
    pub(crate) product_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) status: Option<String>,
    pub(crate) from: Option<NaiveDate>,
    pub(crate) to: Option<NaiveDate>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListPurchasesResponse {
    pub(crate) data: Vec<Purchase>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListPurchasesUseCase {
    purchase_repository: Arc<dyn PurchaseRepository>,
}

impl ListPurchasesUseCase {
    pub(crate) fn new(purchase_repository: Arc<dyn PurchaseRepository>) -> Self {
        Self {
            purchase_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListPurchasesRequest,
    ) -> Result<ListPurchasesResponse, UseCaseError> {
        actor.require("purchase:read")?;

        let filter = CommercialFilter {
            partner_id: request.producer_id,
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
            .purchase_repository
            .list(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListPurchasesResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{invalid_field, owner};
    use crate::enterprise::entities::purchase::tests::purchase;

    #[tokio::test]
    async fn filters_by_status() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        fake.add_purchase(purchase(company_id, 1_000));
        let usecase = ListPurchasesUseCase::new(fake);
        let request = |status: &str| ListPurchasesRequest {
            producer_id: None,
            product_id: None,
            harvest_id: None,
            status: Some(status.into()),
            from: None,
            to: None,
            page: PageRequest::new(None, None).unwrap(),
        };

        assert_eq!(
            usecase
                .handle(&owner(company_id), request("pending"))
                .await
                .unwrap()
                .meta
                .total,
            1
        );
        assert_eq!(
            usecase
                .handle(&owner(company_id), request("priced"))
                .await
                .unwrap()
                .meta
                .total,
            0
        );
        assert_eq!(
            invalid_field(&usecase.handle(&owner(company_id), request("lost")).await),
            Some("status")
        );
    }
}
