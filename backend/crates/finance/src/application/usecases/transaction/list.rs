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
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    use crate::application::usecases::support::{invalid_field, owner};
    use crate::application::usecases::title::tests::stored_title;
    use crate::enterprise::entities::account::tests::cash;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::value_objects::{TitleOrigin, TransactionOrigin};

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

    #[tokio::test]
    async fn a_baixa_counts_under_its_title_category() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let account = cash(company_id, "Caixa");
        fake.add_account(account.clone());
        let title = stored_title(
            &fake,
            company_id,
            TitleOrigin::Manual,
            &[("2026-02-01", 1_000)],
        )
        .await;
        let settlement = RegisterSettlementUseCase::new(fake.clone(), fake.clone(), fake.clone())
            .handle(
                &owner(company_id),
                RegisterSettlementRequest {
                    title_id: title.id(),
                    installment_number: 1,
                    account_id: account.id(),
                    amount: 1_000,
                    interest: 0,
                    discount: 0,
                    settled_on: date("2026-02-05"),
                },
            )
            .await
            .unwrap()
            .data;
        let list = |category_id: Uuid| {
            let fake = fake.clone();
            async move {
                ListTransactionsUseCase::new(fake)
                    .handle(
                        &owner(company_id),
                        ListTransactionsRequest {
                            account_id: None,
                            from: None,
                            to: None,
                            direction: None,
                            category_id: Some(category_id),
                            page: PageRequest::new(None, None).unwrap(),
                        },
                    )
                    .await
                    .unwrap()
                    .data
            }
        };

        let of_title = list(title.category_id()).await;
        let of_other = list(Uuid::now_v7()).await;

        assert_eq!(of_title.len(), 1);
        assert_eq!(
            of_title[0].origin(),
            TransactionOrigin::Settlement(settlement.id())
        );
        assert_eq!(of_title[0].category_id(), Some(title.category_id()));
        assert_eq!(of_title[0].origin().category_id(), None);
        assert!(of_other.is_empty());
    }
}
