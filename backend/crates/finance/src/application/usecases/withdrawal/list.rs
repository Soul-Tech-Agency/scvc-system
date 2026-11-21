use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{CommercialFilter, WithdrawalRepository};
use crate::enterprise::entities::Withdrawal;
use crate::enterprise::value_objects::CommercialStatus;

pub(crate) struct ListWithdrawalsRequest {
    pub(crate) producer_id: Option<Uuid>,
    pub(crate) product_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) status: Option<String>,
    pub(crate) from: Option<NaiveDate>,
    pub(crate) to: Option<NaiveDate>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListWithdrawalsResponse {
    pub(crate) data: Vec<Withdrawal>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListWithdrawalsUseCase {
    withdrawal_repository: Arc<dyn WithdrawalRepository>,
}

impl ListWithdrawalsUseCase {
    pub(crate) fn new(withdrawal_repository: Arc<dyn WithdrawalRepository>) -> Self {
        Self {
            withdrawal_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListWithdrawalsRequest,
    ) -> Result<ListWithdrawalsResponse, UseCaseError> {
        actor.require("withdrawal:read")?;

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
            .withdrawal_repository
            .list(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListWithdrawalsResponse {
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
    use crate::enterprise::entities::withdrawal::tests::withdrawal;

    #[tokio::test]
    async fn lists_the_company_withdrawals() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        fake.add_withdrawal(withdrawal(company_id, 1_000));
        fake.add_withdrawal(withdrawal(Uuid::now_v7(), 1_000));

        let response = ListWithdrawalsUseCase::new(fake)
            .handle(
                &owner(company_id),
                ListWithdrawalsRequest {
                    producer_id: None,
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
