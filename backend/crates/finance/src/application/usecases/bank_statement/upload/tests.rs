use std::collections::BTreeSet;
use std::sync::Arc;

use bytes::Bytes;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::*;
use crate::application::ports::fakes::member_directory::FakeMemberDirectory;
use crate::application::ports::fakes::owner_count::FakeOwnerCount;
use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
use crate::application::repositories::fakes::FakeFinance;
use crate::application::repositories::fakes::bank_statement_repository::{
    FakeBankStatementRepository, FakeMatch,
};
use crate::application::usecases::bank_statement::RECONCILE;
use crate::application::usecases::bank_statement::reconciliation::ReconciliationReader;
use crate::application::usecases::bank_statement::set_balance::{
    SetStatementBalanceRequest, SetStatementBalanceResponse, SetStatementBalanceUseCase,
};
use crate::application::usecases::fixtures::{date, member, owner};
use crate::enterprise::entities::account::BankDetails;
use crate::enterprise::statement::ofx::fields::memo_display;
use crate::enterprise::value_objects::account_kind::AccountKind;

const SAMPLE: &[u8] =
    include_bytes!("../../../../../tests/fixtures/ofx/sicredi-2026-07-single-fee.ofx");
const ACCOUNT_DIGITS: &str = "0000000101234567";
const JULY: &str = "2026-07-01";
const TRANSACTION: &str = "<STMTTRN>\n<TRNTYPE>DEBIT</TRNTYPE>\n<DTPOSTED>20260727000000[-3:GMT]</DTPOSTED>\n<TRNAMT>-47.00</TRNAMT>\n<FITID>90000000017</FITID>\n<REFNUM>90000000017</REFNUM>\n<MEMO>CESTA DE RELACIONAMENTO-          </MEMO>\n</STMTTRN>\n";

pub(crate) struct Bench {
    pub company_id: Uuid,
    pub repository: Arc<FakeBankStatementRepository>,
    pub account: Account,
    pub partners: Arc<FakePartnerDirectory>,
    pub members: Arc<FakeMemberDirectory>,
    pub owners: Arc<FakeOwnerCount>,
    pub sharing: Arc<FakeFinance>,
}

pub(crate) fn sample() -> String {
    String::from_utf8(SAMPLE.to_vec())
        .unwrap()
        .replacen("0000000000000000", ACCOUNT_DIGITS, 1)
}

fn edited(from: &str, to: &str) -> Vec<u8> {
    let text = sample();
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1).into_bytes()
}

fn edited_twice(from: &str, to: &str, second_from: &str, second_to: &str) -> Vec<u8> {
    let text = String::from_utf8(edited(from, to)).unwrap();
    assert!(text.contains(second_from), "{second_from}");
    text.replacen(second_from, second_to, 1).into_bytes()
}

fn transaction(fitid: &str, posted: &str, amount: &str) -> String {
    TRANSACTION
        .replace("90000000017", fitid)
        .replace("20260727", posted)
        .replace("-47.00", amount)
}

fn code(error: &UseCaseError) -> &'static str {
    match error {
        UseCaseError::Domain(DomainError::Rule { code, .. })
        | UseCaseError::CloseRefused { code, .. } => code,
        UseCaseError::PeriodClosed { .. } => "period_closed",
        UseCaseError::Domain(DomainError::Invalid { .. }) => "invalid",
        UseCaseError::Forbidden(_) => "forbidden",
        UseCaseError::NotFound(_) => "not_found",
        UseCaseError::Repository(_) => "repository",
        _ => "other",
    }
}

impl Bench {
    pub fn new() -> Self {
        let company_id = Uuid::now_v7();
        let account = Account::new(
            company_id,
            "Sicredi Magno",
            AccountKind::Bank,
            Some(BankDetails::new("748", "0101", "23456-7").unwrap()),
            0,
            date("2026-01-01"),
        )
        .unwrap();
        let repository = Arc::new(FakeBankStatementRepository::default());
        repository.with(|state| {
            state.accounts.push(StatementAccount {
                account: account.clone(),
                mode: StatementMode::WithStatement,
            })
        });
        Self {
            company_id,
            repository,
            account,
            partners: Arc::new(FakePartnerDirectory::default()),
            members: Arc::new(FakeMemberDirectory::default()),
            owners: Arc::new(FakeOwnerCount::default()),
            sharing: Arc::new(FakeFinance::default()),
        }
    }

    pub fn reader(&self) -> Arc<ReconciliationReader> {
        Arc::new(ReconciliationReader::new(
            self.repository.clone(),
            self.partners.clone(),
            self.members.clone(),
            self.owners.clone(),
            self.sharing.clone(),
            self.sharing.clone(),
        ))
    }

    pub fn owner(&self) -> Actor {
        owner(self.company_id)
    }

    pub fn member(&self, granted: &[&str]) -> Actor {
        member(self.company_id, granted)
    }

    pub fn integration(&self, granted: &[&str]) -> Actor {
        Actor::integration(
            None,
            Uuid::now_v7(),
            self.company_id,
            granted
                .iter()
                .map(|value| value.to_string())
                .collect::<BTreeSet<_>>(),
        )
    }

    pub fn assistant(&self) -> Actor {
        self.owner().with_assistant_connection(Uuid::now_v7())
    }

    pub fn add_account(&self, account: Account, mode: StatementMode) {
        self.repository.with(|state| {
            state.accounts.push(StatementAccount { account, mode });
        });
    }

    pub async fn upload_to(
        &self,
        actor: &Actor,
        account_id: Uuid,
        month: &str,
        bytes: Vec<u8>,
    ) -> Result<UploadStatementResponse, UseCaseError> {
        let usecase = UploadStatementUseCase::new(self.reader());
        let permit = usecase.authorize(actor, account_id, date(month))?;
        usecase
            .handle(
                actor,
                UploadStatementRequest {
                    permit,
                    content: Bytes::from(bytes),
                },
            )
            .await
    }

    pub async fn upload(
        &self,
        actor: &Actor,
        bytes: Vec<u8>,
    ) -> Result<UploadStatementResponse, UseCaseError> {
        self.upload_to(actor, self.account.id(), JULY, bytes).await
    }

    pub async fn upload_sample(
        &self,
        actor: &Actor,
    ) -> Result<UploadStatementResponse, UseCaseError> {
        self.upload(actor, sample().into_bytes()).await
    }

    pub async fn stored_without_ledger(&self) {
        self.upload(
            &self.owner(),
            edited(
                "<LEDGERBAL>\n<BALAMT>437</BALAMT>\n<DTASOF>20260731000000</DTASOF>\n</LEDGERBAL>\n",
                "",
            ),
        )
        .await
        .unwrap();
    }

    pub async fn set_balance(
        &self,
        actor: &Actor,
        balance_cents: i64,
    ) -> Result<SetStatementBalanceResponse, UseCaseError> {
        SetStatementBalanceUseCase::new(self.reader())
            .handle(
                actor,
                SetStatementBalanceRequest {
                    account_id: self.account.id(),
                    month: date(JULY),
                    balance_cents,
                },
            )
            .await
    }

    pub fn stored(&self) -> BankStatement {
        self.repository.with(|state| state.statements[0].0.clone())
    }

    pub fn stored_content(&self) -> Vec<u8> {
        self.repository.with(|state| state.statements[0].1.clone())
    }

    pub fn statements(&self) -> usize {
        self.repository.with(|state| state.statements.len())
    }

    pub fn writes(&self) -> usize {
        self.repository.with(|state| state.writes)
    }

    pub fn last_action(&self) -> ActionPerformed {
        self.repository
            .with(|state| state.actions.last().cloned().unwrap())
    }

    pub fn close_month(&self, month: &str) {
        let account_id = self.account.id();
        self.repository
            .with(|state| state.closed.push((account_id, date(month))));
    }
}

#[tokio::test]
async fn stores_the_sicredi_statement_of_the_month() {
    let bench = Bench::new();
    let response = bench.upload_sample(&bench.owner()).await.unwrap();
    assert!(response.created);
    let data = &response.data;
    assert!(!data.replaced);
    assert_eq!(
        (data.lines_read, data.auto_matched, data.duplicates),
        (1, 0, 0)
    );
    assert!(data.dropped_matches.is_empty());
    let stored = bench.stored();
    assert_eq!(stored.month(), date(JULY));
    assert_eq!(stored.lines()[0].amount, -4_700);
    assert_eq!(stored.lines()[0].posted_on, date("2026-07-27"));
    assert_eq!(stored.lines()[0].fitid, "90000000017");
    assert_eq!(
        memo_display(&stored.lines()[0].memo),
        "CESTA DE RELACIONAMENTO"
    );
    assert_eq!(
        stored.compared_balance().map(|(amount, _)| amount),
        Some(43_700)
    );
    assert_eq!(stored.retain_until(), date("2031-12-31"));
    assert_eq!(bench.stored_content(), sample().into_bytes());
}

#[tokio::test]
async fn a_member_with_the_upload_permission_may_upload() {
    let bench = Bench::new();
    let response = bench.upload_sample(&bench.member(&[UPLOAD])).await;
    assert!(response.unwrap().created);
}

#[tokio::test]
async fn refuses_a_member_without_the_upload_permission() {
    let bench = Bench::new();
    let refused = bench
        .upload_sample(&bench.member(&["bank_statement:reconcile", "account:read"]))
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "forbidden");
    assert_eq!(bench.writes(), 0);
}

#[tokio::test]
async fn refuses_an_integration_key_even_with_the_permission() {
    let bench = Bench::new();
    let usecase = UploadStatementUseCase::new(bench.reader());
    let refused = usecase
        .authorize(
            &bench.integration(&[UPLOAD]),
            bench.account.id(),
            date(JULY),
        )
        .err()
        .unwrap();
    assert_eq!(code(&refused), "forbidden");
}

#[tokio::test]
async fn refuses_the_assistant() {
    let bench = Bench::new();
    let refused = bench.upload_sample(&bench.assistant()).await.unwrap_err();
    assert_eq!(code(&refused), "forbidden");
}

#[tokio::test]
async fn refuses_the_masked_sample_as_unreadable() {
    let bench = Bench::new();
    let masked = String::from_utf8(SAMPLE.to_vec()).unwrap().into_bytes();
    let refused = bench.upload(&bench.owner(), masked).await.unwrap_err();
    assert_eq!(code(&refused), "statement_invalid");
    assert_eq!(
        refused.to_string(),
        "Não foi possível ler o extrato: o arquivo não informa o banco e a conta."
    );
    assert_eq!(bench.statements(), 0);
}

#[tokio::test]
async fn refuses_a_file_of_another_account_naming_the_account() {
    let bench = Bench::new();
    let other = edited(ACCOUNT_DIGITS, "0000000109999999");
    let refused = bench
        .upload(&bench.owner(), other.clone())
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "statement_wrong_account");
    assert_eq!(
        refused.to_string(),
        "O extrato é de outra conta (banco 748, agência 0101, conta 23456-7)."
    );
    let hidden = bench
        .upload(&bench.member(&[UPLOAD]), other)
        .await
        .unwrap_err();
    assert_eq!(hidden.to_string(), "O extrato é de outra conta.");
    assert_eq!(bench.statements(), 0);
}

const PADDED_DIGITS: &str = "1010000000234567";

fn bank_account_of(bench: &Bench, company_id: Uuid, bank: &str, branch: &str, number: &str) {
    bench.add_account(
        Account::new(
            company_id,
            "Outra",
            AccountKind::Bank,
            Some(BankDetails::new(bank, branch, number).unwrap()),
            0,
            date("2026-01-01"),
        )
        .unwrap(),
        StatementMode::WithStatement,
    );
}

#[tokio::test]
async fn accepts_a_sicredi_acctid_with_the_stripped_branch_and_the_padded_account() {
    let bench = Bench::new();
    let stored = bench
        .upload(&bench.owner(), edited(ACCOUNT_DIGITS, PADDED_DIGITS))
        .await;
    assert!(stored.is_ok());
    assert_eq!(bench.statements(), 1);
}

#[tokio::test]
async fn refuses_a_sicredi_acctid_of_another_account_at_the_same_branch() {
    let bench = Bench::new();
    let refused = bench
        .upload(&bench.owner(), edited(ACCOUNT_DIGITS, "1010000000999999"))
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "statement_wrong_account");
    assert_eq!(bench.statements(), 0);
}

#[tokio::test]
async fn refuses_a_sicredi_acctid_of_the_same_account_at_another_branch() {
    let bench = Bench::new();
    for acctid in ["1020000000234567", "1000000000234567", "10100000234567234"] {
        let refused = bench
            .upload(&bench.owner(), edited(ACCOUNT_DIGITS, acctid))
            .await
            .unwrap_err();
        assert_eq!(code(&refused), "statement_wrong_account", "{acctid}");
    }
    assert_eq!(bench.statements(), 0);
}

#[tokio::test]
async fn refuses_a_sicredi_acctid_that_fits_two_accounts_of_the_company() {
    let bench = Bench::new();
    bank_account_of(&bench, bench.company_id, "748", "1010", "23456-7");
    let refused = bench
        .upload(&bench.owner(), edited(ACCOUNT_DIGITS, PADDED_DIGITS))
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "statement_wrong_account");
    assert_eq!(bench.statements(), 0);
}

#[tokio::test]
async fn a_lookalike_account_of_another_company_does_not_block_the_sicredi_acctid() {
    let bench = Bench::new();
    bank_account_of(&bench, Uuid::now_v7(), "748", "1010", "23456-7");
    assert!(
        bench
            .upload(&bench.owner(), edited(ACCOUNT_DIGITS, PADDED_DIGITS))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn refuses_the_sicredi_acctid_layout_on_another_bank() {
    let bench = Bench::new();
    let refused = bench
        .upload(
            &bench.owner(),
            edited_twice(ACCOUNT_DIGITS, PADDED_DIGITS, "<BANKID>748", "<BANKID>001"),
        )
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "statement_wrong_account");
}

#[tokio::test]
async fn refuses_the_sicredi_acctid_layout_when_the_file_has_a_branchid() {
    let bench = Bench::new();
    let text = String::from_utf8(edited(ACCOUNT_DIGITS, PADDED_DIGITS)).unwrap();
    let with_branch = text.replacen("<ACCTID>", "<BRANCHID>0101\n<ACCTID>", 1);
    assert!(with_branch.contains("<BRANCHID>"));
    let refused = bench
        .upload(&bench.owner(), with_branch.into_bytes())
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "statement_wrong_account");
}

#[tokio::test]
async fn refuses_a_file_of_another_bank() {
    let bench = Bench::new();
    let refused = bench
        .upload(&bench.owner(), edited("<BANKID>748", "<BANKID>001"))
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "statement_wrong_account");
}

#[tokio::test]
async fn accepts_a_check_digit_variant_matching_one_account_only() {
    let bench = Bench::new();
    let variant = edited(ACCOUNT_DIGITS, "00000001012345678");
    assert!(bench.upload(&bench.owner(), variant.clone()).await.is_ok());
    let twin = Bench::new();
    twin.add_account(
        Account::new(
            twin.company_id,
            "Outra",
            AccountKind::Bank,
            Some(BankDetails::new("748", "9999", "1012345678").unwrap()),
            0,
            date("2026-01-01"),
        )
        .unwrap(),
        StatementMode::WithStatement,
    );
    let refused = twin.upload(&twin.owner(), variant).await.unwrap_err();
    assert_eq!(code(&refused), "statement_wrong_account");
}

#[tokio::test]
async fn refuses_a_file_that_does_not_cover_the_month() {
    let bench = Bench::new();
    let refused = bench
        .upload(&bench.owner(), edited("<DTEND>20260731", "<DTEND>20260730"))
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "statement_incomplete_period");
    assert!(matches!(
        refused,
        UseCaseError::CloseRefused { month: Some(month), differences: None, .. } if month == date(JULY)
    ));
    assert_eq!(
        refused.to_string(),
        "O extrato não cobre o mês inteiro de 07/2026: vai de 01/07/2026 a 30/07/2026."
    );
    assert_eq!(bench.statements(), 0);
}

#[tokio::test]
async fn stores_only_the_lines_dated_in_the_month() {
    let bench = Bench::new();
    let bytes = edited(
        TRANSACTION,
        &format!(
            "{TRANSACTION}{}{}",
            transaction("A1", "20260801", "10.00"),
            transaction("A2", "20260630", "-3.00")
        ),
    );
    let bytes = String::from_utf8(bytes)
        .unwrap()
        .replacen("<DTSTART>20260701", "<DTSTART>20260630", 1)
        .replacen("<DTEND>20260731", "<DTEND>20260801", 1)
        .into_bytes();
    let response = bench.upload(&bench.owner(), bytes).await.unwrap();
    assert_eq!(response.data.lines_read, 1);
    assert_eq!(bench.stored().line_count_file(), 3);
}

#[tokio::test]
async fn refuses_an_unreadable_file_storing_nothing() {
    let bench = Bench::new();
    let refused = bench
        .upload(&bench.owner(), b"%PDF-1.7 not a statement".to_vec())
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "statement_invalid");
    assert_eq!(
        refused.to_string(),
        "Não foi possível ler o extrato: o arquivo não é um OFX."
    );
    let mut large = sample().into_bytes();
    large.resize(MAX_FILE_BYTES + 1, b' ');
    let refused = bench.upload(&bench.owner(), large).await.unwrap_err();
    assert_eq!(
        refused.to_string(),
        "Não foi possível ler o extrato: o arquivo passa de 2 MB."
    );
    assert_eq!(bench.writes(), 0);
}

#[tokio::test]
async fn refuses_a_month_that_has_not_ended() {
    let bench = Bench::new();
    let this_month = first_day(today()).format("%Y-%m-%d").to_string();
    let refused = bench
        .upload_to(
            &bench.owner(),
            bench.account.id(),
            &this_month,
            sample().into_bytes(),
        )
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "period_not_ended");
    assert_eq!(bench.writes(), 0);
}

#[tokio::test]
async fn refuses_an_account_without_statement() {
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
    let refused = bench
        .upload_to(&bench.owner(), cash.id(), JULY, sample().into_bytes())
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "statement_not_expected");
    assert_eq!(
        refused.to_string(),
        "Esta conta está marcada como sem extrato."
    );
}

#[tokio::test]
async fn answers_not_found_for_an_account_of_another_company() {
    let bench = Bench::new();
    let other = Bench::new();
    let refused = bench
        .upload_to(
            &bench.owner(),
            other.account.id(),
            JULY,
            sample().into_bytes(),
        )
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "not_found");
    assert_eq!(other.statements() + bench.statements(), 0);
}

#[tokio::test]
async fn the_same_file_again_writes_nothing() {
    let bench = Bench::new();
    bench.upload_sample(&bench.owner()).await.unwrap();
    let again = bench.upload_sample(&bench.owner()).await.unwrap();
    assert!(!again.created);
    assert!(!again.data.replaced);
    assert_eq!(again.data.lines_read, 1);
    assert_eq!(again.data.statement.id(), bench.stored().id());
    assert_eq!(bench.writes(), 1);
}

#[tokio::test]
async fn replaces_the_statement_with_a_different_file() {
    let bench = Bench::new();
    bench.upload_sample(&bench.owner()).await.unwrap();
    let first = bench.stored();
    let fresh = edited(
        TRANSACTION,
        &format!("{TRANSACTION}{}", transaction("B1", "20260728", "8.00")),
    );
    let response = bench.upload(&bench.owner(), fresh.clone()).await.unwrap();
    assert!(!response.created);
    assert!(response.data.replaced);
    assert_eq!(response.data.lines_read, 2);
    let stored = bench.stored();
    assert_eq!(stored.id(), first.id());
    assert_eq!(stored.version(), 1);
    assert_eq!(bench.stored_content(), fresh);
    assert_eq!(bench.statements(), 1);
    let action = bench.last_action();
    assert_eq!(action.action, "finance.bank_statement.replace");
    assert_eq!(
        action.before.as_ref().unwrap()["sha256"],
        hex::encode(first.sha256())
    );
    assert_eq!(action.after.as_ref().unwrap()["line_count"], 2);
    assert_eq!(action.after.as_ref().unwrap()["replaced"], true);
}

#[tokio::test]
async fn a_replace_keeps_the_matches_whose_lines_remain_and_lists_the_others_once() {
    let bench = Bench::new();
    let first = edited(
        TRANSACTION,
        &format!(
            "{TRANSACTION}{}{}",
            transaction("B1", "20260710", "8.00"),
            transaction("C1", "20260705", "-3.00")
        ),
    );
    bench.upload(&bench.owner(), first).await.unwrap();
    let stored = bench.stored();
    let line = |fitid: &str| {
        stored
            .lines()
            .iter()
            .find(|line| line.fitid == fitid)
            .unwrap()
            .id
    };
    let (kept, dropped) = (Uuid::now_v7(), Uuid::now_v7());
    bench.repository.with(|state| {
        state.matches.push(FakeMatch {
            id: kept,
            statement_id: stored.id(),
            line_ids: vec![line("90000000017")],
            transaction_ids: vec![Uuid::now_v7()],
            created_by: Uuid::now_v7(),
            created_at: shared_kernel::now(),
        });
        state.matches.push(FakeMatch {
            id: dropped,
            statement_id: stored.id(),
            line_ids: vec![line("B1"), line("C1")],
            transaction_ids: vec![Uuid::now_v7()],
            created_by: Uuid::now_v7(),
            created_at: shared_kernel::now(),
        });
    });
    let second = edited(
        TRANSACTION,
        &format!(
            "{TRANSACTION}{}{}",
            transaction("B1", "20260710", "8.00"),
            transaction("C1", "20260705", "-4.00")
        ),
    );
    let response = bench.upload(&bench.owner(), second).await.unwrap();
    let listed = &response.data.dropped_matches;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].match_id, dropped);
    assert_eq!(listed[0].posted_on, date("2026-07-05"));
    assert_eq!(listed[0].total, 500);
    assert_eq!(listed[0].line_count, 2);
    let replaced = bench.stored();
    let matches = bench.repository.with(|state| state.matches.clone());
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].id, kept);
    assert_eq!(
        matches[0].line_ids,
        vec![
            replaced
                .lines()
                .iter()
                .find(|l| l.fitid == "90000000017")
                .unwrap()
                .id
        ]
    );
}

#[tokio::test]
async fn a_replace_keeps_the_typed_balance_without_a_ledger_of_the_last_day() {
    let bench = Bench::new();
    bench.stored_without_ledger().await;
    bench.set_balance(&bench.owner(), 777).await.unwrap();
    let second = edited(
        "<LEDGERBAL>\n<BALAMT>437</BALAMT>\n<DTASOF>20260731000000</DTASOF>\n</LEDGERBAL>\n",
        "<LEDGERBAL>\n<BALAMT>1</BALAMT>\n<DTASOF>20260730000000</DTASOF>\n</LEDGERBAL>\n",
    );
    bench.upload(&bench.owner(), second).await.unwrap();
    assert_eq!(bench.stored().typed().unwrap().amount, 777);
    bench.upload_sample(&bench.owner()).await.unwrap();
    assert_eq!(bench.stored().typed(), None);
}

#[tokio::test]
async fn refuses_an_upload_into_a_closed_period() {
    let bench = Bench::new();
    bench.close_month(JULY);
    let refused = bench.upload_sample(&bench.owner()).await.unwrap_err();
    assert_eq!(code(&refused), "period_closed");
    assert!(matches!(
        refused,
        UseCaseError::PeriodClosed {
            scope: shared_kernel::PeriodScope::Account,
            month,
            account_id: Some(_),
            ..
        } if month == date(JULY)
    ));
    assert_eq!(
        refused.to_string(),
        "A conta Sicredi Magno está fechada em 07/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta."
    );
    assert_eq!(bench.statements(), 0);
}

#[tokio::test]
async fn refuses_a_replace_under_a_later_closed_month() {
    let bench = Bench::new();
    bench.upload_sample(&bench.owner()).await.unwrap();
    bench.close_month("2026-09-01");
    let fresh = edited(
        TRANSACTION,
        &format!("{TRANSACTION}{}", transaction("B1", "20260728", "8.00")),
    );
    let refused = bench.upload(&bench.owner(), fresh).await.unwrap_err();
    assert_eq!(code(&refused), "period_closed");
    assert_eq!(bench.writes(), 1);
    assert_eq!(bench.stored().version(), 0);
}

#[tokio::test]
async fn counts_the_repeated_transactions_of_the_file() {
    let bench = Bench::new();
    let response = bench
        .upload(&bench.owner(), edited(TRANSACTION, &TRANSACTION.repeat(2)))
        .await
        .unwrap();
    assert_eq!(response.data.duplicates, 1);
    assert_eq!(response.data.lines_read, 1);
}

#[tokio::test]
async fn the_audit_carries_no_memo_fitid_or_file_digits() {
    let bench = Bench::new();
    bench.upload_sample(&bench.owner()).await.unwrap();
    let action = bench.last_action();
    assert_eq!(action.action, "finance.bank_statement.upload");
    assert_eq!(action.entity, "bank_statement");
    let after = action.after.as_ref().unwrap();
    assert_eq!(after["account_id"], bench.account.id().to_string());
    assert_eq!(after["month"], "2026-07");
    assert_eq!(after["line_count"], 1);
    assert_eq!(after["replaced"], false);
    assert_eq!(after["sha256"].as_str().unwrap().len(), 64);
    let json = serde_json::to_string(&action).unwrap();
    for secret in ["CESTA", "90000000017", "101234567"] {
        assert!(!json.contains(secret), "{secret}");
    }
    assert!(action.personal_fields.is_empty());
}

#[tokio::test]
async fn a_reconciler_without_the_upload_permission_cannot_upload() {
    let bench = Bench::new();
    let refused = bench
        .upload_sample(&bench.member(&[RECONCILE, "account:read"]))
        .await
        .unwrap_err();
    assert!(matches!(refused, UseCaseError::Forbidden(UPLOAD)));
    assert_eq!(bench.writes(), 0);
}

#[tokio::test]
async fn refuses_a_future_month_before_looking_at_the_account() {
    let bench = Bench::new();
    let next_year = (first_day(today()) + chrono::Months::new(12))
        .format("%Y-%m-%d")
        .to_string();
    let refused = bench
        .upload_to(
            &bench.owner(),
            Uuid::now_v7(),
            &next_year,
            sample().into_bytes(),
        )
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "period_not_ended");
    assert_eq!(bench.writes(), 0);
}

#[tokio::test]
async fn refuses_a_file_over_2_mb_without_reading_it() {
    let bench = Bench::new();
    let mut bytes = sample().into_bytes();
    bytes.resize(2 * 1024 * 1024 + 1, b' ');
    let refused = bench.upload(&bench.owner(), bytes).await.unwrap_err();
    assert_eq!(code(&refused), "statement_invalid");
    assert_eq!(
        refused.to_string(),
        "Não foi possível ler o extrato: o arquivo passa de 2 MB."
    );
    assert_eq!(bench.writes(), 0);
}

#[tokio::test]
async fn an_unreadable_file_message_carries_no_content_of_the_file() {
    let bench = Bench::new();
    let refused = bench
        .upload(
            &bench.owner(),
            edited("<TRNAMT>-47.00", "<TRNAMT>CESTA-47.00"),
        )
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "statement_invalid");
    for secret in ["CESTA", "90000000017", "101234567"] {
        assert!(!refused.to_string().contains(secret), "{secret}");
    }
}

#[tokio::test]
async fn the_replace_audit_holds_the_before_and_after_without_content() {
    let bench = Bench::new();
    bench.upload_sample(&bench.owner()).await.unwrap();
    let first_sha = bench.stored().sha256().to_vec();
    let fresh = edited(
        TRANSACTION,
        &format!("{TRANSACTION}{}", transaction("B1", "20260728", "8.00")),
    );
    bench.upload(&bench.owner(), fresh).await.unwrap();
    let action = bench.last_action();
    assert_eq!(action.action, "finance.bank_statement.replace");
    let before = action.before.as_ref().unwrap();
    let after = action.after.as_ref().unwrap();
    assert_eq!(before["line_count"], 1);
    assert_eq!(after["line_count"], 2);
    assert_eq!(after["replaced"], true);
    assert_eq!(before["sha256"].as_str().unwrap(), hex::encode(first_sha));
    let json = serde_json::to_string(&action).unwrap();
    for secret in ["CESTA", "90000000017", "B1", "101234567"] {
        assert!(!json.contains(secret), "{secret}");
    }
    assert!(action.personal_fields.is_empty());
}

#[tokio::test]
async fn the_same_file_again_does_not_audit_or_write() {
    let bench = Bench::new();
    bench.upload_sample(&bench.owner()).await.unwrap();
    let writes = bench.writes();
    bench.upload_sample(&bench.owner()).await.unwrap();
    assert_eq!(bench.writes(), writes);
    assert_eq!(bench.last_action().action, "finance.bank_statement.upload");
}

#[tokio::test]
async fn a_replace_with_the_ledger_of_the_last_day_drops_the_typed_balance() {
    let bench = Bench::new();
    bench.stored_without_ledger().await;
    bench.set_balance(&bench.owner(), 777).await.unwrap();
    assert_eq!(bench.stored().typed().unwrap().amount, 777);
    let response = bench.upload_sample(&bench.owner()).await.unwrap();
    assert!(response.data.replaced);
    assert_eq!(response.data.statement.typed(), None);
    assert_eq!(
        response.data.statement.compared_balance().unwrap().0,
        43_700
    );
}

#[tokio::test]
async fn a_concurrent_upload_of_the_same_file_answers_the_stored_statement() {
    let bench = Bench::new();
    bench.upload_sample(&bench.owner()).await.unwrap();
    let stored = bench
        .repository
        .with(|state| state.statements.pop().unwrap());
    let stored_id = stored.0.id();
    bench
        .repository
        .with(|state| state.concurrent = Some(stored));
    let replayed = bench.upload_sample(&bench.owner()).await.unwrap();
    assert!(!replayed.created);
    assert!(!replayed.data.replaced);
    assert_eq!(replayed.data.statement.id(), stored_id);
    assert_eq!(bench.statements(), 1);
    assert_eq!(bench.writes(), 1);
}

#[tokio::test]
async fn a_concurrent_upload_of_another_file_conflicts() {
    let bench = Bench::new();
    bench.upload_sample(&bench.owner()).await.unwrap();
    let stored = bench
        .repository
        .with(|state| state.statements.pop().unwrap());
    bench
        .repository
        .with(|state| state.concurrent = Some(stored));
    let other = edited(
        TRANSACTION,
        &format!("{TRANSACTION}{}", transaction("B1", "20260728", "8.00")),
    );
    let refused = bench.upload(&bench.owner(), other).await.unwrap_err();
    assert!(matches!(
        refused,
        UseCaseError::Repository(shared_kernel::RepositoryError::Conflict(_))
    ));
}

#[tokio::test]
async fn refuses_an_account_with_statement_but_no_bank_details() {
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
    bench.add_account(cash.clone(), StatementMode::WithStatement);
    let refused = bench
        .upload_to(&bench.owner(), cash.id(), JULY, sample().into_bytes())
        .await
        .unwrap_err();
    assert_eq!(code(&refused), "statement_not_expected");
}

#[tokio::test]
async fn a_stopped_parser_answers_a_fixed_text_without_its_panic() {
    let joined = tokio::spawn(async { panic!("CESTA 90000000017") })
        .await
        .unwrap_err();
    let error = parser_stopped(joined);
    assert!(!format!("{error:?}").contains("CESTA"));
    assert_eq!(error.to_string(), "unexpected repository error");
}
