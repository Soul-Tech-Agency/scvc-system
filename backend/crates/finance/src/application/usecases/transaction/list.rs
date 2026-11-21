use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{TransactionFilter, TransactionRepository};
use crate::enterprise::entities::Transaction;
use crate::enterprise::value_objects::CashDirection;

pub(crate) struct ListTransactionsRequest {
    pub(crate) account_id: Option<Uuid>,
    pub(crate) from: Option<NaiveDate>,
    pub(crate) to: Option<NaiveDate>,
    pub(crate) direction: Option<String>,
    pub(crate) category_id: Option<Uuid>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListTransactionsResponse {
    pub(crate) data: Vec<Transaction>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListTransactionsUseCase {
    transaction_repository: Arc<dyn TransactionRepository>,
}

impl ListTransactionsUseCase {
    pub(crate) fn new(transaction_repository: Arc<dyn TransactionRepository>) -> Self {
        Self {
            transaction_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListTransactionsRequest,
    ) -> Result<ListTransactionsResponse, UseCaseError> {
        actor.require("transaction:read")?;

        let filter = TransactionFilter {
            account_id: request.account_id,
            from: request.from,
            to: request.to,
            direction: request
                .direction
                .as_deref()
                .map(CashDirection::parse)
                .transpose()?,
            category_id: request.category_id,
        };
        let page = self
            .transaction_repository
            .list(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListTransactionsResponse {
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
    async fn refuses_an_unknown_direction() {
        let result = ListTransactionsUseCase::new(FakeFinance::new())
            .handle(
                &owner(Uuid::now_v7()),
                ListTransactionsRequest {
                    account_id: None,
                    from: None,
                    to: None,
                    direction: Some("sideways".into()),
                    category_id: None,
                    page: PageRequest::new(None, None).unwrap(),
                },
            )
            .await;
        assert_eq!(invalid_field(&result), Some("direction"));
    }
}
