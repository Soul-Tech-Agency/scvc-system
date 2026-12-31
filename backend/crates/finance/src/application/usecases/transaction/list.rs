use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{hide_advances, hide_payroll, label_ids};
use crate::application::repositories::traits::transaction_repository::{
    PeriodBalance, TransactionEntry, TransactionFilter,
};
use crate::application::usecases::{
    Labels, Ports, Repositories, hides_pay, load_labels, page, parse, reads_reasons,
};
use crate::enterprise::value_objects::calendar::today;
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
    pub period_balances: Option<Vec<PeriodBalance>>,
    /// Whether the caller is shown why each entry was reversed.
    pub reads_reasons: bool,
}

pub struct ListTransactionsUseCase {
    repositories: Repositories,
    ports: Ports,
    reversed: bool,
}

impl ListTransactionsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            reversed: false,
        }
    }

    /// The reversed manual entries and transfers too: they stay in the statement (FIN-P6).
    pub fn including_reversed(mut self, reversed: bool) -> Self {
        self.reversed = reversed;
        self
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
            reversed: self.reversed,
            hide_pay: hides_pay(actor),
        };

        let mut entries = self
            .repositories
            .transactions
            .list(actor.company_id(), &filter, &page)
            .await?;
        hide_payroll(&self.repositories, actor, &mut entries.items).await?;
        hide_advances(actor, &mut entries.items);
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(entries.items.iter()),
        )
        .await?;
        let period_balances = if actor.caller().assistant_connection_id().is_some()
            && filter.period.covers_whole_months(today())
        {
            Some(
                self.repositories
                    .transactions
                    .period_balances(actor.company_id(), filter.account_id, &filter.period)
                    .await?,
            )
        } else {
            None
        };

        Ok(ListTransactionsResponse {
            meta: PageMeta::new(&page, entries.total),
            data: entries.items,
            labels,
            period_balances,
            reads_reasons: reads_reasons(actor),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Days;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
    use crate::enterprise::value_objects::calendar::first_of_month;
    use crate::enterprise::value_objects::cash_direction::CashDirection;
    use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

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
    async fn a_reversed_entry_stays_in_the_statement_only_when_asked_and_counts_as_zero() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 1_000);
        kit.manual_transaction(&account, CashDirection::In, 500, "2026-03-01");
        kit.manual_transaction(&account, CashDirection::Out, 200, "2026-03-05");
        kit.manual_transaction(&account, CashDirection::In, 10, "2026-03-06");
        let mut of_payment = Transaction::new(TransactionDraft {
            company_id: kit.company_id,
            account_id: account.id(),
            direction: CashDirection::Out,
            amount: 70,
            occurred_on: date("2026-03-04"),
            description: "Baixa",
            origin: TransactionOrigin::Settlement(Uuid::now_v7()),
        })
        .unwrap();
        of_payment.remove();
        kit.store.seed(|state| {
            state.transactions[1].reverse(Some("Lancei duas vezes.".to_string()));
            state.transactions.push(of_payment.clone());
        });
        let listed = async |actor: Actor, reversed: bool| {
            ListTransactionsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .including_reversed(reversed)
                .handle(
                    &actor,
                    ListTransactionsRequest {
                        account_id: Some(account.id()),
                        ..request()
                    },
                )
                .await
                .unwrap()
        };

        let shown = listed(kit.owner(), true).await;
        let rows: Vec<(i64, i64, bool)> = shown
            .data
            .iter()
            .map(|entry| {
                (
                    entry.transaction.amount(),
                    entry.balance_after,
                    entry.transaction.is_removed(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [(10, 1_510, false), (200, 1_500, true), (500, 1_500, false)]
        );
        assert_eq!(shown.meta.total, 3);
        assert_eq!(
            shown.data[1].transaction.reversal_reason(),
            Some("Lancei duas vezes.")
        );
        assert_eq!(listed(kit.owner(), false).await.data.len(), 2);
    }

    #[tokio::test]
    async fn why_an_entry_was_reversed_is_shown_only_to_who_reads_the_history() {
        let kit = Kit::new();
        let reads = async |actor: Actor| {
            ListTransactionsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&actor, request())
                .await
                .unwrap()
                .reads_reasons
        };
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            kit.company_id,
            [
                "transaction:read".to_string(),
                "change_record:read".to_string(),
            ]
            .into(),
        );

        assert!(reads(kit.owner()).await);
        assert!(reads(kit.member(&["transaction:read", "change_record:read"])).await);
        assert!(!reads(kit.member(&["transaction:read"])).await);
        assert!(!reads(key).await);
        assert!(!reads(kit.owner().with_assistant_connection(Uuid::now_v7())).await);
    }

    #[tokio::test]
    async fn gives_the_assistant_each_account_s_opening_and_closing_balance_of_the_period() {
        let kit = Kit::new();
        let cash = kit.account("Caixa", 1_000);
        let bank = kit.account("Banco", 0);
        kit.manual_transaction(&cash, CashDirection::In, 500, "2026-02-28");
        kit.manual_transaction(&cash, CashDirection::Out, 200, "2026-03-05");
        kit.manual_transaction(&cash, CashDirection::In, 70, "2026-03-31");
        kit.manual_transaction(&cash, CashDirection::Out, 40, "2026-04-01");
        kit.manual_transaction(&bank, CashDirection::Out, 300, "2026-03-10");

        let response = ListTransactionsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner().with_assistant_connection(Uuid::now_v7()),
                ListTransactionsRequest {
                    from: Some(date("2026-03-01")),
                    to: Some(date("2026-03-31")),
                    direction: Some("out".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();

        let balances: Vec<(&str, i64, i64)> = response
            .period_balances
            .as_deref()
            .unwrap()
            .iter()
            .map(|balance| {
                (
                    balance.account_name.as_str(),
                    balance.opening,
                    balance.closing,
                )
            })
            .collect();
        assert_eq!(balances, [("Banco", 0, -300), ("Caixa", 1_500, 1_370)]);
    }

    #[tokio::test]
    async fn the_assistant_s_period_balances_follow_the_account_filter_over_several_whole_months() {
        let kit = Kit::new();
        let cash = kit.account("Caixa", 1_000);
        kit.account("Banco", 0);
        kit.manual_transaction(&cash, CashDirection::In, 500, "2026-01-31");
        kit.manual_transaction(&cash, CashDirection::Out, 200, "2026-02-05");
        kit.manual_transaction(&cash, CashDirection::Out, 100, "2026-03-31");
        kit.manual_transaction(&cash, CashDirection::Out, 50, "2026-04-01");

        let response = ListTransactionsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["transaction:read"])
                    .with_assistant_connection(Uuid::now_v7()),
                ListTransactionsRequest {
                    account_id: Some(cash.id()),
                    from: Some(date("2026-02-01")),
                    to: Some(date("2026-03-31")),
                    ..request()
                },
            )
            .await
            .unwrap();

        let balances = response.period_balances.unwrap();
        assert_eq!(balances.len(), 1);
        assert_eq!(balances[0].account_id, cash.id());
        assert_eq!((balances[0].opening, balances[0].closing), (1_500, 1_200));
    }

    async fn assistant_balances(
        from: Option<NaiveDate>,
        to: Option<NaiveDate>,
    ) -> ListTransactionsResponse {
        let kit = Kit::new();
        let cash = kit.account("Caixa", 1_000);
        kit.manual_transaction(&cash, CashDirection::Out, 200, "2026-03-10");

        ListTransactionsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner().with_assistant_connection(Uuid::now_v7()),
                ListTransactionsRequest {
                    from,
                    to,
                    ..request()
                },
            )
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn the_assistant_gets_no_period_balances_for_a_partial_first_month() {
        let response = assistant_balances(Some(date("2026-03-02")), Some(date("2026-03-31"))).await;

        assert!(response.period_balances.is_none());
        assert_eq!(response.data.len(), 1);
    }

    #[tokio::test]
    async fn the_assistant_gets_no_period_balances_for_a_partial_last_month() {
        let response = assistant_balances(Some(date("2026-03-01")), Some(date("2026-03-30"))).await;

        assert!(response.period_balances.is_none());
        assert_eq!(response.data.len(), 1);
    }

    #[tokio::test]
    async fn the_assistant_gets_no_period_balances_for_a_single_day() {
        let response = assistant_balances(Some(date("2026-03-10")), Some(date("2026-03-10"))).await;

        assert!(response.period_balances.is_none());
        assert_eq!(response.data.len(), 1);
    }

    #[tokio::test]
    async fn the_assistant_gets_no_period_balances_while_the_current_month_is_incomplete() {
        let start = first_of_month(today());
        let end = first_of_month(start + Days::new(62)) - Days::new(1);

        let response = assistant_balances(Some(start), Some(end)).await;

        assert!(response.period_balances.is_none());
    }

    #[tokio::test]
    async fn the_assistant_gets_no_period_balances_for_an_open_ended_period() {
        assert!(
            assistant_balances(Some(date("2026-03-01")), None)
                .await
                .period_balances
                .is_none()
        );
        assert!(
            assistant_balances(None, Some(date("2026-03-31")))
                .await
                .period_balances
                .is_none()
        );
        let unbounded = assistant_balances(None, None).await;
        assert!(unbounded.period_balances.is_none());
        assert_eq!(unbounded.data.len(), 1);
    }

    #[tokio::test]
    async fn a_screen_gets_no_period_balances() {
        let kit = Kit::new();
        let cash = kit.account("Caixa", 1_000);
        kit.manual_transaction(&cash, CashDirection::In, 500, "2026-03-01");

        let response = ListTransactionsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request())
            .await
            .unwrap();

        assert!(response.period_balances.is_none());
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
