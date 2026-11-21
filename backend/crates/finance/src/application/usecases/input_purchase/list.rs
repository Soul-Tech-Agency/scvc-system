use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{InputPurchaseFilter, InputPurchaseRepository};
use crate::enterprise::entities::InputPurchase;
use crate::enterprise::value_objects::InputPurchaseStatus;

pub(crate) struct ListInputPurchasesRequest {
    pub(crate) supplier_id: Option<Uuid>,
    pub(crate) product_id: Option<Uuid>,
    pub(crate) status: Option<String>,
    pub(crate) from: Option<NaiveDate>,
    pub(crate) to: Option<NaiveDate>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListInputPurchasesResponse {
    pub(crate) data: Vec<InputPurchase>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListInputPurchasesUseCase {
    input_purchase_repository: Arc<dyn InputPurchaseRepository>,
}

impl ListInputPurchasesUseCase {
    pub(crate) fn new(input_purchase_repository: Arc<dyn InputPurchaseRepository>) -> Self {
        Self {
            input_purchase_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListInputPurchasesRequest,
    ) -> Result<ListInputPurchasesResponse, UseCaseError> {
        actor.require("input_purchase:read")?;

        let filter = InputPurchaseFilter {
            supplier_id: request.supplier_id,
            product_id: request.product_id,
            status: request
                .status
                .as_deref()
                .map(InputPurchaseStatus::parse)
                .transpose()?,
            from: request.from,
            to: request.to,
        };
        let page = self
            .input_purchase_repository
            .list(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListInputPurchasesResponse {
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

    #[tokio::test]
    async fn refuses_an_unknown_status() {
        let result = ListInputPurchasesUseCase::new(FakeFinance::new())
            .handle(
                &owner(Uuid::now_v7()),
                ListInputPurchasesRequest {
                    supplier_id: None,
                    product_id: None,
                    status: Some("paid".into()),
                    from: None,
                    to: None,
                    page: PageRequest::new(None, None).unwrap(),
                },
            )
            .await;
        assert_eq!(invalid_field(&result), Some("status"));
    }
}
