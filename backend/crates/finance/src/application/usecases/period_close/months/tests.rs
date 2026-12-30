use chrono::{Duration, Utc};
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::*;
use crate::application::repositories::fakes::bank_statement_repository::{
    FakeEntry, FakeMonthClose, FakeReopen,
};
use crate::application::repositories::traits::bank_statement_repository::{
    CloseRecord, SystemEntry, SystemOrigin,
};
use crate::application::usecases::bank_statement::upload::tests::Bench;
use crate::application::usecases::fixtures::date;
use crate::enterprise::entities::account::{Account, BankDetails};
use crate::enterprise::statement::month_close::MonthCloseCause;
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::statement_mode::StatementMode;

const JULY: &str = "2026-07-01";
const AUGUST: &str = "2026-08-01";

fn code(error: &UseCaseError) -> &'static str {
    match error {
        UseCaseError::Domain(DomainError::Invalid { .. }) => "invalid",
        UseCaseError::Forbidden(_) => "forbidden",
        UseCaseError::NotFound(_) => "not_found",
        _ => "other",
    }
}

impl Bench {
    fn first_month_of(&self, account_id: Uuid, month: &str) {
        self.repository
            .with(|state| state.first_months.push((account_id, date(month))));
    }

    fn cash_account(&self, name: &str, opening_on: &str) -> Account {
        let account = Account::new(
            self.company_id,
            name,
            AccountKind::Cash,
            None,
            10_000,
            date(opening_on),
        )
        .unwrap();
        self.add_account(account.clone(), StatementMode::WithoutStatement);
        account
    }

    fn close_of(&self, account_id: Uuid, month: &str, reopened: bool) -> Uuid {
        let id = Uuid::now_v7();
        self.repository.with(|state| {
            state.closes.push((
                account_id,
                CloseRecord {
                    id,
                    month: date(month),
                    closed_by: Uuid::now_v7(),
                    closed_at: Utc::now(),
                    system_balance: 0,
                    compared_balance: 0,
                    compared_source: "counted".to_string(),
                    reopened,
                },
            ))
        });
        id
    }

    fn month_closed(&self, company_id: Uuid, month: &str, reopened: bool) -> FakeMonthClose {
        let close = FakeMonthClose {
            reopened,
            ..FakeMonthClose::live(company_id, date(month))
        };
        self.repository
            .with(|state| state.month_closes.push(close.clone()));
        close
    }

    async fn months(&self, actor: &Actor, year: i32) -> Result<Vec<MonthSummary>, UseCaseError> {
        ListMonthsUseCase::new(self.repository.clone())
            .handle(actor, ListMonthsRequest { year })
            .await
            .map(|response| response.data)
    }

    async fn month(&self, actor: &Actor, month: &str) -> Result<MonthDetail, UseCaseError> {
        GetMonthUseCase::new(self.reader(), self.repository.clone())
            .handle(actor, GetMonthRequest { month: date(month) })
            .await
            .map(|response| response.data)
    }
}

fn row<'a>(rows: &'a [MonthSummary], month: &str) -> &'a MonthSummary {
    rows.iter().find(|row| row.month == date(month)).unwrap()
}

#[tokio::test]
async fn the_months_run_from_the_current_month_back_to_the_oldest_first_month_newest_first() {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), JULY);

    let rows = bench.months(&bench.owner(), 2026).await.unwrap();

    let months: Vec<NaiveDate> = rows.iter().map(|row| row.month).collect();
    let newest = first_day(today()).min(date("2026-12-01"));
    let mut expected = Vec::new();
    let mut month = newest;
    while month >= date(JULY) {
        expected.push(month);
        month = month.checked_sub_months(Months::new(1)).unwrap();
    }
    assert_eq!(months, expected);
    assert!(rows.len() <= 12);
}

#[tokio::test]
async fn without_any_first_month_the_months_start_at_the_earliest_opening() {
    let bench = Bench::new();

    let rows = bench.months(&bench.owner(), 2026).await.unwrap();

    assert_eq!(rows.last().unwrap().month, date("2026-01-01"));
}

#[tokio::test]
async fn a_year_before_the_oldest_month_or_without_accounts_lists_nothing() {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), JULY);
    assert!(bench.months(&bench.owner(), 2025).await.unwrap().is_empty());
    assert!(bench.months(&bench.owner(), 2100).await.unwrap().is_empty());

    let empty = Bench::new();
    empty.repository.with(|state| state.accounts.clear());
    assert!(empty.months(&empty.owner(), 2026).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_year_outside_2000_to_2100_is_invalid() {
    let bench = Bench::new();
    for year in [1999, 2101] {
        let error = bench.months(&bench.owner(), year).await.unwrap_err();
        assert_eq!(code(&error), "invalid");
    }
}

#[tokio::test]
async fn each_month_counts_its_required_accounts_and_the_closed_ones() {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), JULY);
    let cash = bench.cash_account("Caixa", "2026-01-01");
    bench.first_month_of(cash.id(), JULY);
    let later = bench.cash_account("Caixa nova", "2026-01-01");
    bench.first_month_of(later.id(), AUGUST);
    bench.close_of(bench.account.id(), JULY, false);
    bench.close_of(cash.id(), JULY, false);
    bench.close_of(bench.account.id(), AUGUST, true);

    let rows = bench.months(&bench.owner(), 2026).await.unwrap();

    let july = row(&rows, JULY);
    assert_eq!((july.required_accounts, july.closed_accounts), (2, 2));
    let august = row(&rows, AUGUST);
    assert_eq!((august.required_accounts, august.closed_accounts), (3, 0));
    assert!(!july.changed_after_close);
}

#[tokio::test]
async fn the_month_state_comes_from_its_month_closes() {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), JULY);
    bench.month_closed(bench.company_id, JULY, false);
    bench.month_closed(bench.company_id, AUGUST, true);

    let rows = bench.months(&bench.owner(), 2026).await.unwrap();

    assert_eq!(row(&rows, JULY).state, MonthState::Closed);
    assert_eq!(row(&rows, AUGUST).state, MonthState::Reopened);
    assert_eq!(row(&rows, "2026-09-01").state, MonthState::Open);
}

#[tokio::test]
async fn another_company_s_accounts_and_closes_never_count() {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), JULY);
    let other = Account::new(
        Uuid::now_v7(),
        "Outra",
        AccountKind::Cash,
        None,
        0,
        date("2025-01-01"),
    )
    .unwrap();
    bench.add_account(other.clone(), StatementMode::WithoutStatement);
    bench.close_of(other.id(), JULY, false);
    bench.month_closed(other.company_id(), JULY, false);

    let rows = bench.months(&bench.owner(), 2026).await.unwrap();

    let july = row(&rows, JULY);
    assert_eq!((july.required_accounts, july.closed_accounts), (1, 0));
    assert_eq!(july.state, MonthState::Open);
    assert_eq!(rows.last().unwrap().month, date(JULY));
}

#[tokio::test]
async fn the_month_reads_need_the_owner_or_account_read() {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), JULY);
    for actor in [
        bench.member(&["bank_statement:create", "bank_statement:reconcile"]),
        bench.integration(&["transaction:read"]),
    ] {
        assert_eq!(
            code(&bench.months(&actor, 2026).await.unwrap_err()),
            "forbidden"
        );
        assert_eq!(
            code(&bench.month(&actor, JULY).await.unwrap_err()),
            "forbidden"
        );
    }
    for actor in [
        bench.owner(),
        bench.member(&["account:read"]),
        bench.integration(&["account:read"]),
        bench.assistant(),
    ] {
        assert!(bench.months(&actor, 2026).await.is_ok());
        assert!(bench.month(&actor, JULY).await.is_ok());
    }
}

#[tokio::test]
async fn a_future_month_is_not_found_and_the_current_month_is_read() {
    let bench = Bench::new();
    let current = first_day(today());
    let next = current.checked_add_months(Months::new(1)).unwrap();

    let error = bench
        .month(&bench.owner(), &next.to_string())
        .await
        .unwrap_err();
    assert_eq!(code(&error), "not_found");
    let detail = bench
        .month(&bench.owner(), &current.to_string())
        .await
        .unwrap();
    assert_eq!(
        detail.accounts[0].can_close,
        Some(Err(CloseBlock::PeriodNotEnded))
    );
}

#[tokio::test]
async fn the_month_lists_the_live_accounts_that_exist_in_it_with_their_required_flag() {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), JULY);
    let later = bench.cash_account("Caixa nova", "2026-01-01");
    bench.first_month_of(later.id(), AUGUST);
    bench.cash_account("Caixa de setembro", "2026-09-02");
    let mut removed = bench.cash_account("Caixa removido", "2026-01-01");
    removed.remove();
    bench.repository.with(|state| {
        state
            .accounts
            .iter_mut()
            .find(|found| found.account.id() == removed.id())
            .unwrap()
            .account = removed.clone();
    });

    let detail = bench.month(&bench.owner(), JULY).await.unwrap();

    let listed: Vec<(&str, bool, bool)> = detail
        .accounts
        .iter()
        .map(|view| {
            (
                view.account.name.as_str(),
                view.required,
                view.account.removed,
            )
        })
        .collect();
    assert_eq!(
        listed,
        [("Caixa nova", false, false), ("Sicredi Magno", true, false),]
    );
}

#[tokio::test]
async fn a_closed_account_shows_its_close_and_what_its_reopen_would_reopen() {
    let bench = Bench::new();
    let owner = bench.owner();
    bench.first_month_of(bench.account.id(), JULY);
    let close_id = bench.close_of(bench.account.id(), JULY, false);
    bench.close_of(bench.account.id(), AUGUST, false);
    let month_close = bench.month_closed(bench.company_id, JULY, false);
    bench.month_closed(bench.company_id, AUGUST, true);
    let closer = bench.repository.with(|state| state.closes[0].1.closed_by);
    bench.members.set(bench.company_id, closer, "Magno");
    bench
        .members
        .set(bench.company_id, month_close.closed_by, "Ana");

    let detail = bench.month(&owner, JULY).await.unwrap();

    assert_eq!(detail.state, MonthState::Closed);
    assert_eq!(detail.closed_at, Some(month_close.closed_at));
    assert_eq!(detail.closed_by_name.as_deref(), Some("Ana"));
    let account = &detail.accounts[0];
    assert_eq!(account.state, AccountState::Closed);
    let close = account.close.as_ref().unwrap();
    assert_eq!(close.id, close_id);
    assert_eq!(close.closed_by_name.as_deref(), Some("Magno"));
    assert_eq!(
        account.reopen_preview,
        Some(ReopenPreview {
            account_months: vec![date(JULY), date(AUGUST)],
            company_months: vec![date(JULY)],
        })
    );
    assert_eq!(account.account.last_closed_month, Some(date(AUGUST)));
    assert_eq!(
        account.can_close,
        Some(Err(CloseBlock::PeriodAlreadyClosed))
    );
    assert!(!detail.stock_locked);
    assert!(!detail.changed_after_close);
    assert_eq!(detail.owner_count, 1);
}

#[tokio::test]
async fn a_reopened_account_reads_reopened_without_a_close_or_a_preview() {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), JULY);
    bench.close_of(bench.account.id(), JULY, true);

    let detail = bench.month(&bench.owner(), JULY).await.unwrap();

    let account = &detail.accounts[0];
    assert_eq!(account.state, AccountState::Reopened);
    assert!(account.close.is_none());
    assert!(account.reopen_preview.is_none());
    assert_eq!(detail.state, MonthState::Open);
}

#[tokio::test]
async fn a_reconciled_bank_account_reads_reconciled_with_its_statement_and_balances() {
    let bench = Bench::new();
    let owner = bench.owner();
    bench.first_month_of(bench.account.id(), JULY);
    bench.upload_sample(&owner).await.unwrap();
    for (day, amount) in [("2026-06-10", 48_400), ("2026-07-27", -4_700)] {
        bench.repository.with(|state| {
            state.entries.push(FakeEntry {
                company_id: bench.company_id,
                account_id: bench.account.id(),
                entry: SystemEntry {
                    id: Uuid::now_v7(),
                    occurred_on: date(day),
                    amount,
                    origin: SystemOrigin::Manual,
                    description: "Tarifa".to_string(),
                    category_name: None,
                    counterpart_account_id: None,
                    counterpart_account_name: None,
                    title_id: None,
                    partner_id: None,
                },
            })
        });
    }
    bench
        .members
        .set(bench.company_id, owner.user_id().unwrap(), "Magno");

    let detail = bench.month(&owner, JULY).await.unwrap();

    let account = &detail.accounts[0];
    assert_eq!(account.state, AccountState::Reconciled);
    assert_eq!(account.can_close, Some(Ok(())));
    assert_eq!(account.difference, Some(0));
    assert_eq!(account.balances.statement, Some(43_700));
    assert_eq!(account.balances.system, 43_700);
    assert_eq!(
        account
            .statement
            .as_ref()
            .unwrap()
            .uploaded_by_name
            .as_deref(),
        Some("Magno")
    );
}

#[tokio::test]
async fn above_twenty_bank_accounts_the_month_gives_stored_states_and_balances_only() {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), JULY);
    bench.close_of(bench.account.id(), JULY, false);
    for index in 0..20 {
        let account = Account::new(
            bench.company_id,
            &format!("Banco {index:02}"),
            AccountKind::Bank,
            Some(BankDetails::new("748", "0101", &format!("{index}")).unwrap()),
            1_000,
            date("2026-01-01"),
        )
        .unwrap();
        bench.add_account(account, StatementMode::WithStatement);
    }
    let cash = bench.cash_account("Caixa", "2026-01-01");
    bench.first_month_of(cash.id(), JULY);

    let detail = bench.month(&bench.owner(), JULY).await.unwrap();

    assert_eq!(detail.accounts.len(), 22);
    for view in &detail.accounts {
        if view.account.mode == StatementMode::WithStatement {
            assert_eq!(view.can_close, None);
            assert_eq!(view.difference, None);
        } else {
            assert!(view.can_close.is_some());
        }
    }
    let closed = detail
        .accounts
        .iter()
        .find(|view| view.account.id == bench.account.id())
        .unwrap();
    assert_eq!(closed.state, AccountState::Closed);
    let other = detail
        .accounts
        .iter()
        .find(|view| view.account.name == "Banco 00")
        .unwrap();
    assert_eq!(other.state, AccountState::Open);
    assert_eq!(other.balances.system, 1_000);
}

#[tokio::test]
async fn the_history_is_newest_first_and_hides_reasons_from_the_assistant_and_keys() {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), JULY);
    let close_id = bench.close_of(bench.account.id(), JULY, true);
    let month_close = bench.month_closed(bench.company_id, JULY, true);
    let later = Utc::now() + Duration::minutes(5);
    bench.repository.with(|state| {
        state.reopens.push(FakeReopen {
            close_id,
            cause: "account",
            reason: "Nota de julho chegou atrasada.".to_string(),
            by: Uuid::now_v7(),
            at: later,
        });
        state.reopens.push(FakeReopen {
            close_id: month_close.id,
            cause: "account_reopen",
            reason: "Nota de julho chegou atrasada.".to_string(),
            by: Uuid::now_v7(),
            at: later,
        });
    });

    let detail = bench.month(&bench.owner(), JULY).await.unwrap();

    let kinds: Vec<HistoryKind> = detail.history.iter().map(|entry| entry.kind).collect();
    assert_eq!(
        kinds,
        [
            HistoryKind::MonthReopened,
            HistoryKind::AccountReopened,
            HistoryKind::MonthClosed,
            HistoryKind::AccountClosed,
        ]
    );
    let reopened = detail
        .history
        .iter()
        .find(|entry| entry.kind == HistoryKind::AccountReopened)
        .unwrap();
    assert_eq!(reopened.account_name.as_deref(), Some("Sicredi Magno"));
    assert_eq!(
        reopened.reason.as_deref(),
        Some("Nota de julho chegou atrasada.")
    );
    for actor in [bench.assistant(), bench.integration(&["account:read"])] {
        let detail = bench.month(&actor, JULY).await.unwrap();
        assert!(detail.history.iter().all(|entry| entry.reason.is_none()));
    }
}

#[tokio::test]
async fn another_company_s_month_close_is_not_this_month_s_state() {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), JULY);
    bench.month_closed(Uuid::now_v7(), JULY, false);

    let detail = bench.month(&bench.owner(), JULY).await.unwrap();

    assert_eq!(detail.state, MonthState::Open);
    assert!(detail.history.is_empty());
}

#[tokio::test]
async fn the_reconciliation_preview_names_the_closed_months_and_whether_the_close_closed_the_month()
{
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), JULY);
    bench.close_of(bench.account.id(), JULY, false);
    bench.close_of(bench.account.id(), AUGUST, false);
    let closed_at = bench.repository.with(|state| state.closes[0].1.closed_at);
    bench.repository.with(|state| {
        state.month_closes.push(FakeMonthClose {
            closed_at,
            cause: MonthCloseCause::LastAccount,
            ..FakeMonthClose::live(bench.company_id, date(JULY))
        })
    });
    let found = bench.repository.with(|state| state.accounts[0].clone());

    let view = bench
        .reader()
        .read(bench.company_id, &found, date(JULY))
        .await
        .unwrap();

    assert_eq!(
        view.reopen_preview,
        Some(ReopenPreview {
            account_months: vec![date(JULY), date(AUGUST)],
            company_months: vec![date(JULY)],
        })
    );
    assert!(view.close.unwrap().month_closed);
    let august = bench
        .reader()
        .read(bench.company_id, &found, date(AUGUST))
        .await
        .unwrap();
    assert!(!august.close.unwrap().month_closed);
}

#[tokio::test]
async fn a_month_outside_2000_to_2100_is_invalid() {
    let bench = Bench::new();
    for month in ["1999-12-01", "2101-01-01"] {
        let error = bench.month(&bench.owner(), month).await.unwrap_err();
        assert_eq!(code(&error), "invalid");
    }
}

#[tokio::test]
async fn more_than_twenty_cash_accounts_keep_their_pre_check_without_a_reconciliation() {
    let bench = Bench::new();
    bench.repository.with(|state| state.accounts.clear());
    let mut ids = Vec::new();
    for index in 0..22 {
        let cash = bench.cash_account(&format!("Caixa {index:02}"), "2026-01-01");
        bench.first_month_of(cash.id(), JULY);
        ids.push(cash.id());
    }
    bench.close_of(ids[0], JULY, false);
    bench.close_of(ids[1], JULY, false);

    let detail = bench.month(&bench.owner(), AUGUST).await.unwrap();

    assert_eq!(detail.accounts.len(), 22);
    for view in &detail.accounts {
        assert!(view.statement.is_none());
        assert_eq!(view.balances.system, 10_000);
        assert_eq!(view.balances.statement, None);
        assert_eq!(view.difference, None);
        let expected = if view.account.id == ids[0] || view.account.id == ids[1] {
            Ok(())
        } else {
            Err(CloseBlock::PeriodCloseOrder {
                month: Some(date(JULY)),
            })
        };
        assert_eq!(view.can_close, Some(expected));
        assert_eq!(view.state, AccountState::Open);
    }
}

fn bank_account(bench: &Bench, index: usize) -> Account {
    let account = Account::new(
        bench.company_id,
        &format!("Banco {index:02}"),
        AccountKind::Bank,
        Some(BankDetails::new("748", "0101", &format!("{index}")).unwrap()),
        1_000,
        date("2026-01-01"),
    )
    .unwrap();
    bench.add_account(account.clone(), StatementMode::WithStatement);
    account
}

#[tokio::test]
async fn exactly_twenty_with_statement_accounts_are_still_reconciled() {
    let bench = Bench::new();
    for index in 0..19 {
        bank_account(&bench, index);
    }

    let detail = bench.month(&bench.owner(), JULY).await.unwrap();

    assert_eq!(
        detail
            .accounts
            .iter()
            .filter(|view| view.account.mode == StatementMode::WithStatement)
            .count(),
        20
    );
    for view in &detail.accounts {
        assert!(view.can_close.is_some(), "{}", view.account.name);
        assert!(view.difference.is_none() || view.balances.statement.is_some());
    }
}

#[tokio::test]
async fn one_more_than_twenty_with_statement_accounts_drops_every_computed_field() {
    let bench = Bench::new();
    for index in 0..20 {
        bank_account(&bench, index);
    }

    let detail = bench.month(&bench.owner(), JULY).await.unwrap();

    for view in &detail.accounts {
        assert!(view.can_close.is_none(), "{}", view.account.name);
        assert!(view.difference.is_none(), "{}", view.account.name);
        assert_eq!(view.state, AccountState::Open);
        if view.account.name.starts_with("Banco") {
            assert_eq!(view.balances.system, 1_000);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn the_month_page_takes_one_read_slot_whatever_the_number_of_accounts() {
    let bench = Bench::new();
    for index in 0..12 {
        bank_account(&bench, index);
    }
    let reader = bench.reader();
    let held = reader.gate().enter(bench.company_id).await.unwrap();

    let detail = GetMonthUseCase::new(reader.clone(), bench.repository.clone())
        .handle(&bench.owner(), GetMonthRequest { month: date(JULY) })
        .await
        .unwrap()
        .data;

    assert_eq!(detail.accounts.len(), 13);
    drop(held);
    assert_eq!(reader.gate().tracked(), 0);
}

#[tokio::test(start_paused = true)]
async fn the_month_page_answers_busy_when_both_company_slots_are_taken() {
    let bench = Bench::new();
    let reader = bench.reader();
    let first = reader.gate().enter(bench.company_id).await.unwrap();
    let second = reader.gate().enter(bench.company_id).await.unwrap();

    let error = GetMonthUseCase::new(reader.clone(), bench.repository.clone())
        .handle(&bench.owner(), GetMonthRequest { month: date(JULY) })
        .await
        .unwrap_err();

    assert!(
        crate::application::usecases::bank_statement::read_gate::is_busy(&error),
        "{error:?}"
    );
    drop((first, second));
}

#[tokio::test(start_paused = true)]
async fn another_company_holding_its_slots_does_not_block_this_month_page() {
    let bench = Bench::new();
    let reader = bench.reader();
    let other = Uuid::now_v7();
    let first = reader.gate().enter(other).await.unwrap();
    let second = reader.gate().enter(other).await.unwrap();

    let detail = GetMonthUseCase::new(reader.clone(), bench.repository.clone())
        .handle(&bench.owner(), GetMonthRequest { month: date(JULY) })
        .await;

    assert!(detail.is_ok());
    drop((first, second));
}

#[tokio::test]
async fn without_any_month_close_every_month_reads_open_and_the_account_close_did_not_close_the_month()
 {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), JULY);
    bench.close_of(bench.account.id(), JULY, false);

    let rows = bench.months(&bench.owner(), 2026).await.unwrap();
    let detail = bench.month(&bench.owner(), JULY).await.unwrap();

    assert!(rows.iter().all(|row| row.state == MonthState::Open));
    assert!(rows.iter().all(|row| !row.changed_after_close));
    assert_eq!(detail.state, MonthState::Open);
    assert!(detail.closed_at.is_none() && detail.closed_by_name.is_none());
    let view = &detail.accounts[0];
    assert_eq!(view.state, AccountState::Closed);
    assert_eq!(view.reopen_preview.as_ref().unwrap().company_months, []);
    let reconciliation = crate::application::usecases::bank_statement::reconciliation::GetReconciliationUseCase::new(bench.reader())
        .handle(
            &bench.owner(),
            crate::application::usecases::bank_statement::reconciliation::GetReconciliationRequest {
                account_id: bench.account.id(),
                month: date(JULY),
            },
        )
        .await;
    let view = reconciliation.unwrap().data;
    assert!(!view.close.unwrap().month_closed);
    assert_eq!(view.reopen_preview.unwrap().company_months, []);
}

#[tokio::test]
async fn an_account_opened_in_the_middle_of_the_month_counts_from_that_month_on() {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), JULY);
    let mid = bench.cash_account("Caixa de agosto", "2026-08-15");
    let last_day = bench.cash_account("Caixa do dia 31", "2026-08-31");
    let next_day = bench.cash_account("Caixa de setembro", "2026-09-01");
    for account in [&mid, &last_day, &next_day] {
        bench.first_month_of(account.id(), JULY);
    }

    let rows = bench.months(&bench.owner(), 2026).await.unwrap();
    let july = bench.month(&bench.owner(), JULY).await.unwrap();
    let august = bench.month(&bench.owner(), AUGUST).await.unwrap();
    let september = bench.month(&bench.owner(), "2026-09-01").await.unwrap();

    assert_eq!(row(&rows, JULY).required_accounts, 1);
    assert_eq!(row(&rows, AUGUST).required_accounts, 3);
    assert_eq!(row(&rows, "2026-09-01").required_accounts, 4);
    assert_eq!(july.accounts.len(), 1);
    assert_eq!(august.accounts.len(), 3);
    assert_eq!(september.accounts.len(), 4);
    assert!(august.accounts.iter().all(|view| view.required));
}

#[tokio::test]
async fn a_removed_account_never_starts_the_months_list() {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), AUGUST);
    let mut gone = bench.cash_account("Caixa antigo", "2026-01-01");
    bench.first_month_of(gone.id(), "2026-03-01");
    gone.remove();
    bench.repository.with(|state| {
        state
            .accounts
            .iter_mut()
            .find(|found| found.account.id() == gone.id())
            .unwrap()
            .account = gone.clone();
    });

    let rows = bench.months(&bench.owner(), 2026).await.unwrap();

    assert_eq!(rows.last().unwrap().month, date(AUGUST));
}

#[tokio::test]
async fn a_removed_account_s_close_and_reopen_leave_no_history_entry() {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), JULY);
    let mut gone = bench.cash_account("Caixa antigo", "2026-01-01");
    bench.first_month_of(gone.id(), JULY);
    bench.close_of(gone.id(), JULY, true);
    bench.close_of(gone.id(), JULY, false);
    gone.remove();
    bench.repository.with(|state| {
        state
            .accounts
            .iter_mut()
            .find(|found| found.account.id() == gone.id())
            .unwrap()
            .account = gone.clone();
    });

    let detail = bench.month(&bench.owner(), JULY).await.unwrap();

    assert!(detail.history.is_empty(), "{:?}", detail.history);
    assert!(
        detail
            .accounts
            .iter()
            .all(|view| view.account.id != gone.id())
    );
}

#[tokio::test]
async fn a_live_month_close_keeps_its_month_listed_when_the_account_that_set_it_is_removed() {
    let bench = Bench::new();
    bench.first_month_of(bench.account.id(), "2026-09-01");
    bench.month_closed(bench.company_id, JULY, false);

    let rows = bench.months(&bench.owner(), 2026).await.unwrap();

    assert_eq!(rows.last().unwrap().month, date(JULY));
    assert_eq!(row(&rows, JULY).state, MonthState::Closed);
    assert!(rows.iter().any(|row| row.month == date(AUGUST)));
}

#[tokio::test]
async fn a_note_canceled_after_the_close_marks_the_month_only_while_the_close_lives() {
    let bench = Bench::new();
    let owner = bench.owner();
    bench.first_month_of(bench.account.id(), JULY);
    let live = bench.month_closed(bench.company_id, JULY, false);
    let reopened = bench.month_closed(bench.company_id, AUGUST, true);
    let [july, august] = [&live, &reopened].map(|close| MonthMarkEntry {
        month_close_id: close.id,
        month: close.month,
        invoice_id: Uuid::now_v7(),
        invoice_number: Some(12),
        occurred_at: Utc::now() + Duration::hours(1),
    });
    bench
        .repository
        .with(|state| state.marks = vec![july.clone(), august]);

    let marked = bench.month(&owner, JULY).await.unwrap();
    assert!(marked.changed_after_close);
    assert_eq!(marked.marks, [july]);
    assert_eq!(marked.history[0].kind, HistoryKind::ChangedAfterClose);
    assert_eq!(marked.history[0].kind.as_str(), "changed_after_close");
    assert_eq!(marked.history[0].invoice_number, Some(12));

    let left = bench.month(&owner, AUGUST).await.unwrap();
    assert!(!left.changed_after_close);
    assert!(left.marks.is_empty());
    assert_eq!(left.history[0].kind, HistoryKind::ChangedAfterClose);
}
