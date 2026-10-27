use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::repositories::traits::transaction_repository::{
    TransactionEntry, TransactionFilter,
};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, page, parse};
use crate::enterprise::value_objects::period::DatePeriod;

pub struct ListTransactionsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub account_id: Option<Uuid>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub direction: Option<String>,
    pub category_id: Option<Uuid>,
    pub planting_id: Option<Uuid>,
}

pub struct ListTransactionsResponse {
    pub data: Vec<TransactionEntry>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListTransactionsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListTransactionsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListTransactionsRequest,
    ) -> Result<ListTransactionsResponse, UseCaseError> {
        actor.require("transaction:read")?;
        let page = page(request.page, request.per_page)?;
        let filter = TransactionFilter {
            account_id: request.account_id,
            period: DatePeriod::new(request.from, request.to)?,
            direction: parse(request.direction.as_deref())?,
            category_id: request.category_id,
            planting_id: request.planting_id,
        };

        let entries = self
            .repositories
            .transactions
            .list(actor.company_id(), &filter, &page)
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(entries.items.iter()),
        )
        .await?;

        Ok(ListTransactionsResponse {
            meta: PageMeta::new(&page, entries.total),
            data: entries.items,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::value_objects::cash_direction::CashDirection;

    fn request() -> ListTransactionsRequest {
        ListTransactionsRequest {
            page: None,
            per_page: None,
            account_id: None,
            from: None,
            to: None,
            direction: None,
            category_id: None,
            planting_id: None,
        }
    }

    #[tokio::test]
    async fn lists_the_latest_first_with_the_running_balance() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 1_000);
        kit.manual_transaction(&account, CashDirection::In, 500, "2026-03-01");
        kit.manual_transaction(&account, CashDirection::Out, 200, "2026-03-05");

        let response = ListTransactionsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.member(&["transaction:read"]), request())
            .await
            .unwrap();

        let balances: Vec<i64> = response
            .data
            .iter()
            .map(|entry| entry.balance_after)
            .collect();
        assert_eq!(balances, [1_300, 1_500]);
        assert_eq!(response.meta.total, 2);
    }

    #[tokio::test]
    async fn filters_by_account_period_and_direction() {
        let kit = Kit::new();
        let cash = kit.account("Caixa", 0);
        let bank = kit.account("Sicredi", 0);
        kit.manual_transaction(&cash, CashDirection::In, 500, "2026-03-01");
        kit.manual_transaction(&cash, CashDirection::Out, 200, "2026-03-05");
        kit.manual_transaction(&bank, CashDirection::Out, 300, "2026-03-05");

        let response = ListTransactionsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                ListTransactionsRequest {
                    account_id: Some(cash.id()),
                    from: Some(date("2026-03-02")),
                    direction: Some("out".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert_eq!(response.data[0].transaction.amount(), 200);
    }

    #[tokio::test]
    async fn rejects_an_unknown_direction_and_needs_permission() {
        let kit = Kit::new();
        let usecase = ListTransactionsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    ListTransactionsRequest {
                        direction: Some("sideways".to_string()),
                        ..request()
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "direction",
                ..
            }))
        ));
        assert!(matches!(
            usecase.handle(&kit.member(&[]), request()).await,
            Err(UseCaseError::Forbidden("transaction:read"))
        ));
    }

    #[tokio::test]
    async fn filters_by_planting() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 1_000);
        let planting = kit.planting("Talhão A", false);
        let mut named = kit.manual_transaction(&account, CashDirection::Out, 300, "2026-03-10");
        named.plant(Some(planting)).unwrap();
        kit.store.seed(|state| {
            state
                .transactions
                .retain(|stored| stored.id() != named.id());
            state.transactions.push(named.clone());
        });
        kit.manual_transaction(&account, CashDirection::Out, 200, "2026-03-11");

        let response = ListTransactionsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                ListTransactionsRequest {
                    planting_id: Some(planting),
                    ..request()
                },
            )
            .await
            .unwrap();

        let ids: Vec<Uuid> = response
            .data
            .iter()
            .map(|entry| entry.transaction.id())
            .collect();
        assert_eq!(ids, [named.id()]);
        assert_eq!(
            response.labels.planting(planting).as_deref(),
            Some("Talhão A · Soja 2025/26")
        );
    }
}
