use chrono::Utc;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::matches::{
    CreateMatchRequest, CreateMatchResponse, CreateMatchUseCase, RemoveMatchRequest,
    RemoveMatchResponse, RemoveMatchUseCase,
};
use super::reconciliation::{
    GetReconciliationRequest, GetReconciliationResponse, GetReconciliationUseCase, SystemRow,
};
use super::upload::tests::Bench;
use super::{ACCOUNT_READ, RECONCILE, TRANSACTION_READ, UPLOAD};
use crate::application::repositories::fakes::bank_statement_repository::{FakeEntry, FakeMatch};
use crate::application::repositories::traits::bank_statement_repository::{
    CloseRecord, SystemEntry, SystemOrigin,
};
use crate::application::usecases::fixtures::{WITHOUT_PAY, assert_text_is_absent, date, owner};
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::intercompany_payment::{
    AccountSide, IntercompanyPayment, IntercompanyPaymentData, PaymentSnapshots,
};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::statement::close_check::{AccountState, CloseBlock};
use crate::enterprise::statement::reconcile::{Exclusion, MAX_SYSTEM_ROWS, MatchKind};
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

const JULY: &str = "2026-07-01";
const READS: [&str; 2] = [TRANSACTION_READ, ACCOUNT_READ];

fn entry(occurred_on: &str, amount: i64) -> SystemEntry {
    SystemEntry {
        id: Uuid::now_v7(),
        occurred_on: date(occurred_on),
        amount,
        origin: SystemOrigin::Manual,
        description: "Tarifa".to_string(),
        category_name: Some("Tarifas".to_string()),
        counterpart_account_id: None,
        counterpart_account_name: None,
        title_id: None,
        partner_id: None,
    }
}

fn code(error: &UseCaseError) -> &'static str {
    match error {
        UseCaseError::Domain(DomainError::Rule { code, .. }) => code,
        UseCaseError::PeriodClosed { .. } => "period_closed",
        UseCaseError::Domain(DomainError::Invalid { .. }) => "invalid",
        UseCaseError::Conflict { code, .. } => code,
        UseCaseError::Forbidden(_) => "forbidden",
        UseCaseError::Unauthenticated => "unauthenticated",
        UseCaseError::NotFound(_) => "not_found",
        UseCaseError::Repository(_) => "repository",
        _ => "other",
    }
}

fn message(error: &UseCaseError) -> String {
    error.to_string()
}

impl Bench {
    fn add_entry(&self, entry: SystemEntry) -> Uuid {
        let (company_id, account_id, id) = (self.company_id, self.account.id(), entry.id);
        self.repository.with(|state| {
            state.entries.push(FakeEntry {
                company_id,
                account_id,
                entry,
            })
        });
        id
    }

    fn reconciler(&self, extra: &[&str]) -> Actor {
        let mut granted = vec![RECONCILE, TRANSACTION_READ, ACCOUNT_READ];
        granted.extend_from_slice(extra);
        self.member(&granted)
    }

    fn line_id(&self) -> Uuid {
        self.stored().lines()[0].id
    }

    fn matches(&self) -> Vec<FakeMatch> {
        self.repository.with(|state| state.matches.clone())
    }

    fn exclusions(&self) -> Vec<Exclusion> {
        self.repository
            .with(|state| state.exclusions.iter().map(|(_, pair)| *pair).collect())
    }

    fn live_close(&self, month: &str, reopened: bool) -> Uuid {
        let (account_id, id) = (self.account.id(), Uuid::now_v7());
        self.repository.with(|state| {
            state.closes.push((
                account_id,
                CloseRecord {
                    id,
                    month: date(month),
                    closed_by: Uuid::now_v7(),
                    closed_at: Utc::now(),
                    system_balance: 43_700,
                    compared_balance: 43_700,
                    compared_source: "ledger".to_string(),
                    reopened,
                },
            ))
        });
        id
    }

    fn first_month(&self, month: &str) {
        let account_id = self.account.id();
        self.repository
            .with(|state| state.first_months.push((account_id, date(month))));
    }

    async fn read(&self, actor: &Actor) -> Result<GetReconciliationResponse, UseCaseError> {
        self.read_month(actor, JULY).await
    }

    async fn read_month(
        &self,
        actor: &Actor,
        month: &str,
    ) -> Result<GetReconciliationResponse, UseCaseError> {
        GetReconciliationUseCase::new(self.reader())
            .handle(
                actor,
                GetReconciliationRequest {
                    account_id: self.account.id(),
                    month: date(month),
                },
            )
            .await
    }

    async fn create_match(
        &self,
        actor: &Actor,
        line_ids: Vec<Uuid>,
        transaction_ids: Vec<Uuid>,
    ) -> Result<CreateMatchResponse, UseCaseError> {
        CreateMatchUseCase::new(self.reader())
            .handle(
                actor,
                CreateMatchRequest {
                    account_id: self.account.id(),
                    month: date(JULY),
                    line_ids,
                    transaction_ids,
                },
            )
            .await
    }

    async fn remove_match(
        &self,
        actor: &Actor,
        match_id: Uuid,
    ) -> Result<RemoveMatchResponse, UseCaseError> {
        RemoveMatchUseCase::new(self.reader())
            .handle(
                actor,
                RemoveMatchRequest {
                    account_id: self.account.id(),
                    month: date(JULY),
                    match_id,
                },
            )
            .await
    }
}

async fn with_sample() -> Bench {
    let bench = Bench::new();
    bench.upload_sample(&bench.owner()).await.unwrap();
    bench
}

#[tokio::test]
async fn matches_the_only_transaction_within_three_days_and_lists_the_rest() {
    let bench = with_sample().await;
    let fee = bench.add_entry(entry("2026-07-25", -4_700));
    let deposit = bench.add_entry(entry("2026-07-10", 100_000));
    bench.add_entry(entry("2026-08-02", -900));

    let view = bench.read(&bench.owner()).await.unwrap().data;

    assert_eq!(view.matched.len(), 1);
    assert_eq!(view.matched[0].kind, MatchKind::Automatic);
    assert_eq!(view.matched[0].id, bench.line_id());
    assert_eq!(view.matched[0].transactions[0].entry.id, fee);
    assert_eq!(view.matched_total.total, -4_700);
    assert!(view.missing_in_system.is_empty());
    assert_eq!(view.missing_in_statement.len(), 1);
    assert_eq!(view.missing_in_statement[0].entry.id, deposit);
    assert_eq!(view.missing_in_statement_total.total, 100_000);
    assert_eq!(view.automatic_matches, 1);
}

#[tokio::test]
async fn gives_the_balances_of_the_month_last_day() {
    let bench = with_sample().await;
    bench.add_entry(entry("2026-06-30", 40_000));
    bench.add_entry(entry("2026-07-27", -4_700));
    bench.add_entry(entry("2026-08-01", -1_000));

    let view = bench.read(&bench.owner()).await.unwrap().data;

    assert_eq!(view.balances.as_of, date("2026-07-31"));
    assert_eq!(view.balances.statement, Some(43_700));
    assert_eq!(view.balances.system, 35_300);
    assert_eq!(view.balances.difference, Some(8_400));
}

#[tokio::test]
async fn suggests_two_candidates_and_matches_neither() {
    let bench = with_sample().await;
    let one = bench.add_entry(entry("2026-07-26", -4_700));
    let other = bench.add_entry(entry("2026-07-28", -4_700));

    let view = bench.read(&bench.owner()).await.unwrap().data;

    assert!(view.matched.is_empty());
    let mut suggestions = view.missing_in_system[0].suggestions.clone();
    suggestions.sort();
    let mut expected = vec![one, other];
    expected.sort();
    assert_eq!(suggestions, expected);
    assert_eq!(view.missing_in_statement.len(), 2);
}

#[tokio::test]
async fn names_a_payroll_payment_for_another_company_only_to_who_sees_the_payroll() {
    let bench = with_sample().await;
    let payment_id = Uuid::now_v7();
    for (day, amount) in [("2026-07-25", 4_700), ("2026-07-10", 900)] {
        let transaction = Transaction::new(TransactionDraft {
            company_id: bench.company_id,
            account_id: bench.account.id(),
            direction: CashDirection::Out,
            amount,
            occurred_on: date(day),
            description: "Peças do secador",
            origin: TransactionOrigin::Intercompany(payment_id),
        })
        .unwrap();
        bench.add_entry(SystemEntry {
            id: transaction.id(),
            description: transaction.description().to_string(),
            ..entry(day, -amount)
        });
        bench
            .sharing
            .seed(|state| state.transactions.push(transaction));
    }
    bench.add_entry(entry("2026-07-11", -300));
    let payment = IntercompanyPayment::new(IntercompanyPaymentData {
        id: payment_id,
        link_id: None,
        expense: None,
        account: Some(AccountSide {
            company_id: bench.company_id,
            account_id: bench.account.id(),
            transaction_id: Uuid::now_v7(),
            receivable_title_id: Uuid::now_v7(),
        }),
        snapshots: PaymentSnapshots {
            expense_company_name: "Fazenda Exemplo".to_string(),
            account_company_name: "Cerealista Exemplo".to_string(),
            account_name: "Banco".to_string(),
            description: "Peças do secador".to_string(),
        },
        net_amount: 4_700,
        settled_on: date("2026-07-25"),
        payroll: Some(true),
        created_by: Uuid::now_v7(),
        created_at: Utc::now(),
        reversal: None,
    });
    bench
        .sharing
        .seed(|state| state.intercompany_payments.push(payment));

    for (actor, text) in [
        (bench.reconciler(&[]), "Pagamento de pessoal"),
        (bench.reconciler(&["payroll:read"]), "Peças do secador"),
    ] {
        let view = bench.read(&actor).await.unwrap().data;

        let matched = &view.matched[0].transactions[0].entry;
        assert_eq!(matched.description, text);
        let missing: Vec<&str> = view
            .missing_in_statement
            .iter()
            .map(|row| row.entry.description.as_str())
            .collect();
        assert_eq!(missing, [text, "Tarifa"]);
    }
}

#[tokio::test]
async fn a_line_of_pay_keeps_its_date_and_amount_and_says_nothing_else_to_who_may_not_see_it() {
    let bench = with_sample().await;
    let mut payroll = Category::new(bench.company_id, "Salários", CategoryKind::Expense).unwrap();
    payroll.mark_payroll(true).unwrap();
    let partner_id = Uuid::now_v7();
    bench.partners.set(bench.company_id, partner_id, "Ana");
    for (day, amount) in [("2026-07-25", 4_700), ("2026-07-10", 900)] {
        let transaction = Transaction::new(TransactionDraft {
            company_id: bench.company_id,
            account_id: bench.account.id(),
            direction: CashDirection::Out,
            amount,
            occurred_on: date(day),
            description: "Ana, salário",
            origin: TransactionOrigin::Manual(payroll.id()),
        })
        .unwrap();
        bench.add_entry(SystemEntry {
            id: transaction.id(),
            description: transaction.description().to_string(),
            category_name: Some("Salários".to_string()),
            title_id: Some(Uuid::now_v7()),
            partner_id: Some(partner_id),
            ..entry(day, -amount)
        });
        bench
            .sharing
            .seed(|state| state.transactions.push(transaction));
    }
    bench.sharing.seed(|state| state.categories.push(payroll));
    bench.add_entry(entry("2026-07-11", -300));

    let read = async |extra: &[&str]| bench.read(&bench.reconciler(extra)).await.unwrap().data;
    let whole = read(&["title:read"]).await;
    let seen = read(&["title:read", WITHOUT_PAY]).await;

    let hide = |row: &SystemRow| SystemRow {
        entry: SystemEntry {
            description: "Pagamento de pessoal".to_string(),
            category_name: None,
            title_id: None,
            partner_id: None,
            ..row.entry.clone()
        },
        partner_name: None,
        payroll_hidden: true,
    };
    let paid = &whole.matched[0].transactions[0];
    assert_eq!(paid.partner_name.as_deref(), Some("Ana"));
    assert_eq!(seen.matched[0].transactions, [hide(paid)]);
    let [salary, fee] = &whole.missing_in_statement[..] else {
        panic!("two entries are not in the statement");
    };
    assert_eq!(seen.missing_in_statement, [hide(salary), fee.clone()]);
    assert_eq!(seen.balances, whole.balances);
}

#[tokio::test]
async fn shows_partner_names_and_who_uploaded() {
    let bench = with_sample().await;
    let partner_id = Uuid::now_v7();
    bench
        .partners
        .set(bench.company_id, partner_id, "Cooperativa");
    let uploader = bench.stored().uploaded_by();
    bench.members.set(bench.company_id, uploader, "Ana");
    bench.add_entry(SystemEntry {
        origin: SystemOrigin::Settlement,
        partner_id: Some(partner_id),
        title_id: Some(Uuid::now_v7()),
        ..entry("2026-07-01", 7_000)
    });
    bench.owners.set(bench.company_id, 2);

    let view = bench.read(&bench.owner()).await.unwrap().data;

    assert_eq!(
        view.missing_in_statement[0].partner_name.as_deref(),
        Some("Cooperativa")
    );
    assert_eq!(
        view.statement.unwrap().uploaded_by_name.as_deref(),
        Some("Ana")
    );
    assert_eq!(view.owner_count, 2);
}

#[tokio::test]
async fn a_member_reads_with_a_statement_permission_and_both_reads() {
    let bench = with_sample().await;
    assert!(bench.read(&bench.reconciler(&[])).await.is_ok());
    let uploader = bench.member(&[UPLOAD, TRANSACTION_READ, ACCOUNT_READ]);
    assert!(bench.read(&uploader).await.is_ok());
}

#[tokio::test]
async fn refuses_a_read_without_both_reads_or_a_statement_permission() {
    let bench = with_sample().await;
    for granted in [
        vec![RECONCILE],
        vec![RECONCILE, TRANSACTION_READ],
        vec![RECONCILE, ACCOUNT_READ],
        READS.to_vec(),
    ] {
        let refused = bench.read(&bench.member(&granted)).await.unwrap_err();
        assert_eq!(code(&refused), "forbidden", "{granted:?}");
    }
}

#[tokio::test]
async fn refuses_a_read_by_an_integration_key_or_the_assistant() {
    let bench = with_sample().await;
    let key = bench.integration(&[RECONCILE, UPLOAD, TRANSACTION_READ, ACCOUNT_READ]);
    for actor in [key, bench.assistant()] {
        let refused = bench.read(&actor).await.unwrap_err();
        assert!(
            matches!(code(&refused), "forbidden" | "unauthenticated"),
            "{refused:?}"
        );
    }
}

#[tokio::test]
async fn another_company_never_reads_the_account() {
    let bench = with_sample().await;
    let refused = bench.read(&owner(Uuid::now_v7())).await.unwrap_err();
    assert!(matches!(refused, UseCaseError::NotFound("account")));
}

#[tokio::test]
async fn refuses_a_month_that_has_not_ended() {
    let bench = with_sample().await;
    let month = crate::enterprise::value_objects::calendar::first_of_month(
        crate::enterprise::value_objects::calendar::today(),
    );
    let refused = bench
        .read_month(&bench.owner(), &month.format("%Y-%m-%d").to_string())
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "period_not_ended");
}

#[tokio::test]
async fn refuses_more_than_ten_thousand_system_rows() {
    let bench = with_sample().await;
    for _ in 0..=MAX_SYSTEM_ROWS {
        bench.add_entry(entry("2026-07-05", 1));
    }
    let refused = bench.read(&bench.owner()).await.unwrap_err();
    assert_eq!(code(&refused), "reconciliation_too_large");
}

#[tokio::test]
async fn a_reconciled_first_month_may_close() {
    let bench = with_sample().await;
    bench.first_month(JULY);
    bench.add_entry(entry("2026-06-30", 48_400));
    bench.add_entry(entry("2026-07-27", -4_700));

    let view = bench.read(&bench.owner()).await.unwrap().data;

    assert_eq!(view.state, AccountState::Reconciled);
    assert_eq!(view.can_close, Ok(()));
    assert!(view.close.is_none());
    assert!(view.reopen_preview.is_none());
}

#[tokio::test]
async fn an_open_month_with_differences_says_how_many() {
    let bench = with_sample().await;
    bench.first_month(JULY);
    bench.add_entry(entry("2026-07-02", 900));

    let view = bench.read(&bench.owner()).await.unwrap().data;

    assert_eq!(view.state, AccountState::Open);
    assert_eq!(
        view.can_close,
        Err(CloseBlock::PeriodNotReconciled {
            differences: 2,
            difference: 42_800
        })
    );
}

#[tokio::test]
async fn a_closed_month_carries_its_close_and_what_a_reopen_reopens() {
    let bench = with_sample().await;
    let close_id = bench.live_close(JULY, false);
    bench.live_close("2026-08-01", false);
    bench.live_close("2026-09-01", true);

    let view = bench.read(&bench.owner()).await.unwrap().data;

    assert_eq!(view.state, AccountState::Closed);
    assert_eq!(view.close.as_ref().unwrap().record.id, close_id);
    assert_eq!(view.can_close, Err(CloseBlock::PeriodAlreadyClosed));
    let preview = view.reopen_preview.unwrap();
    assert_eq!(preview.account_months, vec![date(JULY), date("2026-08-01")]);
    assert!(preview.company_months.is_empty());
}

#[tokio::test]
async fn a_reopened_month_reads_as_reopened() {
    let bench = with_sample().await;
    bench.live_close(JULY, true);
    let view = bench.read(&bench.owner()).await.unwrap().data;
    assert_eq!(view.state, AccountState::Reopened);
    assert!(view.close.is_none());
}

#[tokio::test]
async fn matches_one_line_to_several_transactions_recording_who_and_when() {
    let bench = with_sample().await;
    let first = bench.add_entry(entry("2026-07-20", -3_000));
    let second = bench.add_entry(entry("2026-07-20", -1_700));
    let actor = bench.reconciler(&[]);
    bench
        .members
        .set(bench.company_id, actor.caller().user_id().unwrap(), "Bia");

    let view = bench
        .create_match(&actor, vec![bench.line_id()], vec![first, second])
        .await
        .unwrap()
        .data
        .unwrap();

    let stored = bench.matches();
    assert_eq!(stored.len(), 1);
    assert_eq!(Some(stored[0].created_by), actor.caller().user_id());
    assert_eq!(view.matched.len(), 1);
    assert!(matches!(view.matched[0].kind, MatchKind::Manual { .. }));
    assert_eq!(view.matched[0].created_by_name.as_deref(), Some("Bia"));
    assert!(view.matched[0].created_at().is_some());
    assert_eq!(view.matched[0].transactions.len(), 2);
    assert!(view.missing_in_statement.is_empty());
}

#[tokio::test]
async fn matches_several_lines_to_one_transaction() {
    let bench = Bench::new();
    let file = super::upload::tests::sample().replacen(
        "</BANKTRANLIST>",
        "<STMTTRN>\n<TRNTYPE>DEBIT</TRNTYPE>\n<DTPOSTED>20260728000000[-3:GMT]</DTPOSTED>\n<TRNAMT>-48.00</TRNAMT>\n<FITID>B2</FITID>\n<MEMO>OUTRA</MEMO>\n</STMTTRN>\n</BANKTRANLIST>",
        1,
    );
    bench
        .upload(&bench.owner(), file.into_bytes())
        .await
        .unwrap();
    let lines: Vec<Uuid> = bench.stored().lines().iter().map(|line| line.id).collect();
    assert_eq!(lines.len(), 2);
    let total = bench.add_entry(entry("2026-07-28", -9_500));

    let view = bench
        .create_match(&bench.owner(), lines, vec![total])
        .await
        .unwrap()
        .data
        .unwrap();

    assert_eq!(view.matched[0].lines.len(), 2);
    assert!(view.missing_in_system.is_empty());
}

#[tokio::test]
async fn a_match_sums_signed_values_of_both_directions() {
    let bench = with_sample().await;
    let refund = bench.add_entry(entry("2026-07-20", 1_000));
    let charge = bench.add_entry(entry("2026-07-20", -5_700));
    assert!(
        bench
            .create_match(&bench.owner(), vec![bench.line_id()], vec![refund, charge])
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn refuses_unequal_totals_naming_both() {
    let bench = with_sample().await;
    let fee = bench.add_entry(entry("2026-07-20", -5_000));
    let refused = bench
        .create_match(&bench.owner(), vec![bench.line_id()], vec![fee])
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "match_totals_differ");
    assert_eq!(
        message(&refused),
        "Os valores não batem: extrato -R$ 47,00, sistema -R$ 50,00."
    );
    assert!(bench.matches().is_empty());
}

#[tokio::test]
async fn refuses_an_empty_side_more_than_fifty_or_many_to_many() {
    let bench = with_sample().await;
    let line = bench.line_id();
    let many: Vec<Uuid> = (0..51).map(|_| Uuid::now_v7()).collect();
    for (lines, transactions) in [
        (vec![], vec![Uuid::now_v7()]),
        (vec![line], vec![]),
        (vec![line], many.clone()),
        (
            vec![line, Uuid::now_v7()],
            vec![Uuid::now_v7(), Uuid::now_v7()],
        ),
    ] {
        let refused = bench
            .create_match(&bench.owner(), lines, transactions)
            .await
            .unwrap_err();
        assert_eq!(code(&refused), "invalid");
    }
    assert!(bench.matches().is_empty());
}

#[tokio::test]
async fn a_foreign_and_a_missing_id_answer_the_same_invalid() {
    let bench = with_sample().await;
    let other_month = bench.add_entry(entry("2026-08-03", -4_700));
    let other_account = Uuid::now_v7();
    bench.repository.with(|state| {
        state.entries.push(FakeEntry {
            company_id: bench.company_id,
            account_id: Uuid::now_v7(),
            entry: SystemEntry {
                id: other_account,
                ..entry("2026-07-27", -4_700)
            },
        })
    });
    let line = bench.line_id();
    let mut messages = Vec::new();
    for transaction in [other_month, other_account, Uuid::now_v7()] {
        let refused = bench
            .create_match(&bench.owner(), vec![line], vec![transaction])
            .await
            .unwrap_err();
        assert_eq!(code(&refused), "invalid");
        messages.push(message(&refused));
    }
    let fee = bench.add_entry(entry("2026-07-27", -4_700));
    let refused = bench
        .create_match(&bench.owner(), vec![Uuid::now_v7()], vec![fee])
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "invalid");
    assert!(
        messages
            .iter()
            .all(|text| text.contains("não encontrado neste mês"))
    );
    assert!(bench.matches().is_empty());
}

#[tokio::test]
async fn a_resent_match_answers_already_matched_and_writes_nothing() {
    let bench = with_sample().await;
    let fee = bench.add_entry(entry("2026-07-01", -4_700));
    bench.add_entry(entry("2026-07-01", -4_700));
    bench
        .create_match(&bench.owner(), vec![bench.line_id()], vec![fee])
        .await
        .unwrap();
    let writes = bench.writes();
    let refused = bench
        .create_match(&bench.owner(), vec![bench.line_id()], vec![fee])
        .await
        .unwrap_err();
    assert!(matches!(
        refused,
        UseCaseError::Conflict {
            code: "already_matched",
            ..
        }
    ));
    assert_eq!(bench.writes(), writes);
}

#[tokio::test]
async fn refuses_a_match_in_a_closed_period() {
    let bench = with_sample().await;
    let fee = bench.add_entry(entry("2026-07-27", -4_700));
    bench.live_close("2026-08-01", false);
    let writes = bench.writes();
    let refused = bench
        .create_match(&bench.owner(), vec![bench.line_id()], vec![fee])
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "period_closed");
    assert_eq!(bench.writes(), writes);
}

#[tokio::test]
async fn refuses_a_match_without_the_reconcile_permission_or_the_reads() {
    let bench = with_sample().await;
    let fee = bench.add_entry(entry("2026-07-27", -4_700));
    for actor in [
        bench.member(&[UPLOAD, TRANSACTION_READ, ACCOUNT_READ]),
        bench.member(&[RECONCILE, ACCOUNT_READ]),
        bench.member(&[RECONCILE, TRANSACTION_READ]),
        bench.integration(&[RECONCILE, TRANSACTION_READ, ACCOUNT_READ]),
        bench.assistant(),
    ] {
        let refused = bench
            .create_match(&actor, vec![bench.line_id()], vec![fee])
            .await
            .unwrap_err();
        assert!(
            matches!(code(&refused), "forbidden" | "unauthenticated"),
            "{refused:?}"
        );
    }
    assert!(bench.matches().is_empty());
}

#[tokio::test]
async fn another_company_cannot_match_the_account() {
    let bench = with_sample().await;
    let fee = bench.add_entry(entry("2026-07-27", -4_700));
    let refused = bench
        .create_match(&owner(Uuid::now_v7()), vec![bench.line_id()], vec![fee])
        .await
        .unwrap_err();
    assert!(matches!(refused, UseCaseError::NotFound("account")));
    assert!(bench.matches().is_empty());
}

#[tokio::test]
async fn audits_match_and_undo_without_memo_or_fitid() {
    let bench = with_sample().await;
    let fee = bench.add_entry(entry("2026-07-01", -4_700));
    bench.add_entry(entry("2026-07-02", -4_700));
    bench
        .create_match(&bench.owner(), vec![bench.line_id()], vec![fee])
        .await
        .unwrap();
    let created = bench.last_action();
    assert_eq!(created.action, "finance.statement_match.create");
    assert_eq!(created.after.as_ref().unwrap()["total"], -4_700);
    assert_text_is_absent(&created, &["CESTA", "90000000017", "101234567"]);
    assert!(created.personal_fields.is_empty());

    let match_id = bench.matches()[0].id;
    bench.remove_match(&bench.owner(), match_id).await.unwrap();
    let removed = bench.last_action();
    assert_eq!(removed.action, "finance.statement_match.remove");
    assert_eq!(removed.entity_id, match_id);
    assert_eq!(removed.before.as_ref().unwrap()["kind"], "manual");
    assert_text_is_absent(&removed, &["CESTA", "90000000017", "101234567"]);
}

#[tokio::test]
async fn undoing_a_manual_match_returns_both_sides_to_the_lists() {
    let bench = with_sample().await;
    let fee = bench.add_entry(entry("2026-07-01", -4_700));
    bench
        .create_match(&bench.owner(), vec![bench.line_id()], vec![fee])
        .await
        .unwrap();
    let match_id = bench.matches()[0].id;

    let view = bench
        .remove_match(&bench.reconciler(&[]), match_id)
        .await
        .unwrap()
        .data
        .unwrap();

    assert!(bench.matches().is_empty());
    assert_eq!(view.missing_in_system.len(), 1);
    assert_eq!(view.missing_in_statement.len(), 1);
}

#[tokio::test]
async fn undoing_a_manual_match_never_lets_the_system_pair_it_again() {
    let bench = with_sample().await;
    let fee = bench.add_entry(entry("2026-07-27", -4_700));
    let line = bench.line_id();
    bench
        .create_match(&bench.owner(), vec![line], vec![fee])
        .await
        .unwrap();
    let match_id = bench.matches()[0].id;

    bench.remove_match(&bench.owner(), match_id).await.unwrap();

    assert_eq!(
        bench.exclusions(),
        vec![Exclusion {
            line_id: line,
            transaction_id: fee
        }]
    );
    let again = bench.read(&bench.owner()).await.unwrap().data;
    assert!(again.matched.is_empty());
    assert_eq!(again.missing_in_statement.len(), 1);
}

#[tokio::test]
async fn undoing_an_automatic_match_excludes_the_pair_for_good() {
    let bench = with_sample().await;
    let fee = bench.add_entry(entry("2026-07-27", -4_700));
    let line = bench.line_id();

    let view = bench
        .remove_match(&bench.owner(), line)
        .await
        .unwrap()
        .data
        .unwrap();

    assert_eq!(
        bench.exclusions(),
        vec![Exclusion {
            line_id: line,
            transaction_id: fee
        }]
    );
    assert!(view.matched.is_empty());
    assert!(view.missing_in_system[0].suggestions.is_empty());
    let action = bench.last_action();
    assert_eq!(action.after.as_ref().unwrap()["kind"], "automatic");
    let again = bench.read(&bench.owner()).await.unwrap().data;
    assert!(again.matched.is_empty());
}

#[tokio::test]
async fn undoing_an_unknown_match_answers_not_found() {
    let bench = with_sample().await;
    bench.add_entry(entry("2026-07-01", 900));
    let refused = bench
        .remove_match(&bench.owner(), Uuid::now_v7())
        .await
        .unwrap_err();
    assert!(matches!(refused, UseCaseError::NotFound("statement_match")));
    let refused = bench
        .remove_match(&bench.owner(), bench.line_id())
        .await
        .unwrap_err();
    assert!(matches!(refused, UseCaseError::NotFound("statement_match")));
}

#[tokio::test]
async fn refuses_an_undo_in_a_closed_period_or_by_another_company() {
    let bench = with_sample().await;
    bench.add_entry(entry("2026-07-27", -4_700));
    let line = bench.line_id();
    let refused = bench
        .remove_match(&owner(Uuid::now_v7()), line)
        .await
        .unwrap_err();
    assert!(matches!(refused, UseCaseError::NotFound("account")));
    bench.live_close(JULY, false);
    let refused = bench.remove_match(&bench.owner(), line).await.unwrap_err();
    assert_eq!(code(&refused), "period_closed");
    assert!(bench.exclusions().is_empty());
}

#[tokio::test]
async fn refuses_an_undo_without_the_reconcile_permission() {
    let bench = with_sample().await;
    bench.add_entry(entry("2026-07-27", -4_700));
    let refused = bench
        .remove_match(
            &bench.member(&[UPLOAD, TRANSACTION_READ, ACCOUNT_READ]),
            bench.line_id(),
        )
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "forbidden");
    assert!(bench.exclusions().is_empty());
}

#[tokio::test]
async fn the_upload_answers_the_reconciliation_to_a_caller_who_reads_it() {
    let bench = Bench::new();
    bench.add_entry(entry("2026-07-27", -4_700));
    let response = bench.upload_sample(&bench.owner()).await.unwrap();
    assert_eq!(response.data.auto_matched, 1);
    let view = response.data.reconciliation.unwrap();
    assert_eq!(view.matched.len(), 1);
}

#[tokio::test]
async fn the_upload_answers_only_counts_to_a_caller_without_the_reads() {
    let bench = Bench::new();
    bench.add_entry(entry("2026-07-27", -4_700));
    let response = bench.upload_sample(&bench.member(&[UPLOAD])).await.unwrap();
    assert_eq!(response.data.auto_matched, 1);
    assert!(response.data.reconciliation.is_none());
}

#[tokio::test]
async fn the_typed_balance_answers_the_reconciliation_only_with_the_reads() {
    let bench = Bench::new();
    bench.stored_without_ledger().await;
    let full = bench.set_balance(&bench.owner(), 43_700).await.unwrap();
    let view = full.data.unwrap();
    assert_eq!(view.balances.statement, Some(43_700));
    let counts = bench
        .set_balance(&bench.member(&[UPLOAD]), 1)
        .await
        .unwrap();
    assert!(counts.data.is_none());
}

#[tokio::test]
async fn an_upload_stays_stored_when_the_month_is_too_large_to_reconcile() {
    let bench = Bench::new();
    for _ in 0..=MAX_SYSTEM_ROWS {
        bench.add_entry(entry("2026-07-05", 1));
    }
    let response = bench.upload_sample(&bench.owner()).await.unwrap();
    assert!(response.created);
    assert_eq!(response.data.auto_matched, 0);
    assert!(response.data.reconciliation.is_none());
    assert_eq!(bench.statements(), 1);
}

#[tokio::test]
async fn an_account_without_statement_reads_without_one_and_may_close_after_the_first_month() {
    use crate::enterprise::entities::account::Account;
    use crate::enterprise::value_objects::account_kind::AccountKind;
    use crate::enterprise::value_objects::statement_mode::StatementMode;

    let bench = Bench::new();
    let cash = Account::new(
        bench.company_id,
        "Caixa",
        AccountKind::Cash,
        None,
        0,
        date("2026-01-01"),
    )
    .unwrap();
    bench.add_account(cash.clone(), StatementMode::WithoutStatement);
    let cash_id = cash.id();
    bench
        .repository
        .with(|state| state.first_months.push((cash_id, date(JULY))));
    let view = GetReconciliationUseCase::new(bench.reader())
        .handle(
            &bench.owner(),
            GetReconciliationRequest {
                account_id: cash.id(),
                month: date(JULY),
            },
        )
        .await
        .unwrap()
        .data;
    assert!(view.statement.is_none());
    assert_eq!(view.statement_mode, StatementMode::WithoutStatement);
    assert_eq!(view.balances.statement, None);
    assert_eq!(view.balances.difference, None);
    assert_eq!(view.state, AccountState::Open);
    assert_eq!(view.can_close, Ok(()));
}

#[tokio::test]
async fn a_match_with_a_repeated_id_counts_the_item_once() {
    let bench = with_sample().await;
    let fee = bench.add_entry(entry("2026-07-01", -4_700));
    let line = bench.line_id();
    bench
        .create_match(&bench.owner(), vec![line, line], vec![fee, fee])
        .await
        .unwrap();
    assert_eq!(bench.matches()[0].line_ids.len(), 1);
    assert_eq!(bench.matches()[0].transaction_ids.len(), 1);
}

#[tokio::test]
async fn undoing_an_automatic_match_audits_the_pair_without_content() {
    let bench = with_sample().await;
    bench.add_entry(entry("2026-07-27", -4_700));
    bench
        .remove_match(&bench.owner(), bench.line_id())
        .await
        .unwrap();
    let action = bench.last_action();
    assert_eq!(action.action, "finance.statement_match.remove");
    assert_eq!(action.entity_id, bench.line_id());
    assert_eq!(action.after.as_ref().unwrap()["excluded"], true);
    assert_eq!(action.after.as_ref().unwrap()["total"], -4_700);
    assert_text_is_absent(&action, &["CESTA", "90000000017", "101234567"]);
    assert!(action.personal_fields.is_empty());
}

#[tokio::test]
async fn a_reconciled_account_reopened_earlier_reads_as_reopened_and_may_close() {
    let bench = with_sample().await;
    bench.first_month(JULY);
    bench.add_entry(entry("2026-06-30", 48_400));
    bench.add_entry(entry("2026-07-27", -4_700));
    bench.live_close(JULY, true);
    let view = bench.read(&bench.owner()).await.unwrap().data;
    assert_eq!(view.state, AccountState::Reopened);
    assert_eq!(view.can_close, Ok(()));
}

#[tokio::test]
async fn can_close_names_the_account_next_month_to_close() {
    let bench = with_sample().await;
    bench.first_month("2026-04-01");
    bench.live_close("2026-04-01", false);
    bench.live_close("2026-05-01", false);
    bench.live_close("2026-06-01", true);
    let view = bench.read(&bench.owner()).await.unwrap().data;
    assert_eq!(
        view.can_close,
        Err(CloseBlock::PeriodCloseOrder {
            month: Some(date("2026-06-01"))
        })
    );
}

#[tokio::test]
async fn can_close_names_the_first_month_when_nothing_is_closed() {
    let bench = with_sample().await;
    bench.first_month("2026-05-01");
    let view = bench.read(&bench.owner()).await.unwrap().data;
    assert_eq!(
        view.can_close,
        Err(CloseBlock::PeriodCloseOrder {
            month: Some(date("2026-05-01"))
        })
    );
}

#[tokio::test]
async fn a_transfer_row_carries_the_other_side_account() {
    let bench = with_sample().await;
    let other = Uuid::now_v7();
    bench.add_entry(SystemEntry {
        origin: SystemOrigin::Transfer,
        category_name: None,
        counterpart_account_id: Some(other),
        counterpart_account_name: Some("Caixa".to_string()),
        ..entry("2026-07-03", 900)
    });
    let view = bench.read(&bench.owner()).await.unwrap().data;
    assert_eq!(
        view.missing_in_statement[0].entry.counterpart_account_id,
        Some(other)
    );
}

mod gate {
    use bytes::Bytes;

    use super::*;
    use crate::application::repositories::fakes::bank_statement_repository::AfterWrite;
    use crate::application::usecases::bank_statement::read_gate::{ReadPermit, is_busy};
    use crate::application::usecases::bank_statement::reconciliation::ReconciliationReader;
    use crate::application::usecases::bank_statement::set_balance::{
        SetStatementBalanceRequest, SetStatementBalanceUseCase,
    };
    use crate::application::usecases::bank_statement::upload::tests::sample;
    use crate::application::usecases::bank_statement::upload::{
        UploadStatementRequest, UploadStatementUseCase,
    };
    use std::sync::Arc;

    async fn full(bench: &Bench) -> (Arc<ReconciliationReader>, Vec<ReadPermit>) {
        let reader = bench.reader();
        let mut permits = Vec::new();
        for _ in 0..2 {
            permits.push(reader.gate().enter(bench.company_id).await.unwrap());
        }
        (reader, permits)
    }

    fn request(bench: &Bench) -> GetReconciliationRequest {
        GetReconciliationRequest {
            account_id: bench.account.id(),
            month: date(JULY),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_caller_without_permission_is_refused_without_waiting_for_the_gate() {
        let bench = with_sample().await;
        let (reader, _permits) = full(&bench).await;
        let started = tokio::time::Instant::now();
        let refused = GetReconciliationUseCase::new(reader.clone())
            .handle(&bench.member(&[RECONCILE]), request(&bench))
            .await
            .unwrap_err();
        assert_eq!(code(&refused), "forbidden");
        let refused = CreateMatchUseCase::new(reader)
            .handle(
                &bench.member(&[UPLOAD, TRANSACTION_READ, ACCOUNT_READ]),
                CreateMatchRequest {
                    account_id: bench.account.id(),
                    month: date(JULY),
                    line_ids: vec![bench.line_id()],
                    transaction_ids: vec![Uuid::now_v7()],
                },
            )
            .await
            .unwrap_err();
        assert_eq!(code(&refused), "forbidden");
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[tokio::test(start_paused = true)]
    async fn the_read_match_and_undo_wait_for_the_gate_then_give_up() {
        let bench = with_sample().await;
        let fee = bench.add_entry(entry("2026-07-27", -4_700));
        let (reader, _permits) = full(&bench).await;
        let read = GetReconciliationUseCase::new(reader.clone())
            .handle(&bench.owner(), request(&bench))
            .await
            .unwrap_err();
        let matched = CreateMatchUseCase::new(reader.clone())
            .handle(
                &bench.owner(),
                CreateMatchRequest {
                    account_id: bench.account.id(),
                    month: date(JULY),
                    line_ids: vec![bench.line_id()],
                    transaction_ids: vec![fee],
                },
            )
            .await
            .unwrap_err();
        let undone = RemoveMatchUseCase::new(reader)
            .handle(
                &bench.owner(),
                RemoveMatchRequest {
                    account_id: bench.account.id(),
                    month: date(JULY),
                    match_id: bench.line_id(),
                },
            )
            .await
            .unwrap_err();
        for error in [read, matched, undone] {
            assert!(is_busy(&error), "{error:?}");
        }
        assert!(bench.matches().is_empty());
        assert!(bench.exclusions().is_empty());
    }

    async fn busy_after_write<T: Send + 'static>(
        bench: &Bench,
        reader: &ReconciliationReader,
        write: impl std::future::Future<Output = Result<T, UseCaseError>> + Send + 'static,
    ) -> T {
        let pause = Arc::new(AfterWrite::default());
        bench
            .repository
            .with(|state| state.after_write = Some(pause.clone()));
        let task = tokio::spawn(write);
        pause.written.notified().await;
        let mut permits = Vec::new();
        for _ in 0..2 {
            permits.push(reader.gate().enter(bench.company_id).await.unwrap());
        }
        pause.resume.notify_one();
        task.await.unwrap().unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn a_match_whose_read_after_write_waits_too_long_answers_no_data() {
        let bench = with_sample().await;
        let fee = bench.add_entry(entry("2026-07-27", -4_700));
        let reader = bench.reader();
        let usecase = CreateMatchUseCase::new(reader.clone());
        let (owner, request) = (
            bench.owner(),
            CreateMatchRequest {
                account_id: bench.account.id(),
                month: date(JULY),
                line_ids: vec![bench.line_id()],
                transaction_ids: vec![fee],
            },
        );

        let response = busy_after_write(&bench, &reader, async move {
            usecase.handle(&owner, request).await
        })
        .await;

        assert!(response.data.is_none());
        assert_eq!(bench.matches().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn an_undo_whose_read_after_write_waits_too_long_answers_no_data() {
        let bench = with_sample().await;
        let fee = bench.add_entry(entry("2026-07-27", -4_700));
        let reader = bench.reader();
        let usecase = RemoveMatchUseCase::new(reader.clone());
        let (owner, request) = (
            bench.owner(),
            RemoveMatchRequest {
                account_id: bench.account.id(),
                month: date(JULY),
                match_id: bench.line_id(),
            },
        );

        let response = busy_after_write(&bench, &reader, async move {
            usecase.handle(&owner, request).await
        })
        .await;

        assert!(response.data.is_none());
        assert_eq!(
            bench.exclusions(),
            vec![Exclusion {
                line_id: bench.line_id(),
                transaction_id: fee
            }]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn an_upload_whose_read_after_write_fails_answers_the_stored_statement_without_data() {
        let bench = Bench::new();
        bench.add_entry(entry("2026-07-27", -4_700));
        let (reader, _permits) = full(&bench).await;
        let usecase = UploadStatementUseCase::new(reader);
        let permit = usecase
            .authorize(&bench.owner(), bench.account.id(), date(JULY))
            .unwrap();
        let response = usecase
            .handle(
                &bench.owner(),
                UploadStatementRequest {
                    permit,
                    content: Bytes::from(sample().into_bytes()),
                },
            )
            .await
            .unwrap();
        assert!(response.created);
        assert!(response.data.reconciliation.is_none());
        assert_eq!(response.data.auto_matched, 0);
        assert_eq!(bench.statements(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn the_typed_balance_goes_through_the_gate_and_still_saves() {
        let bench = Bench::new();
        bench.stored_without_ledger().await;
        let (reader, _permits) = full(&bench).await;
        let response = SetStatementBalanceUseCase::new(reader)
            .handle(
                &bench.owner(),
                SetStatementBalanceRequest {
                    account_id: bench.account.id(),
                    month: date(JULY),
                    balance_cents: 43_700,
                },
            )
            .await
            .unwrap();
        assert!(response.data.is_none());
        assert_eq!(bench.stored().typed().unwrap().amount, 43_700);
    }
}
