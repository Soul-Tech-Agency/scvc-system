use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::events::{AccountPeriodClosed, AccountPeriodReopened};
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::close::{
    CloseAccountPeriodRequest, CloseAccountPeriodResponse, CloseAccountPeriodUseCase,
};
use super::reopen::{
    ReopenAccountPeriodRequest, ReopenAccountPeriodResponse, ReopenAccountPeriodUseCase,
};
use super::settings::{
    UpdateCloseSettingsRequest, UpdateCloseSettingsResponse, UpdateCloseSettingsUseCase,
};
use crate::application::repositories::fakes::bank_statement_repository::{
    FakeBankStatementRepository, FakeEntry, FakeMonthClose,
};
use crate::application::repositories::traits::bank_statement_repository::{
    CloseRecord, StatementAccount, SystemEntry, SystemOrigin,
};
use crate::application::usecases::bank_statement::upload::tests::Bench;
use crate::application::usecases::fixtures::{Kit, date, owner};
use crate::enterprise::entities::account::Account;
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::statement_mode::StatementMode;

const JULY: &str = "2026-07-01";
const AUGUST: &str = "2026-08-01";
const REASON: &str = "Nota de julho chegou atrasada.";
const EVERY_PERMISSION: &[&str] = &[
    "account:read",
    "account:update",
    "transaction:read",
    "bank_statement:create",
    "bank_statement:reconcile",
];

fn code(error: &UseCaseError) -> &'static str {
    match error {
        UseCaseError::Domain(DomainError::Rule { code, .. })
        | UseCaseError::CloseRefused { code, .. } => code,
        UseCaseError::Domain(DomainError::Invalid { .. }) => "invalid",
        UseCaseError::Conflict { code, .. } => code,
        UseCaseError::Forbidden(_) => "forbidden",
        UseCaseError::NotFound(_) => "not_found",
        UseCaseError::Repository(RepositoryError::Conflict(_)) => "conflict",
        _ => "other",
    }
}

fn message(error: &UseCaseError) -> String {
    match error {
        UseCaseError::Domain(DomainError::Rule { message, .. })
        | UseCaseError::CloseRefused { message, .. }
        | UseCaseError::Domain(DomainError::Invalid { message, .. })
        | UseCaseError::Conflict { message, .. } => message.clone(),
        other => panic!("no message: {other:?}"),
    }
}

impl Bench {
    fn entry(&self, account_id: Uuid, day: &str, amount: i64) -> Uuid {
        let id = Uuid::now_v7();
        let company_id = self.company_id;
        self.repository.with(|state| {
            state.entries.push(FakeEntry {
                company_id,
                account_id,
                entry: SystemEntry {
                    id,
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
        id
    }

    fn first_close(&self, account_id: Uuid, month: &str) {
        self.repository
            .with(|state| state.first_months.push((account_id, date(month))));
    }

    async fn reconciled(&self) {
        let account_id = self.account.id();
        self.first_close(account_id, JULY);
        self.upload_sample(&self.owner()).await.unwrap();
        self.entry(account_id, "2026-06-10", 44_700);
        self.entry(account_id, "2026-07-27", -5_200);
    }

    fn cash(&self) -> Account {
        let account = Account::new(
            self.company_id,
            "Caixa",
            AccountKind::Cash,
            None,
            10_000,
            date("2026-01-01"),
        )
        .unwrap();
        self.add_account(account.clone(), StatementMode::WithoutStatement);
        self.first_close(account.id(), JULY);
        account
    }

    fn closed_month(&self, account_id: Uuid, month: &str) -> Uuid {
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

    fn month_close(&self, month: &str) -> Uuid {
        let close = FakeMonthClose::live(self.company_id, date(month));
        let id = close.id;
        self.repository.with(|state| state.month_closes.push(close));
        id
    }

    async fn close_account(
        &self,
        actor: &Actor,
        account_id: Uuid,
        month: &str,
        counted: Option<i64>,
    ) -> Result<CloseAccountPeriodResponse, UseCaseError> {
        CloseAccountPeriodUseCase::new(
            self.reader(),
            self.repository.clone(),
            self.repository.clone(),
        )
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

    async fn close(
        &self,
        actor: &Actor,
        month: &str,
    ) -> Result<CloseAccountPeriodResponse, UseCaseError> {
        self.close_account(actor, self.account.id(), month, None)
            .await
    }

    async fn reopen(
        &self,
        actor: &Actor,
        month: &str,
        reason: &str,
    ) -> Result<ReopenAccountPeriodResponse, UseCaseError> {
        ReopenAccountPeriodUseCase::new(
            self.repository.clone(),
            self.repository.clone(),
            self.repository.clone(),
        )
        .handle(
            actor,
            ReopenAccountPeriodRequest {
                account_id: self.account.id(),
                month: date(month),
                reason: reason.to_string(),
            },
        )
        .await
    }

    fn live_months(&self, account_id: Uuid) -> Vec<NaiveDate> {
        self.repository.with(|state| {
            let mut months: Vec<NaiveDate> = state
                .closes
                .iter()
                .filter(|(account, close)| *account == account_id && !close.reopened)
                .map(|(_, close)| close.month)
                .collect();
            months.sort();
            months
        })
    }

    fn account_close_action(&self) -> ActionPerformed {
        self.repository.with(|state| {
            state
                .actions
                .iter()
                .rfind(|action| action.action == "finance.account_period.close")
                .cloned()
                .unwrap()
        })
    }

    fn event_types(&self) -> Vec<String> {
        self.repository.with(|state| {
            state
                .events
                .iter()
                .map(|event| event.event_type.clone())
                .collect()
        })
    }
}

#[tokio::test]
async fn closes_a_reconciled_bank_month_with_the_statement_figures() {
    let bench = Bench::new();
    bench.reconciled().await;
    let actor = bench.owner();
    bench
        .members
        .set(bench.company_id, actor.user_id().unwrap(), "Marco");

    let closed = bench.close(&actor, JULY).await.unwrap().data;

    assert_eq!(closed.record.month, date(JULY));
    assert_eq!(
        (
            closed.record.system_balance,
            closed.record.compared_balance,
            closed.record.compared_source.as_str()
        ),
        (39_500, 39_500, "ledger")
    );
    assert_eq!(closed.closed_by_name.as_deref(), Some("Marco"));
    assert!(closed.month_closed);
    assert_eq!(bench.live_months(bench.account.id()), [date(JULY)]);
    let action = bench.account_close_action();
    assert_eq!(action.action, "finance.account_period.close");
    assert_eq!(action.entity_id, closed.record.id);
    let after = action.after.unwrap();
    assert_eq!(after["month"], "2026-07");
    assert_eq!(after["compared_source"], "ledger");
    assert_eq!(after["matched_lines"], 1);
    assert_eq!(
        after["statement_id"],
        serde_json::json!(bench.stored().id())
    );
    let event: AccountPeriodClosed = bench
        .repository
        .with(|state| state.events[0].decode().unwrap());
    assert_eq!(
        (event.account_id, event.month, event.close_id),
        (bench.account.id(), date(JULY), closed.record.id)
    );
}

#[tokio::test]
async fn closes_an_account_without_statement_with_the_counted_balance() {
    let bench = Bench::new();
    let cash = bench.cash();
    bench.entry(cash.id(), "2026-07-03", -2_500);

    let closed = bench
        .close_account(&bench.owner(), cash.id(), JULY, Some(7_500))
        .await
        .unwrap()
        .data;

    assert_eq!(closed.record.compared_source, "counted");
    assert_eq!(closed.record.compared_balance, 7_500);
    assert_eq!(
        bench.last_action().after.unwrap()["statement_id"],
        serde_json::Value::Null
    );
}

#[tokio::test]
async fn refuses_a_counted_balance_that_differs_from_the_system_balance() {
    let bench = Bench::new();
    let cash = bench.cash();
    let writes = bench.writes();

    let refused = bench
        .close_account(&bench.owner(), cash.id(), JULY, Some(9_000))
        .await
        .unwrap_err();

    assert_eq!(code(&refused), "counted_balance_differs");
    assert_eq!(
        message(&refused),
        "O saldo contado (R$ 90,00) difere do saldo do sistema (R$ 100,00). Acerte os lançamentos antes de fechar."
    );
    assert_eq!(bench.writes(), writes);
}

#[tokio::test]
async fn refuses_a_close_without_statement_without_the_counted_balance() {
    let bench = Bench::new();
    let cash = bench.cash();

    let refused = bench
        .close_account(&bench.owner(), cash.id(), JULY, None)
        .await
        .unwrap_err();

    assert_eq!(code(&refused), "invalid");
    assert_eq!(message(&refused), "Informe o saldo contado.");
}

#[tokio::test]
async fn refuses_a_counted_balance_on_an_account_with_statement() {
    let bench = Bench::new();
    bench.reconciled().await;

    let refused = bench
        .close_account(&bench.owner(), bench.account.id(), JULY, Some(39_500))
        .await
        .unwrap_err();

    assert_eq!(code(&refused), "invalid");
    assert!(bench.live_months(bench.account.id()).is_empty());
}

#[tokio::test]
async fn refuses_a_month_with_a_line_missing_in_the_system() {
    let bench = Bench::new();
    let account_id = bench.account.id();
    bench.first_close(account_id, JULY);
    bench.upload_sample(&bench.owner()).await.unwrap();
    bench.entry(account_id, "2026-06-10", 39_500);

    let refused = bench.close(&bench.owner(), JULY).await.unwrap_err();

    assert_eq!(code(&refused), "period_not_reconciled");
    assert_eq!(message(&refused), "Ainda há 1 diferença.");
    bench.entry(account_id, "2026-07-30", -100);
    let refused = bench.close(&bench.owner(), JULY).await.unwrap_err();
    assert_eq!(message(&refused), "Ainda há 2 diferenças.");
}

#[tokio::test]
async fn refuses_a_month_whose_balance_differs_from_the_statement() {
    let bench = Bench::new();
    let account_id = bench.account.id();
    bench.first_close(account_id, JULY);
    bench.upload_sample(&bench.owner()).await.unwrap();
    bench.entry(account_id, "2026-06-10", 45_200);
    bench.entry(account_id, "2026-07-27", -5_200);

    let refused = bench.close(&bench.owner(), JULY).await.unwrap_err();

    assert_eq!(code(&refused), "period_not_reconciled");
    assert_eq!(
        message(&refused),
        "O saldo do sistema difere do extrato em R$ 5,00."
    );
}

#[tokio::test]
async fn refuses_a_bank_month_without_statement_or_without_its_balance() {
    let bench = Bench::new();
    bench.first_close(bench.account.id(), JULY);
    let refused = bench.close(&bench.owner(), JULY).await.unwrap_err();
    assert_eq!(
        (code(&refused), message(&refused).as_str()),
        ("period_not_reconciled", "Envie o extrato para conciliar.")
    );

    bench.stored_without_ledger().await;
    let refused = bench.close(&bench.owner(), JULY).await.unwrap_err();
    assert_eq!(
        (code(&refused), message(&refused).as_str()),
        ("period_not_reconciled", "Informe o saldo do extrato.")
    );
}

#[tokio::test]
async fn refuses_an_account_without_a_first_month() {
    let bench = Bench::new();
    bench.upload_sample(&bench.owner()).await.unwrap();

    let refused = bench.close(&bench.owner(), JULY).await.unwrap_err();

    assert_eq!(code(&refused), "first_close_month_missing");
    assert_eq!(
        message(&refused),
        "Escolha o primeiro mês a fechar desta conta."
    );
}

#[tokio::test]
async fn refuses_a_month_out_of_order_naming_the_next_month_to_close() {
    let bench = Bench::new();
    let cash = bench.cash();

    let refused = bench
        .close_account(&bench.owner(), cash.id(), AUGUST, Some(10_000))
        .await
        .unwrap_err();

    assert_eq!(code(&refused), "period_close_order");
    assert_eq!(message(&refused), "Feche 07/2026 desta conta antes.");
}

#[tokio::test]
async fn refuses_a_month_before_the_first_month_without_naming_one() {
    let bench = Bench::new();
    let cash = bench.cash();

    let refused = bench
        .close_account(&bench.owner(), cash.id(), "2026-06-01", Some(10_000))
        .await
        .unwrap_err();

    assert_eq!(code(&refused), "period_close_order");
    assert_eq!(
        message(&refused),
        "Esta conta só fecha a partir do primeiro mês escolhido nas configurações."
    );
}

#[tokio::test]
async fn closes_the_next_month_once_the_previous_one_is_closed() {
    let bench = Bench::new();
    let cash = bench.cash();
    bench
        .close_account(&bench.owner(), cash.id(), JULY, Some(10_000))
        .await
        .unwrap();

    bench
        .close_account(&bench.owner(), cash.id(), AUGUST, Some(10_000))
        .await
        .unwrap();

    assert_eq!(bench.live_months(cash.id()), [date(JULY), date(AUGUST)]);
}

#[tokio::test]
async fn refuses_the_current_month() {
    let bench = Bench::new();
    let cash = bench.cash();
    let current = crate::enterprise::entities::bank_statement::first_day(
        crate::enterprise::value_objects::calendar::today(),
    );

    let refused = CloseAccountPeriodUseCase::new(
        bench.reader(),
        bench.repository.clone(),
        bench.repository.clone(),
    )
    .handle(
        &bench.owner(),
        CloseAccountPeriodRequest {
            account_id: cash.id(),
            month: current,
            counted_balance_cents: Some(10_000),
        },
    )
    .await
    .unwrap_err();

    assert_eq!(code(&refused), "period_not_ended");
}

#[tokio::test]
async fn a_second_close_answers_period_already_closed_and_writes_nothing() {
    let bench = Bench::new();
    bench.reconciled().await;
    bench.close(&bench.owner(), JULY).await.unwrap();
    let writes = bench.writes();

    let refused = bench.close(&bench.owner(), JULY).await.unwrap_err();

    assert_eq!(code(&refused), "period_already_closed");
    assert_eq!(bench.writes(), writes);
}

#[tokio::test]
async fn a_close_that_loses_the_race_to_the_same_close_answers_period_already_closed() {
    let bench = Bench::new();
    let cash = bench.cash();
    let id = cash.id();
    bench.repository.with(|state| {
        state.before_write = Some(Box::new(move |state| {
            state.closes.push((
                id,
                CloseRecord {
                    id: Uuid::now_v7(),
                    month: date(JULY),
                    closed_by: Uuid::now_v7(),
                    closed_at: Utc::now(),
                    system_balance: 10_000,
                    compared_balance: 10_000,
                    compared_source: "counted".to_string(),
                    reopened: false,
                },
            ));
        }))
    });

    let refused = bench
        .close_account(&bench.owner(), id, JULY, Some(10_000))
        .await
        .unwrap_err();

    assert_eq!(code(&refused), "period_already_closed");
    assert_eq!(bench.live_months(id).len(), 1);
}

#[tokio::test]
async fn a_close_whose_data_changed_after_the_check_answers_conflict_and_writes_nothing() {
    let bench = Bench::new();
    bench.reconciled().await;
    let (company_id, account_id) = (bench.company_id, bench.account.id());
    bench.repository.with(|state| {
        state.before_write = Some(Box::new(move |state| {
            state.entries.push(FakeEntry {
                company_id,
                account_id,
                entry: SystemEntry {
                    id: Uuid::now_v7(),
                    occurred_on: date("2026-07-29"),
                    amount: -300,
                    origin: SystemOrigin::Manual,
                    description: "Tarifa".to_string(),
                    category_name: None,
                    counterpart_account_id: None,
                    counterpart_account_name: None,
                    title_id: None,
                    partner_id: None,
                },
            });
        }))
    });
    let writes = bench.writes();

    let refused = bench.close(&bench.owner(), JULY).await.unwrap_err();

    assert_eq!(code(&refused), "conflict");
    assert_eq!(bench.writes(), writes);
    assert!(bench.live_months(account_id).is_empty());
    assert!(bench.event_types().is_empty());
}

#[tokio::test]
async fn only_the_owner_closes() {
    let bench = Bench::new();
    bench.reconciled().await;
    let writes = bench.writes();

    for actor in [
        bench.member(EVERY_PERMISSION),
        bench.integration(EVERY_PERMISSION),
        bench.assistant(),
    ] {
        let refused = bench.close(&actor, JULY).await.unwrap_err();
        assert_eq!(code(&refused), "forbidden");
    }
    assert_eq!(bench.writes(), writes);
}

#[tokio::test]
async fn another_company_s_owner_does_not_find_the_account() {
    let bench = Bench::new();
    bench.reconciled().await;

    let refused = bench.close(&owner(Uuid::now_v7()), JULY).await.unwrap_err();

    assert_eq!(code(&refused), "not_found");
    let refused = bench
        .reopen(&owner(Uuid::now_v7()), JULY, REASON)
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "not_found");
}

#[tokio::test]
async fn a_reopened_month_closes_again_on_current_data_with_the_same_statement() {
    let bench = Bench::new();
    bench.reconciled().await;
    let first = bench.close(&bench.owner(), JULY).await.unwrap().data;
    bench.reopen(&bench.owner(), JULY, REASON).await.unwrap();
    let extra = bench.entry(bench.account.id(), "2026-07-28", -100);
    let refused = bench.close(&bench.owner(), JULY).await.unwrap_err();
    assert_eq!(message(&refused), "Ainda há 1 diferença.");
    bench
        .repository
        .with(|state| state.entries.retain(|stored| stored.entry.id != extra));

    let again = bench.close(&bench.owner(), JULY).await.unwrap().data;

    assert_ne!(again.record.id, first.record.id);
    assert_eq!(bench.live_months(bench.account.id()), [date(JULY)]);
    let rows = bench.repository.with(|state| {
        state
            .closes
            .iter()
            .filter(|(_, close)| close.month == date(JULY))
            .count()
    });
    assert_eq!(rows, 2);
    assert_eq!(
        bench.account_close_action().after.unwrap()["statement_id"],
        serde_json::json!(bench.stored().id())
    );
}

#[tokio::test]
async fn reopens_the_month_every_later_close_and_the_month_closes_that_needed_them() {
    let bench = Bench::new();
    let account_id = bench.account.id();
    bench.closed_month(account_id, "2026-06-01");
    let july = bench.closed_month(account_id, JULY);
    let august = bench.closed_month(account_id, AUGUST);
    let july_month = bench.month_close(JULY);
    bench.month_close("2026-06-01");
    let actor = bench.owner();

    let reopened = bench
        .reopen(&actor, JULY, "  Nota de julho chegou atrasada.  ")
        .await
        .unwrap()
        .data;

    assert_eq!(reopened.account_months, [date(JULY), date(AUGUST)]);
    assert_eq!(reopened.company_months, [date(JULY)]);
    assert_eq!(bench.live_months(account_id), [date("2026-06-01")]);
    let reopens = bench.repository.with(|state| state.reopens.clone());
    let causes: Vec<(Uuid, &str, &str)> = reopens
        .iter()
        .map(|found| (found.close_id, found.cause, found.reason.as_str()))
        .collect();
    assert_eq!(
        causes,
        [
            (july, "account", REASON),
            (august, "earlier_account", REASON),
            (july_month, "account_reopen", REASON),
        ]
    );
    let action = bench.last_action();
    assert_eq!(action.action, "finance.account_period.reopen");
    assert_eq!(action.entity_id, july);
    assert_eq!(action.personal_fields, ["/reason"]);
    assert_eq!(action.after.as_ref().unwrap()["reason"], REASON);
    let (event, month_audit) = bench.repository.with(|state| {
        (
            state.events[0].decode::<AccountPeriodReopened>().unwrap(),
            state.events[1].decode::<ActionPerformed>().unwrap(),
        )
    });
    assert_eq!(event.months, [date(JULY), date(AUGUST)]);
    assert_eq!(event.company_months, [date(JULY)]);
    assert_eq!(event.reason, REASON);
    assert_eq!(event.reopened_by, actor.user_id().unwrap());
    assert_eq!(event.account_name.as_deref(), Some("Sicredi Marco"));
    assert_eq!(month_audit.action, "finance.month_period.reopen");
    assert_eq!(month_audit.entity_id, july_month);
    assert_eq!(month_audit.personal_fields, ["/reason"]);
    assert_eq!(
        bench.event_types(),
        ["AccountPeriodReopened", "ActionPerformed"]
    );
}

#[tokio::test]
async fn refuses_a_reason_outside_10_to_200_characters_or_with_control_characters() {
    let bench = Bench::new();
    bench.closed_month(bench.account.id(), JULY);

    for (reason, text) in [
        ("curto", "O motivo precisa ter de 10 a 200 caracteres."),
        (
            &"a".repeat(201) as &str,
            "O motivo precisa ter de 10 a 200 caracteres.",
        ),
        (
            "Nota de julho\nchegou atrasada",
            "O motivo tem caracteres inválidos.",
        ),
    ] {
        let refused = bench
            .reopen(&bench.owner(), JULY, reason)
            .await
            .unwrap_err();
        assert_eq!(
            (code(&refused), message(&refused).as_str()),
            ("invalid", text)
        );
    }
    assert_eq!(bench.live_months(bench.account.id()), [date(JULY)]);
}

#[tokio::test]
async fn a_month_never_closed_or_already_reopened_answers_period_not_closed() {
    let bench = Bench::new();
    let refused = bench
        .reopen(&bench.owner(), JULY, REASON)
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "period_not_closed");
    assert_eq!(message(&refused), "Essa conta já tinha sido reaberta.");

    bench.closed_month(bench.account.id(), JULY);
    bench.reopen(&bench.owner(), JULY, REASON).await.unwrap();
    let writes = bench.writes();
    let refused = bench
        .reopen(&bench.owner(), JULY, REASON)
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "period_not_closed");
    assert_eq!(bench.writes(), writes);
}

#[tokio::test]
async fn a_reopen_that_loses_the_race_to_another_reopen_answers_period_not_closed() {
    let bench = Bench::new();
    let account_id = bench.account.id();
    bench.closed_month(account_id, JULY);
    bench.repository.with(|state| {
        state.before_write = Some(Box::new(|state| {
            for (_, close) in &mut state.closes {
                close.reopened = true;
            }
        }))
    });

    let refused = bench
        .reopen(&bench.owner(), JULY, REASON)
        .await
        .unwrap_err();

    assert_eq!(code(&refused), "period_not_closed");
}

#[tokio::test]
async fn a_reopen_whose_closes_changed_after_the_read_answers_conflict_and_writes_nothing() {
    let bench = Bench::new();
    let account_id = bench.account.id();
    bench.closed_month(account_id, JULY);
    bench.repository.with(|state| {
        state.before_write = Some(Box::new(move |state| {
            state.closes.push((
                account_id,
                CloseRecord {
                    id: Uuid::now_v7(),
                    month: date(AUGUST),
                    closed_by: Uuid::now_v7(),
                    closed_at: Utc::now(),
                    system_balance: 0,
                    compared_balance: 0,
                    compared_source: "counted".to_string(),
                    reopened: false,
                },
            ));
        }))
    });
    let writes = bench.writes();

    let refused = bench
        .reopen(&bench.owner(), JULY, REASON)
        .await
        .unwrap_err();

    assert_eq!(code(&refused), "conflict");
    assert_eq!(bench.writes(), writes);
    assert_eq!(bench.live_months(account_id), [date(JULY), date(AUGUST)]);
}

#[tokio::test]
async fn only_the_owner_reopens() {
    let bench = Bench::new();
    bench.closed_month(bench.account.id(), JULY);

    for actor in [
        bench.member(EVERY_PERMISSION),
        bench.integration(EVERY_PERMISSION),
        bench.assistant(),
    ] {
        let refused = bench.reopen(&actor, JULY, REASON).await.unwrap_err();
        assert_eq!(code(&refused), "forbidden");
    }
    assert_eq!(bench.live_months(bench.account.id()), [date(JULY)]);
}

struct SettingsBench {
    kit: Kit,
    repository: Arc<FakeBankStatementRepository>,
    bank: Account,
    cash: Account,
}

impl SettingsBench {
    fn new() -> Self {
        let kit = Kit::new();
        let bank = kit.bank_account("Sicredi", 0);
        let cash = kit.account("Caixa", 0);
        let repository = Arc::new(FakeBankStatementRepository::default());
        repository.with(|state| {
            for account in [&bank, &cash] {
                state.accounts.push(StatementAccount {
                    account: account.clone(),
                    mode: StatementMode::of(account.kind(), None),
                });
            }
        });
        Self {
            kit,
            repository,
            bank,
            cash,
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        account: &Account,
        mode: Option<&str>,
        first: Option<&str>,
        version: i64,
    ) -> Result<UpdateCloseSettingsResponse, UseCaseError> {
        UpdateCloseSettingsUseCase::new(
            self.repository.clone(),
            self.repository.clone(),
            self.kit.repositories.accounts.clone(),
        )
        .handle(
            actor,
            UpdateCloseSettingsRequest {
                account_id: account.id(),
                statement_mode: mode.map(str::to_string),
                first_close_month: first.map(str::to_string),
                version,
            },
        )
        .await
    }

    fn writes(&self) -> usize {
        self.repository.with(|state| state.writes)
    }
}

#[tokio::test]
async fn saves_the_mode_and_the_first_month_and_audits_both() {
    let bench = SettingsBench::new();
    let actor = bench.kit.owner();

    let saved = bench
        .save(
            &actor,
            &bench.bank,
            Some("without_statement"),
            Some("2026-10"),
            0,
        )
        .await
        .unwrap();

    assert_eq!(saved.account.account.id(), bench.bank.id());
    assert_eq!(
        saved.account.close.statement_mode,
        StatementMode::WithoutStatement
    );
    assert_eq!(
        saved.account.close.first_close_month,
        Some(date("2026-10-01"))
    );
    assert_eq!(saved.account.close.version, 1);
    let action = bench
        .repository
        .with(|state| state.actions.last().cloned().unwrap());
    assert_eq!(action.action, "finance.account_close_settings.update");
    assert_eq!(action.before.unwrap()["statement_mode"], "with_statement");
    let after = action.after.unwrap();
    assert_eq!(
        (
            after["statement_mode"].as_str(),
            after["first_close_month"].as_str(),
            after["version"].as_i64()
        ),
        (Some("without_statement"), Some("2026-10"), Some(1))
    );

    let again = bench
        .save(&actor, &bench.bank, None, Some("2026-11"), 1)
        .await
        .unwrap();
    assert_eq!(
        again.account.close.statement_mode,
        StatementMode::WithoutStatement
    );
    assert_eq!(again.account.close.version, 2);
}

#[tokio::test]
async fn a_cash_or_card_account_never_takes_a_statement() {
    let bench = SettingsBench::new();

    let refused = bench
        .save(
            &bench.kit.owner(),
            &bench.cash,
            Some("with_statement"),
            None,
            0,
        )
        .await
        .unwrap_err();

    assert_eq!(code(&refused), "invalid");
    assert_eq!(message(&refused), "Só contas bancárias recebem extrato.");
    assert_eq!(bench.writes(), 0);
}

#[tokio::test]
async fn refuses_a_malformed_month_or_mode() {
    let bench = SettingsBench::new();
    for (mode, first) in [(None, Some("10/2026")), (Some("monthly"), None)] {
        let refused = bench
            .save(&bench.kit.owner(), &bench.bank, mode, first, 0)
            .await
            .unwrap_err();
        assert_eq!(code(&refused), "invalid");
    }
}

#[tokio::test]
async fn the_settings_are_locked_while_the_account_has_a_closed_month() {
    let bench = SettingsBench::new();
    let id = bench.bank.id();
    bench.repository.with(|state| {
        state.closes.push((
            id,
            CloseRecord {
                id: Uuid::now_v7(),
                month: date(JULY),
                closed_by: Uuid::now_v7(),
                closed_at: Utc::now(),
                system_balance: 0,
                compared_balance: 0,
                compared_source: "counted".to_string(),
                reopened: false,
            },
        ))
    });

    let refused = bench
        .save(&bench.kit.owner(), &bench.bank, None, Some("2026-10"), 0)
        .await
        .unwrap_err();

    assert_eq!(code(&refused), "close_settings_locked");
    assert_eq!(
        message(&refused),
        "Não dá para mudar com meses fechados. Reabra a conta antes."
    );
    assert_eq!(bench.writes(), 0);
}

#[tokio::test]
async fn a_close_committed_after_the_read_still_locks_the_settings() {
    let bench = SettingsBench::new();
    let id = bench.bank.id();
    bench.repository.with(|state| {
        state.before_write = Some(Box::new(move |state| {
            state.closes.push((
                id,
                CloseRecord {
                    id: Uuid::now_v7(),
                    month: date(JULY),
                    closed_by: Uuid::now_v7(),
                    closed_at: Utc::now(),
                    system_balance: 0,
                    compared_balance: 0,
                    compared_source: "counted".to_string(),
                    reopened: false,
                },
            ));
        }))
    });

    let refused = bench
        .save(&bench.kit.owner(), &bench.bank, None, Some("2026-10"), 0)
        .await
        .unwrap_err();

    assert_eq!(code(&refused), "close_settings_locked");
}

#[tokio::test]
async fn leaving_the_statement_is_refused_while_a_statement_was_sent() {
    let statements = Bench::new();
    statements.upload_sample(&statements.owner()).await.unwrap();
    let bench = SettingsBench::new();
    let stored = statements.stored();
    let id = bench.bank.id();
    bench.repository.with(|state| {
        let statement = crate::enterprise::entities::bank_statement::BankStatement::restore(
            crate::enterprise::entities::bank_statement::BankStatementRecord {
                id: stored.id(),
                company_id: bench.kit.company_id,
                account_id: id,
                month: stored.month(),
                file_id: stored.file_id(),
                sha256: *stored.sha256(),
                size_bytes: stored.size_bytes(),
                period_start: stored.period_start(),
                period_end: stored.period_end(),
                ledger: stored.ledger(),
                typed: stored.typed(),
                line_count_file: stored.line_count_file(),
                uploaded_by: stored.uploaded_by(),
                uploaded_at: stored.uploaded_at(),
                retain_until: stored.retain_until(),
                version: stored.version(),
                lines: stored.lines().to_vec(),
            },
        )
        .unwrap();
        state.statements.push((statement, Vec::new()));
    });

    let refused = bench
        .save(
            &bench.kit.owner(),
            &bench.bank,
            Some("without_statement"),
            None,
            0,
        )
        .await
        .unwrap_err();

    assert_eq!(code(&refused), "close_settings_locked");
    assert_eq!(
        message(&refused),
        "Esta conta tem extrato enviado em 07/2026."
    );
    assert_eq!(bench.writes(), 0);
}

#[tokio::test]
async fn a_stale_settings_version_answers_conflict() {
    let bench = SettingsBench::new();
    bench
        .save(&bench.kit.owner(), &bench.bank, None, Some("2026-10"), 0)
        .await
        .unwrap();

    let refused = bench
        .save(&bench.kit.owner(), &bench.bank, None, Some("2026-11"), 0)
        .await
        .unwrap_err();

    assert_eq!(code(&refused), "conflict");
    assert_eq!(bench.writes(), 1);
}

#[tokio::test]
async fn only_the_owner_changes_the_settings_and_another_company_finds_nothing() {
    let bench = SettingsBench::new();
    let company_id = bench.kit.company_id;
    let key = Actor::integration(
        None,
        Uuid::now_v7(),
        company_id,
        EVERY_PERMISSION
            .iter()
            .map(|value| value.to_string())
            .collect(),
    );
    for actor in [
        bench.kit.member(EVERY_PERMISSION),
        key,
        bench.kit.owner().with_assistant_connection(Uuid::now_v7()),
    ] {
        let refused = bench
            .save(&actor, &bench.bank, None, Some("2026-10"), 0)
            .await
            .unwrap_err();
        assert_eq!(code(&refused), "forbidden");
    }
    let refused = bench
        .save(
            &owner(Uuid::now_v7()),
            &bench.bank,
            None,
            Some("2026-10"),
            0,
        )
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "not_found");
    assert_eq!(bench.writes(), 0);
}

#[test]
fn every_close_refusal_has_its_code_and_text() {
    use crate::enterprise::statement::close_check::CloseBlock;
    let month = date(JULY);
    let cases = [
        (CloseBlock::PeriodAlreadyClosed, "period_already_closed"),
        (CloseBlock::PeriodNotEnded, "period_not_ended"),
        (
            CloseBlock::FirstCloseMonthMissing,
            "first_close_month_missing",
        ),
        (
            CloseBlock::PeriodCloseOrder { month: None },
            "period_close_order",
        ),
        (CloseBlock::StatementMissing, "period_not_reconciled"),
        (CloseBlock::StatementBalanceMissing, "period_not_reconciled"),
        (
            CloseBlock::PeriodNotReconciled {
                differences: 0,
                difference: -500,
            },
            "period_not_reconciled",
        ),
    ];
    for (block, expected) in cases {
        let error = super::refusal(block, month);
        assert_eq!(code(&error), expected, "{block:?}");
    }
    assert!(matches!(
        super::refusal(
            CloseBlock::PeriodNotReconciled {
                differences: 3,
                difference: -500
            },
            month
        ),
        UseCaseError::CloseRefused {
            code: "period_not_reconciled",
            month: None,
            differences: Some(3),
            difference_cents: Some(-500),
            ..
        }
    ));
    let next = month.checked_add_months(chrono::Months::new(1)).unwrap();
    assert!(matches!(
        super::refusal(CloseBlock::PeriodCloseOrder { month: Some(next) }, month),
        UseCaseError::CloseRefused {
            code: "period_close_order",
            month: Some(found),
            differences: None,
            difference_cents: None,
            ..
        } if found == next
    ));
    assert_eq!(
        message(&super::refusal(
            CloseBlock::PeriodNotReconciled {
                differences: 0,
                difference: -500
            },
            month
        )),
        "O saldo do sistema difere do extrato em R$ 5,00."
    );
}

#[tokio::test]
async fn the_account_read_shows_the_last_live_close_of_its_own_company_only() {
    use crate::application::repositories::fakes::FakeClose;
    use crate::application::usecases::account::get::{GetAccountRequest, GetAccountUseCase};
    let kit = Kit::new();
    let cash = kit.account("Caixa", 0);
    let (company_id, account_id) = (kit.company_id, cash.id());
    kit.store.seed(|state| {
        for (company, month) in [
            (company_id, JULY),
            (company_id, AUGUST),
            (Uuid::now_v7(), "2026-09-01"),
        ] {
            state.period_closes.push(FakeClose {
                company_id: company,
                account_id,
                month: date(month),
            });
        }
    });

    let read = GetAccountUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), GetAccountRequest { id: account_id })
        .await
        .unwrap()
        .data;

    assert_eq!(read.close.last_closed_month, Some(date(AUGUST)));
    assert_eq!(read.close.statement_mode, StatementMode::WithoutStatement);
    assert_eq!(
        (read.close.first_close_month, read.close.version),
        (None, 0)
    );
}

#[tokio::test]
async fn the_first_close_month_outside_2000_to_2100_is_invalid() {
    let bench = SettingsBench::new();
    for first in ["1999-12", "2101-01"] {
        let error = bench
            .save(&bench.kit.owner(), &bench.cash, None, Some(first), 0)
            .await
            .unwrap_err();
        assert_eq!(code(&error), "invalid");
    }
    assert!(
        bench
            .save(&bench.kit.owner(), &bench.cash, None, Some("2026-07"), 0)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn an_account_close_outside_2000_to_2100_is_invalid_before_any_read() {
    let bench = Bench::new();
    let error = bench
        .close_account(&bench.owner(), Uuid::now_v7(), "1999-12-01", Some(0))
        .await
        .unwrap_err();
    assert_eq!(code(&error), "invalid");
}
