use chrono::Utc;
use shared_kernel::{DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::*;
use crate::application::repositories::fakes::bank_statement_repository::{
    FakeEntry, FakeMonthClose,
};
use crate::application::repositories::traits::bank_statement_repository::{
    CloseRecord, SystemEntry, SystemOrigin,
};
use crate::application::usecases::bank_statement::upload::tests::Bench;
use crate::application::usecases::fixtures::date;
use crate::application::usecases::period_close::close::{
    CloseAccountPeriodRequest, CloseAccountPeriodResponse, CloseAccountPeriodUseCase,
};
use crate::application::usecases::period_close::reopen::{
    ReopenAccountPeriodRequest, ReopenAccountPeriodResponse, ReopenAccountPeriodUseCase,
};
use crate::application::usecases::period_close::reopened::{ListReopenedUseCase, ReopenedPeriod};
use crate::enterprise::entities::account::{Account, AccountRecord};
use crate::enterprise::statement::month_close::{MonthCloseCause, MonthState};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::calendar::start_of;
use crate::enterprise::value_objects::statement_mode::StatementMode;

const JULY: &str = "2026-07-01";
const AUGUST: &str = "2026-08-01";
const REASON: &str = "Nota de julho chegou atrasada.";

fn code(error: &UseCaseError) -> &'static str {
    match error {
        UseCaseError::Domain(DomainError::Rule { code, .. })
        | UseCaseError::CloseRefused { code, .. }
        | UseCaseError::Conflict { code, .. } => code,
        UseCaseError::Domain(DomainError::Invalid { .. }) => "invalid",
        UseCaseError::Forbidden(_) => "forbidden",
        UseCaseError::NotFound(_) => "not_found",
        UseCaseError::Repository(RepositoryError::Conflict(_)) => "conflict",
        _ => "other",
    }
}

fn message(error: &UseCaseError) -> String {
    match error {
        UseCaseError::CloseRefused { message, .. } | UseCaseError::Conflict { message, .. } => {
            message.clone()
        }
        other => panic!("no message: {other:?}"),
    }
}

impl Bench {
    fn opened_cash(&self, name: &str) -> Account {
        let account = Account::new(
            self.company_id,
            name,
            AccountKind::Cash,
            None,
            10_000,
            date("2026-01-01"),
        )
        .unwrap();
        self.add_account(account.clone(), StatementMode::WithoutStatement);
        account
    }

    fn set_first(&self, account_id: Uuid, month: &str) {
        self.repository
            .with(|state| state.first_months.push((account_id, date(month))));
    }

    fn stored_close(&self, account_id: Uuid, month: &str) -> Uuid {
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
                    reopened: false,
                },
            ))
        });
        id
    }

    fn stored_month_close(&self, company_id: Uuid, month: &str) -> Uuid {
        let close = FakeMonthClose::live(company_id, date(month));
        let id = close.id;
        self.repository.with(|state| state.month_closes.push(close));
        id
    }

    fn month_rows(&self, month: &str) -> Vec<FakeMonthClose> {
        let company_id = self.company_id;
        self.repository.with(|state| {
            state
                .month_closes
                .iter()
                .filter(|close| close.company_id == company_id && close.month == date(month))
                .cloned()
                .collect()
        })
    }

    fn audits(&self, name: &str) -> Vec<ActionPerformed> {
        self.repository.with(|state| {
            state
                .actions
                .iter()
                .filter(|action| action.action == name)
                .cloned()
                .collect()
        })
    }

    async fn close_month_as(
        &self,
        actor: &Actor,
        month: &str,
    ) -> Result<MonthDetail, UseCaseError> {
        CloseMonthUseCase::new(self.reader(), self.repository.clone())
            .handle(actor, CloseMonthRequest { month: date(month) })
            .await
            .map(|response| response.data.unwrap())
    }

    async fn reopen_month_as(
        &self,
        actor: &Actor,
        month: &str,
        reason: &str,
    ) -> Result<MonthDetail, UseCaseError> {
        ReopenMonthUseCase::new(self.reader(), self.repository.clone())
            .handle(
                actor,
                ReopenMonthRequest {
                    month: date(month),
                    reason: reason.to_string(),
                },
            )
            .await
            .map(|response| response.data.unwrap())
    }

    async fn close_account_as(
        &self,
        actor: &Actor,
        account_id: Uuid,
        month: &str,
        counted: Option<i64>,
    ) -> Result<CloseAccountPeriodResponse, UseCaseError> {
        CloseAccountPeriodUseCase::new(self.reader(), self.repository.clone())
            .handle(
                actor,
                CloseAccountPeriodRequest {
                    account_id,
                    month: date(month),
                    counted_balance_cents: counted,
                },
            )
            .await
    }

    async fn reopen_account_as(
        &self,
        actor: &Actor,
        account_id: Uuid,
        month: &str,
    ) -> Result<ReopenAccountPeriodResponse, UseCaseError> {
        ReopenAccountPeriodUseCase::new(self.repository.clone(), self.repository.clone())
            .handle(
                actor,
                ReopenAccountPeriodRequest {
                    account_id,
                    month: date(month),
                    reason: REASON.to_string(),
                },
            )
            .await
    }

    fn remove(&self, account_id: Uuid) {
        self.repository.with(|state| {
            let found = state
                .accounts
                .iter_mut()
                .find(|found| found.account.id() == account_id)
                .unwrap();
            found.account.remove();
        });
    }

    fn only_cash(&self) -> Account {
        self.repository.with(|state| state.accounts.clear());
        let cash = self.opened_cash("Caixa");
        self.set_first(cash.id(), JULY);
        cash
    }
}

#[tokio::test]
async fn closing_the_last_required_account_closes_the_month_in_the_same_write() {
    let bench = Bench::new();
    let cash = bench.only_cash();
    let other = bench.opened_cash("Caixa da balança");
    bench.set_first(other.id(), JULY);
    bench.stored_close(other.id(), JULY);
    let actor = bench.owner();

    let closed = bench
        .close_account_as(&actor, cash.id(), JULY, Some(10_000))
        .await
        .unwrap()
        .data;

    assert!(closed.month_closed);
    let rows = bench.month_rows(JULY);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].cause, MonthCloseCause::LastAccount);
    assert_eq!(rows[0].closed_at, closed.record.closed_at);
    assert_eq!(rows[0].closed_by, actor.user_id().unwrap());
    let audits = bench.audits("finance.month_period.close");
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0].entity_id, rows[0].id);
    assert_eq!(audits[0].after.as_ref().unwrap()["cause"], "last_account");
}

#[tokio::test]
async fn the_month_stays_open_while_another_required_account_is_open() {
    let bench = Bench::new();
    let cash = bench.only_cash();
    let other = bench.opened_cash("Caixa da balança");
    bench.set_first(other.id(), JULY);

    let closed = bench
        .close_account_as(&bench.owner(), cash.id(), JULY, Some(10_000))
        .await
        .unwrap()
        .data;

    assert!(!closed.month_closed);
    assert!(bench.month_rows(JULY).is_empty());
    assert!(bench.audits("finance.month_period.close").is_empty());
}

#[tokio::test]
async fn an_account_without_a_first_month_keeps_the_month_open() {
    let bench = Bench::new();
    let cash = bench.only_cash();
    bench.opened_cash("Caixa sem primeiro mês");

    let closed = bench
        .close_account_as(&bench.owner(), cash.id(), JULY, Some(10_000))
        .await
        .unwrap()
        .data;

    assert!(!closed.month_closed);
}

#[tokio::test]
async fn an_account_whose_first_month_is_later_does_not_keep_the_month_open() {
    let bench = Bench::new();
    let cash = bench.only_cash();
    let later = bench.opened_cash("Caixa novo");
    bench.set_first(later.id(), AUGUST);

    let closed = bench
        .close_account_as(&bench.owner(), cash.id(), JULY, Some(10_000))
        .await
        .unwrap()
        .data;

    assert!(closed.month_closed);
}

#[tokio::test]
async fn another_company_s_open_account_does_not_keep_the_month_open() {
    let bench = Bench::new();
    let cash = bench.only_cash();
    let stranger = Account::new(
        Uuid::now_v7(),
        "Outra",
        AccountKind::Cash,
        None,
        0,
        date("2026-01-01"),
    )
    .unwrap();
    bench.add_account(stranger, StatementMode::WithoutStatement);

    let closed = bench
        .close_account_as(&bench.owner(), cash.id(), JULY, Some(10_000))
        .await
        .unwrap()
        .data;

    assert!(closed.month_closed);
}

#[tokio::test]
async fn fechar_mes_closes_a_month_whose_required_accounts_are_all_closed() {
    let bench = Bench::new();
    let cash = bench.only_cash();
    bench.stored_close(cash.id(), JULY);
    let actor = bench.owner();

    let detail = bench.close_month_as(&actor, JULY).await.unwrap();

    assert_eq!(detail.state, MonthState::Closed);
    let rows = bench.month_rows(JULY);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].cause, MonthCloseCause::Manual);
    assert_eq!(rows[0].closed_by, actor.user_id().unwrap());
    let audits = bench.audits("finance.month_period.close");
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0].after.as_ref().unwrap()["cause"], "manual");
    assert_eq!(audits[0].after.as_ref().unwrap()["month"], "2026-07");
}

#[tokio::test]
async fn fechar_mes_with_required_accounts_open_names_them_and_writes_nothing() {
    let bench = Bench::new();
    bench.only_cash();
    let scale = bench.opened_cash("Caixa da balança");
    bench.set_first(scale.id(), JULY);
    bench.opened_cash("Banco sem configuração");

    let error = bench
        .close_month_as(&bench.owner(), JULY)
        .await
        .unwrap_err();

    assert_eq!(code(&error), "month_accounts_open");
    assert_eq!(
        message(&error),
        "Ainda há contas abertas neste mês: Banco sem configuração, Caixa, Caixa da balança."
    );
    let UseCaseError::CloseRefused {
        open_accounts: Some(open),
        ..
    } = &error
    else {
        panic!("expected the open accounts, got {error:?}");
    };
    assert_eq!(
        open.iter()
            .map(|account| account.name.as_str())
            .collect::<Vec<_>>(),
        ["Banco sem configuração", "Caixa", "Caixa da balança"]
    );
    assert!(open.iter().any(|account| account.id == scale.id()));
    assert!(bench.month_rows(JULY).is_empty());
    assert!(bench.audits("finance.month_period.close").is_empty());
}

#[tokio::test]
async fn fechar_mes_on_a_closed_month_answers_already_closed() {
    let bench = Bench::new();
    let cash = bench.only_cash();
    bench.stored_close(cash.id(), JULY);
    bench.stored_month_close(bench.company_id, JULY);

    let error = bench
        .close_month_as(&bench.owner(), JULY)
        .await
        .unwrap_err();

    assert_eq!(code(&error), "period_already_closed");
    assert_eq!(message(&error), "O mês 07/2026 já estava fechado.");
    assert_eq!(bench.month_rows(JULY).len(), 1);
}

#[tokio::test]
async fn fechar_mes_of_the_current_month_answers_not_ended() {
    let bench = Bench::new();
    bench.only_cash();
    let current = first_day(today()).to_string();

    let error = bench
        .close_month_as(&bench.owner(), &current)
        .await
        .unwrap_err();

    assert_eq!(code(&error), "period_not_ended");
}

#[tokio::test]
async fn another_company_s_month_close_does_not_make_this_month_closed() {
    let bench = Bench::new();
    let cash = bench.only_cash();
    bench.stored_close(cash.id(), JULY);
    bench.stored_month_close(Uuid::now_v7(), JULY);

    let detail = bench.close_month_as(&bench.owner(), JULY).await.unwrap();

    assert_eq!(detail.state, MonthState::Closed);
}

#[tokio::test]
async fn the_month_writes_are_the_owner_s_only() {
    let bench = Bench::new();
    let cash = bench.only_cash();
    bench.stored_close(cash.id(), JULY);
    bench.stored_month_close(bench.company_id, AUGUST);
    let every = [
        "account:read",
        "account:update",
        "transaction:read",
        "bank_statement:create",
        "bank_statement:reconcile",
    ];
    for actor in [
        bench.member(&every),
        bench.integration(&every),
        bench.assistant(),
    ] {
        let closed = bench.close_month_as(&actor, JULY).await.unwrap_err();
        assert_eq!(code(&closed), "forbidden");
        let reopened = bench
            .reopen_month_as(&actor, AUGUST, REASON)
            .await
            .unwrap_err();
        assert_eq!(code(&reopened), "forbidden");
    }
    assert!(bench.month_rows(JULY).is_empty());
    assert!(!bench.month_rows(AUGUST)[0].reopened);
}

#[tokio::test]
async fn reabrir_mes_reopens_only_the_month_and_keeps_its_accounts_and_later_months_closed() {
    let bench = Bench::new();
    let cash = bench.only_cash();
    bench.stored_close(cash.id(), JULY);
    bench.stored_close(cash.id(), AUGUST);
    let july = bench.stored_month_close(bench.company_id, JULY);
    bench.stored_month_close(bench.company_id, AUGUST);
    let actor = bench.owner();

    let detail = bench.reopen_month_as(&actor, JULY, REASON).await.unwrap();

    assert_eq!(detail.state, MonthState::Reopened);
    assert!(bench.month_rows(JULY)[0].reopened);
    assert!(!bench.month_rows(AUGUST)[0].reopened);
    assert_eq!(
        detail.accounts[0].state,
        crate::enterprise::statement::close_check::AccountState::Closed
    );
    let reopen = bench.repository.with(|state| state.reopens.clone());
    assert_eq!(reopen.len(), 1);
    assert_eq!(reopen[0].close_id, july);
    assert_eq!(reopen[0].cause, "month_reopen");
    assert_eq!(reopen[0].reason, REASON);
    let audits = bench.audits("finance.month_period.reopen");
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0].entity_id, july);
    let after = audits[0].after.as_ref().unwrap();
    assert_eq!(after["cause"], "month_reopen");
    assert_eq!(after["reason"], REASON);
    assert_eq!(audits[0].personal_fields, ["/reason"]);
}

#[tokio::test]
async fn reabrir_mes_of_an_open_or_already_reopened_month_answers_not_closed() {
    let bench = Bench::new();
    bench.only_cash();
    let error = bench
        .reopen_month_as(&bench.owner(), JULY, REASON)
        .await
        .unwrap_err();
    assert_eq!(code(&error), "period_not_closed");
    assert_eq!(message(&error), "Esse mês já tinha sido reaberto.");

    bench.stored_month_close(bench.company_id, AUGUST);
    bench
        .reopen_month_as(&bench.owner(), AUGUST, REASON)
        .await
        .unwrap();
    let again = bench
        .reopen_month_as(&bench.owner(), AUGUST, REASON)
        .await
        .unwrap_err();
    assert_eq!(code(&again), "period_not_closed");
    assert_eq!(bench.audits("finance.month_period.reopen").len(), 1);
}

#[tokio::test]
async fn reabrir_mes_never_reopens_another_company_s_month() {
    let bench = Bench::new();
    bench.only_cash();
    bench.stored_month_close(Uuid::now_v7(), JULY);

    let error = bench
        .reopen_month_as(&bench.owner(), JULY, REASON)
        .await
        .unwrap_err();

    assert_eq!(code(&error), "period_not_closed");
}

#[tokio::test]
async fn reabrir_mes_refuses_a_short_reason() {
    let bench = Bench::new();
    bench.only_cash();
    bench.stored_month_close(bench.company_id, JULY);

    let error = bench
        .reopen_month_as(&bench.owner(), JULY, "curto")
        .await
        .unwrap_err();

    assert_eq!(code(&error), "invalid");
    assert!(!bench.month_rows(JULY)[0].reopened);
}

#[tokio::test]
async fn a_month_closed_by_hand_is_closed_again_after_a_reopen_alone() {
    let bench = Bench::new();
    let cash = bench.only_cash();
    bench.stored_close(cash.id(), JULY);
    bench.stored_month_close(bench.company_id, JULY);
    bench
        .reopen_month_as(&bench.owner(), JULY, REASON)
        .await
        .unwrap();

    let detail = bench.close_month_as(&bench.owner(), JULY).await.unwrap();

    assert_eq!(detail.state, MonthState::Closed);
    let rows = bench.month_rows(JULY);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows.iter().filter(|row| !row.reopened).count(), 1);
}

#[tokio::test]
async fn a_removed_account_with_movement_is_not_listed_and_never_blocks_fechar_mes() {
    let bench = Bench::new();
    let cash = bench.only_cash();
    let gone = bench.opened_cash("Caixa antigo");
    bench.set_first(gone.id(), JULY);
    let company_id = bench.company_id;
    bench.repository.with(|state| {
        state.entries.push(FakeEntry {
            company_id,
            account_id: gone.id(),
            entry: SystemEntry {
                id: Uuid::now_v7(),
                occurred_on: date("2026-07-10"),
                amount: -500,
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
    bench.stored_close(cash.id(), JULY);
    bench.remove(gone.id());

    let detail = bench.close_month_as(&bench.owner(), JULY).await.unwrap();

    assert_eq!(detail.state, MonthState::Closed);
    assert!(
        detail
            .accounts
            .iter()
            .all(|view| view.account.id != gone.id())
    );
    for error in [
        bench
            .close_account_as(&bench.owner(), gone.id(), JULY, Some(10_000))
            .await
            .unwrap_err(),
        bench
            .reopen_account_as(&bench.owner(), gone.id(), JULY)
            .await
            .unwrap_err(),
    ] {
        assert_eq!(code(&error), "not_found");
    }
}

#[tokio::test]
async fn a_removed_account_no_longer_required_is_not_found() {
    let bench = Bench::new();
    bench.only_cash();
    let gone = bench.opened_cash("Caixa antigo");
    bench.set_first(gone.id(), JULY);
    bench.repository.with(|state| {
        let found = state
            .accounts
            .iter_mut()
            .find(|found| found.account.id() == gone.id())
            .unwrap();
        found.account = Account::restore(AccountRecord {
            id: gone.id(),
            company_id: gone.company_id(),
            name: gone.name().to_string(),
            kind: gone.kind(),
            bank: None,
            opening_balance: gone.opening_balance(),
            opening_on: gone.opening_on(),
            version: gone.version(),
            created_at: gone.created_at(),
            deleted_at: Some(start_of(date("2026-06-15"))),
            restored_at: None,
        })
        .unwrap();
    });

    for error in [
        bench
            .close_account_as(&bench.owner(), gone.id(), JULY, Some(10_000))
            .await
            .unwrap_err(),
        bench
            .close_account_as(&bench.owner(), Uuid::now_v7(), JULY, Some(10_000))
            .await
            .unwrap_err(),
        bench
            .reopen_account_as(&bench.owner(), Uuid::now_v7(), JULY)
            .await
            .unwrap_err(),
    ] {
        assert_eq!(code(&error), "not_found");
    }
}

#[tokio::test]
async fn fechar_mes_with_no_required_account_closes_the_month() {
    let bench = Bench::new();
    bench.repository.with(|state| state.accounts.clear());
    let later = Account::new(
        bench.company_id,
        "Caixa de agosto",
        AccountKind::Cash,
        None,
        0,
        date("2026-08-01"),
    )
    .unwrap();
    bench.add_account(later.clone(), StatementMode::WithoutStatement);
    bench.set_first(later.id(), JULY);

    let detail = bench.close_month_as(&bench.owner(), JULY).await.unwrap();

    assert_eq!(detail.state, MonthState::Closed);
    assert_eq!(bench.month_rows(JULY)[0].cause, MonthCloseCause::Manual);
}

#[tokio::test]
async fn the_month_writes_refuse_a_month_outside_2000_to_2100() {
    let bench = Bench::new();
    bench.only_cash();
    for month in ["1999-12-01", "2101-01-01"] {
        let closed = bench
            .close_month_as(&bench.owner(), month)
            .await
            .unwrap_err();
        assert_eq!(code(&closed), "invalid");
        let reopened = bench
            .reopen_month_as(&bench.owner(), month, REASON)
            .await
            .unwrap_err();
        assert_eq!(code(&reopened), "invalid");
    }
}

#[tokio::test]
async fn fechar_mes_refuses_a_month_before_the_oldest_closable_month() {
    let bench = Bench::new();
    bench.only_cash();

    let error = bench
        .close_month_as(&bench.owner(), "2026-06-01")
        .await
        .unwrap_err();

    assert_eq!(code(&error), "invalid");
    assert!(bench.month_rows("2026-06-01").is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_committed_month_write_answers_null_data_when_the_read_after_it_fails() {
    let bench = Bench::new();
    let cash = bench.only_cash();
    bench.stored_close(cash.id(), JULY);
    let reader = bench.reader();
    let _first = reader.gate().enter(bench.company_id).await.unwrap();
    let _second = reader.gate().enter(bench.company_id).await.unwrap();

    let closed = CloseMonthUseCase::new(reader.clone(), bench.repository.clone())
        .handle(&bench.owner(), CloseMonthRequest { month: date(JULY) })
        .await
        .unwrap();
    assert!(closed.data.is_none());
    assert_eq!(bench.month_rows(JULY).len(), 1);

    let reopened = ReopenMonthUseCase::new(reader, bench.repository.clone())
        .handle(
            &bench.owner(),
            ReopenMonthRequest {
                month: date(JULY),
                reason: REASON.to_string(),
            },
        )
        .await
        .unwrap();
    assert!(reopened.data.is_none());
    assert!(bench.month_rows(JULY)[0].reopened);
}

#[tokio::test]
async fn fechar_mes_refuses_a_company_without_accounts() {
    let bench = Bench::new();
    bench.repository.with(|state| state.accounts.clear());

    let error = bench
        .close_month_as(&bench.owner(), JULY)
        .await
        .unwrap_err();

    assert_eq!(code(&error), "invalid");
    match &error {
        UseCaseError::Domain(DomainError::Invalid { field, message }) => {
            assert_eq!(*field, "month");
            assert_eq!(message, "Cadastre uma conta antes de fechar um mês.");
        }
        other => panic!("unexpected: {other:?}"),
    }
    assert!(bench.month_rows(JULY).is_empty());
}

impl Bench {
    async fn reopened_for(&self, actor: &Actor) -> Vec<ReopenedPeriod> {
        ListReopenedUseCase::new(self.reader(), self.repository.clone())
            .handle(actor)
            .await
            .unwrap()
            .data
    }
}

#[tokio::test]
async fn the_other_owners_see_a_reopen_until_a_week_after_it_is_closed_again() {
    let bench = Bench::new();
    let cash = bench.only_cash();
    let (actor, other) = (bench.owner(), bench.owner());
    bench
        .close_account_as(&actor, cash.id(), JULY, Some(10_000))
        .await
        .unwrap();
    bench.reopen_month_as(&actor, JULY, REASON).await.unwrap();

    assert!(bench.reopened_for(&actor).await.is_empty());
    let month_only = bench.reopened_for(&other).await;
    assert_eq!(month_only.len(), 1);
    assert_eq!(month_only[0].account_name, None);
    assert_eq!(month_only[0].months, vec![date(JULY)]);
    assert_eq!(month_only[0].reason, REASON);

    bench.close_month_as(&actor, JULY).await.unwrap();
    assert_eq!(bench.reopened_for(&other).await.len(), 1);
    bench.repository.with(|state| {
        for close in &mut state.month_closes {
            close.closed_at -= chrono::TimeDelta::days(8);
        }
        for reopen in &mut state.reopens {
            reopen.at -= chrono::TimeDelta::days(8);
        }
    });
    assert!(bench.reopened_for(&other).await.is_empty());

    bench
        .reopen_account_as(&actor, cash.id(), JULY)
        .await
        .unwrap();
    let account = bench.reopened_for(&other).await;
    assert_eq!(account.len(), 1);
    assert_eq!(account[0].account_name.as_deref(), Some("Caixa"));
}
