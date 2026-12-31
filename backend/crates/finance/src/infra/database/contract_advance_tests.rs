//! Advances on a contract, against Postgres. The deductions are written here by hand: the release
//! that writes them comes after the one that reads them.
use std::collections::BTreeMap;

use chrono::{NaiveDate, Utc};
use shared_kernel::events::{ActionPerformed, MovementRegistered};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{DomainError, PageRequest, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::cash_forecast_reader::PgCashForecastReader;
use super::company_data_repository::PgCompanyDataRepository;
use super::dashboard_chart_queries::{find_categories_by_month, find_paid_by_partner};
use super::document_tests::Docs;
use super::export::export_company;
use super::queries::{find_category_expenses, find_general_expenses};
use super::undo_hold::hold_undo;
use crate::application::repositories::traits::cash_forecast_reader::{
    CashForecastReader, ForecastAmounts, ForecastFigures,
};
use crate::application::repositories::traits::contract_repository::{
    AdvanceEntry, ContractAdvanceLine, ContractFilter,
};
use crate::application::repositories::traits::expense_report_repository::ExpenseRange;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::contract::remove::{
    RemoveContractRequest, RemoveContractUseCase,
};
use crate::application::usecases::contract_advance::deduct::{
    DeductAdvanceRequest, DeductAdvanceUseCase,
};
use crate::application::usecases::contract_advance::give_back::{
    GiveBackAdvanceRequest, GiveBackAdvanceUseCase,
};
use crate::application::usecases::contract_advance::link::{
    LinkAdvanceRequest, LinkAdvanceUseCase, ListLinkableEntriesRequest, ListLinkableEntriesUseCase,
};
use crate::application::usecases::contract_advance::register::{
    RegisterAdvanceRequest, RegisterAdvanceUseCase,
};
use crate::application::usecases::contract_advance::reverse::{
    ReverseAdvanceRequest, ReverseAdvanceUseCase,
};
use crate::application::usecases::contract_advance::undo_return::{
    UndoReturnRequest, UndoReturnUseCase,
};
use crate::application::usecases::fixtures::{date, inbox, sacks};
use crate::application::usecases::forget_encontro_reasons::ForgetEncontroReasonsUseCase;
use crate::application::usecases::movement::apply::{ApplyMovementRequest, ApplyMovementUseCase};
use crate::application::usecases::not_charged::reverse::{
    ReverseOffsetRequest, ReverseOffsetUseCase,
};
use crate::application::usecases::purchase::reject::{
    RejectPurchaseRequest, RejectPurchaseUseCase,
};
use crate::application::usecases::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};
use crate::application::usecases::sale::reallocation::LineRequest;
use crate::application::usecases::sale::set_allocations::{
    SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::undo_check::UndoAccounts;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_advance::{AdvanceMoveTarget, ContractAdvanceMove};
use crate::enterprise::entities::offset::{Offset, OffsetRecord};
use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::Title;
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::calendar::{first_of_month, today};
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

const REASON: &str = "Lançado no contrato errado.";
const NOTES: &str = "Sinal da safra";
const DOWN: &str =
    include_str!("../../../migrations/20270225100000_create_contract_advances.down.sql");
const LIVE_ENTRIES: &str = "SELECT count(*) FROM finance.transactions WHERE deleted_at IS NULL";
const LIVE_ADVANCES: &str =
    "SELECT count(*) FROM finance.contract_advances WHERE reversed_at IS NULL";

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

pub(super) fn test_changes(docs: &Docs) -> Changes {
    Changes::audited(ActionPerformed::new(
        &docs.system(),
        "finance.test",
        "test",
        docs.company_id(),
    ))
}

pub(super) async fn purchase(docs: &Docs) -> Contract {
    contract_of(docs, ContractKind::Purchase).await
}

async fn contract_of(docs: &Docs, kind: ContractKind) -> Contract {
    let contract = docs.kit.contract(
        kind,
        1_000,
        Pricing::Fixed(12_000),
        PaymentModality::OnDelivery,
        None,
        None,
    );
    let mut changes = test_changes(docs);
    changes.contracts.push(Stored::New(contract.clone()));
    docs.repositories
        .unit_of_work
        .commit(changes)
        .await
        .unwrap();
    contract
}

async fn advance(
    docs: &Docs,
    contract: &Contract,
    amount: i64,
) -> Result<ContractAdvanceLine, UseCaseError> {
    RegisterAdvanceUseCase::new(docs.repositories.clone())
        .allowing_advances()
        .handle(
            &docs.owner(),
            RegisterAdvanceRequest {
                contract_id: contract.id(),
                account_id: docs.account.id(),
                amount,
                paid_on: date("2026-02-05"),
                notes: Some(NOTES.to_string()),
                above_contract_confirmed: false,
                retry: None,
            },
        )
        .await
        .map(|response| response.data)
}

async fn entry(docs: &Docs, category: Uuid, direction: CashDirection, on: &str) -> Transaction {
    let entry = Transaction::new(TransactionDraft {
        company_id: docs.company_id(),
        account_id: docs.account.id(),
        direction,
        amount: 2_000_000,
        occurred_on: date(on),
        description: "Pix 100% do sinal",
        origin: TransactionOrigin::Manual(category),
    })
    .unwrap();
    let mut changes = test_changes(docs);
    changes.transactions.push(Stored::New(entry.clone()));
    docs.repositories
        .unit_of_work
        .commit(changes)
        .await
        .unwrap();
    entry
}

async fn link(
    docs: &Docs,
    contract: &Contract,
    transaction_id: Uuid,
) -> Result<ContractAdvanceLine, UseCaseError> {
    LinkAdvanceUseCase::new(docs.repositories.clone())
        .allowing_advances()
        .handle(
            &docs.owner(),
            LinkAdvanceRequest {
                contract_id: contract.id(),
                transaction_id,
                above_contract_confirmed: false,
                retry: None,
            },
        )
        .await
        .map(|response| response.data)
}

async fn offered(docs: &Docs, contract: &Contract, search: Option<&str>) -> Vec<Uuid> {
    let response =
        ListLinkableEntriesUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
            .allowing_advances()
            .handle(
                &docs.owner(),
                ListLinkableEntriesRequest {
                    contract_id: contract.id(),
                    search: search.map(str::to_string),
                    page: None,
                    per_page: None,
                },
            )
            .await
            .unwrap();
    assert_eq!(response.meta.total, response.data.len() as i64);
    response.data.iter().map(Transaction::id).collect()
}

async fn undo(docs: &Docs, line: &ContractAdvanceLine) -> Result<(), UseCaseError> {
    ReverseAdvanceUseCase::new(docs.repositories.clone())
        .handle(
            &docs.owner(),
            ReverseAdvanceRequest {
                id: line.advance.id,
                reason: REASON.to_string(),
            },
        )
        .await
        .map(|_| ())
}

async fn read(docs: &Docs, contract: &Contract) -> Vec<ContractAdvanceLine> {
    docs.repositories
        .contracts
        .advances(docs.company_id(), &[contract.id()])
        .await
        .unwrap()
}

async fn cash(docs: &Docs) -> i64 {
    docs.repositories
        .accounts
        .view(docs.company_id(), docs.account.id())
        .await
        .unwrap()
        .unwrap()
        .balance
}

/// Takes `amount` of the advance off a bill of 1.000,00.
async fn deduct(docs: &Docs, line: &ContractAdvanceLine, amount: i64) -> (Title, Settlement, Uuid) {
    let mut title = docs
        .title_with(
            TitleKind::Payable,
            &docs.expense,
            TitleOrigin::Purchase(Uuid::now_v7()),
        )
        .await;
    let offset = Offset::restore(OffsetRecord {
        id: Uuid::now_v7(),
        company_id: docs.company_id(),
        purpose: OffsetPurpose::ContractAdvance,
        contract_id: None,
        sale_id: None,
        amount,
        settled_on: today(),
        created_at: shared_kernel::now(),
        deleted_at: None,
        reason: Some("Abatido do adiantamento".to_string()),
        created_by: Some(Uuid::now_v7()),
        reversed_by: None,
        reversal_reason: None,
        intercompany_settlement_id: None,
        reason_code: None,
        purchase_id: None,
    })
    .unwrap();
    title.settle(1, amount).unwrap();
    let settlement = Settlement::offset(
        docs.company_id(),
        offset.id(),
        title.id(),
        1,
        amount,
        today(),
    )
    .unwrap();
    let mut changes = test_changes(docs);
    changes.titles.push(Stored::Changed(title.clone()));
    changes.offsets.push(Stored::New(offset.clone()));
    changes.settlements.push(Stored::New(settlement.clone()));
    docs.repositories
        .unit_of_work
        .commit(changes)
        .await
        .unwrap();
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.contract_advance_moves
           (id, company_id, contract_advance_id, offset_id, amount, moved_on, created_by, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, now())",
    )
    .bind(id)
    .bind(docs.company_id())
    .bind(line.advance.id)
    .bind(offset.id())
    .bind(amount)
    .bind(today())
    .bind(Uuid::now_v7())
    .execute(&docs.pool)
    .await
    .unwrap();
    (title, settlement, id)
}

fn is_conflict<T: std::fmt::Debug>(result: Result<T, UseCaseError>) -> bool {
    matches!(
        result,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    )
}

#[sqlx::test(migrations = false)]
async fn an_advance_is_stored_read_and_reversed_with_its_entry(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let before = cash(&docs).await;

    let saved = advance(&docs, &contract, 2_000_000).await.unwrap();

    assert_eq!(cash(&docs).await, before - 2_000_000);
    let lines = read(&docs, &contract).await;
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].balance(), 2_000_000);
    assert_eq!(lines[0].paid_on, date("2026-02-05"));
    assert_eq!(lines[0].account_id, docs.account.id());
    assert_eq!(lines[0].advance.notes.as_deref(), Some(NOTES));
    let entry_of = async |company_id| {
        docs.repositories
            .contracts
            .advance_of_transaction(company_id, saved.advance.transaction_id)
            .await
            .unwrap()
    };
    assert_eq!(
        entry_of(docs.company_id()).await,
        Some(AdvanceEntry::Registered)
    );

    let other = Uuid::now_v7();
    assert_eq!(entry_of(other).await, None);
    let contracts = &docs.repositories.contracts;
    assert!(
        contracts
            .advances(other, &[contract.id()])
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        contracts.advance(other, saved.advance.id).await.unwrap(),
        None
    );

    undo(&docs, &saved).await.unwrap();

    assert_eq!(cash(&docs).await, before);
    let lines = read(&docs, &contract).await;
    assert_eq!(lines[0].balance(), 0);
    assert_eq!(lines[0].advance.reversed.as_ref().unwrap().reason, REASON);
    assert_eq!(entry_of(docs.company_id()).await, None);
}

#[sqlx::test(migrations = false)]
async fn of_two_people_at_once_one_reverses(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let saved = advance(&docs, &contract, 2_000_000).await.unwrap();

    let (one, other) = tokio::join!(undo(&docs, &saved), undo(&docs, &saved));

    assert_ne!(one.is_ok(), other.is_ok(), "{one:?} {other:?}");
    let refused = one.and(other);
    assert!(
        matches!(
            refused,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_))
                | UseCaseError::Domain(DomainError::Rule {
                    code: "contract_advance_reversed",
                    ..
                }))
        ),
        "{refused:?}"
    );
    assert_eq!(count(&pool, LIVE_ENTRIES).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_contract_is_never_removed_with_an_advance_that_came_at_the_same_time(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let remove = async || {
        RemoveContractUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
            .handle(
                &docs.owner(),
                RemoveContractRequest {
                    id: contract.id(),
                    reason: Some("Digitado duas vezes".to_string()),
                },
            )
            .await
            .map(|_| ())
    };

    let (saved, removed) = tokio::join!(advance(&docs, &contract, 1_000), remove());

    assert_ne!(saved.is_ok(), removed.is_ok(), "{saved:?} {removed:?}");
    assert_eq!(count(&pool, LIVE_ADVANCES).await, i64::from(saved.is_ok()));
    assert_eq!(count(&pool, LIVE_ENTRIES).await, i64::from(saved.is_ok()));
}

#[sqlx::test(migrations = false)]
async fn an_advance_used_meanwhile_is_not_reversed(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let saved = advance(&docs, &contract, 2_000_000).await.unwrap();
    deduct(&docs, &saved, 40_000).await;

    let mut stale = saved.advance.clone();
    stale.reverse(Uuid::now_v7(), REASON);
    let mut changes = test_changes(&docs);
    changes.contract_advances.push(Stored::Changed(stale));
    let result = docs.repositories.unit_of_work.commit(changes).await;

    assert!(is_conflict(result.map_err(UseCaseError::from)));
    assert_eq!(read(&docs, &contract).await[0].balance(), 1_960_000);
}

#[sqlx::test(migrations = false)]
async fn the_money_counts_on_its_day_and_never_again_when_deducted(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let saved = advance(&docs, &contract, 2_000_000).await.unwrap();
    let kept = cash(&docs).await;

    let (title, settlement, _) = deduct(&docs, &saved, 40_000).await;

    assert_eq!(cash(&docs).await, kept);
    let report = docs
        .repositories
        .categories
        .report(docs.company_id(), date("2026-01-01"), today())
        .await
        .unwrap();
    let done: i64 = report.iter().map(|totals| totals.done).sum();
    assert_eq!(done, 2_000_000);
    let stored = docs
        .repositories
        .titles
        .find(docs.company_id(), title.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.open_amount(), 60_000);
    let line = read(&docs, &contract).await.remove(0);
    assert_eq!(line.moved(), (40_000, 0));
    assert_eq!(line.moves[0].title_id, Some(title.id()));

    let refused = RemoveSettlementUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(
            &docs.owner(),
            RemoveSettlementRequest {
                id: settlement.id(),
                reason: REASON.to_string(),
            },
        )
        .await
        .map(|_| ());
    assert!(
        matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "settlement_of_contract_advance",
                ..
            }))
        ),
        "{refused:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_export_has_the_advances_and_their_moves_reversed_ones_too(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let gone = advance(&docs, &contract, 5_000).await.unwrap();
    undo(&docs, &gone).await.unwrap();
    let saved = advance(&docs, &contract, 2_000_000).await.unwrap();
    let (_, _, move_id) = deduct(&docs, &saved, 40_000).await;

    let files = export_company(&pool, docs.company_id()).await.unwrap();
    let row = |path: &str, id: Uuid| {
        let file = files.iter().find(|entry| entry.path() == path).unwrap();
        let text = String::from_utf8(file.bytes().to_vec()).unwrap();
        text.lines()
            .find(|line| line.starts_with(&id.to_string()))
            .unwrap()
            .to_string()
    };

    let sheet = "financeiro/adiantamentos_dos_contratos.csv";
    let live = row(sheet, saved.advance.id);
    assert!(
        live.contains(&format!(";Não;20000,00;05/02/2026;{NOTES};")),
        "{live}"
    );
    let reversed = row(sheet, gone.advance.id);
    assert!(reversed.ends_with(&format!(";{REASON}")), "{reversed}");
    let used = row("financeiro/movimentos_dos_adiantamentos.csv", move_id);
    assert!(
        used.starts_with(&format!(
            "{move_id};{};Abatimento em uma conta;",
            saved.advance.id
        )),
        "{used}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_companys_purge_takes_its_advances_and_what_was_done_with_them(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let saved = advance(&docs, &contract, 2_000_000).await.unwrap();
    deduct(&docs, &saved, 40_000).await;

    PurgeCompanyFinanceUseCase::new(
        std::sync::Arc::new(PgCompanyDataRepository::new(pool.clone())),
        docs.repositories.unit_of_work.clone(),
        docs.kit.storage.clone(),
    )
    .handle(
        &docs.system(),
        PurgeCompanyFinanceRequest {
            inbox: inbox("finance.CompanyPurged"),
        },
    )
    .await
    .unwrap();

    for table in [
        "SELECT count(*) FROM finance.contract_advances",
        "SELECT count(*) FROM finance.contract_advance_moves",
        "SELECT count(*) FROM finance.contracts",
    ] {
        assert_eq!(count(&pool, table).await, 0, "{table}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_forgotten_partner_loses_the_texts_of_his_own_advances_only(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let saved = advance(&docs, &contract, 5_000).await.unwrap();
    undo(&docs, &saved).await.unwrap();
    let texts_after = async |partner_id| {
        ForgetEncontroReasonsUseCase::new(docs.repositories.clone())
            .handle(&docs.system(), partner_id, inbox("finance.PartnerPurged"))
            .await
            .unwrap();
        let line = read(&docs, &contract).await.remove(0);
        (line.advance.notes, line.advance.reversed.unwrap().reason)
    };

    assert_eq!(
        texts_after(Uuid::now_v7()).await,
        (Some(NOTES.to_string()), REASON.to_string())
    );
    assert_eq!(
        texts_after(contract.partner_id()).await,
        (None, "Removido a pedido do titular".to_string())
    );
}

#[sqlx::test(migrations = false)]
async fn whoever_is_or_was_in_the_contract_takes_the_texts_of_its_advances_with_him(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    for (sql, partner_id) in [
        (
            "INSERT INTO finance.contract_buyers (contract_id, partner_id, company_id, added_at)
             VALUES ($1, $2, $3, now())",
            docs.kit.buyer,
        ),
        (
            "INSERT INTO finance.brokerages
               (id, contract_id, broker_id, company_id, rate_kind, rate_value, ended_at, created_at)
             VALUES (gen_random_uuid(), $1, $2, $3, 'per_sack', 10, now(), now())",
            docs.kit.broker,
        ),
        (
            "UPDATE finance.contracts SET former_partner_ids = ARRAY[$2]::uuid[]
             WHERE id = $1 AND company_id = $3",
            docs.kit.supplier,
        ),
    ] {
        let contract = purchase(&docs).await;
        let saved = advance(&docs, &contract, 5_000).await.unwrap();
        undo(&docs, &saved).await.unwrap();
        sqlx::query(sql)
            .bind(contract.id())
            .bind(partner_id)
            .bind(docs.company_id())
            .execute(&pool)
            .await
            .unwrap();

        ForgetEncontroReasonsUseCase::new(docs.repositories.clone())
            .handle(&docs.system(), partner_id, inbox("finance.PartnerPurged"))
            .await
            .unwrap();

        let line = read(&docs, &contract).await.remove(0);
        assert_eq!(line.advance.notes, None);
        assert_eq!(
            line.advance.reversed.unwrap().reason,
            "Removido a pedido do titular"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_migration_is_taken_back_only_while_no_advance_exists(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    super::testing::revert_after(&pool, "20270219110000").await;
    super::testing::reapply_after(&pool, "20270219110000").await;
    let contract = purchase(&docs).await;
    advance(&docs, &contract, 5_000).await.unwrap();

    let refused = sqlx::raw_sql(DOWN).execute(&pool).await.unwrap_err();

    assert!(
        refused.to_string().contains("undoing would lose it"),
        "{refused}"
    );
    assert_eq!(count(&pool, LIVE_ADVANCES).await, 1);
}

#[sqlx::test(migrations = false)]
async fn an_old_entry_is_offered_linked_and_unlinked_without_changing(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let expense = docs.expense.id();
    let old = entry(&docs, expense, CashDirection::Out, "2026-01-10").await;
    let new = entry(&docs, expense, CashDirection::Out, "2026-01-20").await;
    entry(&docs, docs.payroll.id(), CashDirection::Out, "2026-01-20").await;
    let returned = entry(&docs, expense, CashDirection::Out, "2026-01-21").await;
    let kept = cash(&docs).await;
    let used = advance(&docs, &contract, 1_000).await.unwrap();
    sqlx::query(
        "INSERT INTO finance.contract_advance_moves
           (id, company_id, contract_advance_id, transaction_id, amount, moved_on, created_by,
            created_at)
         VALUES ($1, $2, $3, $4, 1000, $5, $6, now())",
    )
    .bind(Uuid::now_v7())
    .bind(docs.company_id())
    .bind(used.advance.id)
    .bind(returned.id())
    .bind(today())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(offered(&docs, &contract, None).await, [new.id(), old.id()]);
    assert_eq!(offered(&docs, &contract, Some("100% DO")).await.len(), 2);
    assert_eq!(offered(&docs, &contract, Some("20.000,00")).await.len(), 2);
    assert!(offered(&docs, &contract, Some("200%")).await.is_empty());
    assert!(link(&docs, &contract, returned.id()).await.is_err());

    let saved = link(&docs, &contract, old.id()).await.unwrap();

    assert_eq!(cash(&docs).await, kept - 1_000);
    assert_eq!(offered(&docs, &contract, None).await, [new.id()]);
    let of = async |id| {
        docs.repositories
            .transactions
            .entry(docs.company_id(), id)
            .await
            .unwrap()
            .unwrap()
    };
    let shown = of(old.id()).await;
    assert_eq!(
        shown.advance.map(|one| one.contract_id),
        Some(contract.id())
    );
    assert_eq!(shown.transaction.version(), old.version() + 1);
    assert_eq!(of(new.id()).await.advance, None);

    undo(&docs, &saved).await.unwrap();

    assert_eq!(cash(&docs).await, kept - 1_000);
    assert_eq!(of(old.id()).await.advance, None);
    assert_eq!(offered(&docs, &contract, None).await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn an_entry_changed_or_removed_meanwhile_is_not_linked_nor_the_other_way(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let read = entry(&docs, docs.expense.id(), CashDirection::Out, "2026-01-10").await;
    let saved = link(&docs, &contract, read.id()).await.unwrap();

    let mut removed = read.clone();
    removed.remove();
    let mut changes = test_changes(&docs);
    changes.transactions.push(Stored::Changed(removed));
    let result = docs.repositories.unit_of_work.commit(changes).await;
    assert!(is_conflict(result.map_err(UseCaseError::from)));

    undo(&docs, &saved).await.unwrap();
    let mut changes = test_changes(&docs);
    changes.linked_entry = Some(read);
    let result = docs.repositories.unit_of_work.commit(changes).await;
    assert!(is_conflict(result.map_err(UseCaseError::from)));
}

#[sqlx::test(migrations = false)]
async fn an_entry_of_an_account_that_is_a_card_by_then_is_not_linked(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let read = entry(&docs, docs.expense.id(), CashDirection::Out, "2026-01-10").await;
    sqlx::query("UPDATE finance.accounts SET kind = 'card' WHERE id = $1")
        .bind(docs.account.id())
        .execute(&pool)
        .await
        .unwrap();

    let mut changes = test_changes(&docs);
    changes.linked_entry = Some(read);
    let result = docs.repositories.unit_of_work.commit(changes).await;

    assert!(is_conflict(result.map_err(UseCaseError::from)));
}

#[sqlx::test(migrations = false)]
async fn of_two_people_at_once_one_links_the_entry(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (one, other) = (purchase(&docs).await, purchase(&docs).await);
    let read = entry(&docs, docs.expense.id(), CashDirection::Out, "2026-01-10").await;

    let (first, second) =
        tokio::join!(link(&docs, &one, read.id()), link(&docs, &other, read.id()));

    assert_ne!(first.is_ok(), second.is_ok(), "{first:?} {second:?}");
    assert_eq!(count(&pool, LIVE_ADVANCES).await, 1);
}

/// A bill of 1.000,00 and the changes that take `amount` of the advance off it.
async fn deduction(docs: &Docs, line: &ContractAdvanceLine, amount: i64) -> (Title, Uuid, Changes) {
    deduction_of(docs, line, amount, Uuid::now_v7()).await
}

async fn deduction_of(
    docs: &Docs,
    line: &ContractAdvanceLine,
    amount: i64,
    purchase_id: Uuid,
) -> (Title, Uuid, Changes) {
    let origin = TitleOrigin::Purchase(purchase_id);
    let title = docs
        .title_with(TitleKind::Payable, &docs.expense, origin)
        .await;
    deduction_on(docs, line, amount, title)
}

fn deduction_on(
    docs: &Docs,
    line: &ContractAdvanceLine,
    amount: i64,
    mut title: Title,
) -> (Title, Uuid, Changes) {
    let by = Uuid::now_v7();
    let planned = Offset::deduct_advance(&mut title, amount, today(), by).unwrap();
    let offset_id = planned.offset.id();
    let mut changes = test_changes(docs);
    changes.titles.push(Stored::Changed(title.clone()));
    changes.offsets.push(Stored::New(planned.offset));
    changes
        .settlements
        .extend(planned.settlements.into_iter().map(Stored::New));
    changes
        .contract_advance_moves
        .push(Stored::New(ContractAdvanceMove {
            id: Uuid::now_v7(),
            company_id: docs.company_id(),
            advance_id: line.advance.id,
            target: AdvanceMoveTarget::Deduction { offset_id },
            amount,
            moved_on: today(),
            created_by: by,
            created_at: shared_kernel::now(),
            reversed: None,
        }));
    (title, offset_id, changes)
}

#[sqlx::test(migrations = false)]
async fn a_deduction_is_stored_and_undone_with_its_bill(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let saved = advance(&docs, &contract, 100_000).await.unwrap();
    let kept = cash(&docs).await;
    let (title, offset_id, changes) = deduction(&docs, &saved, 40_000).await;
    docs.repositories
        .unit_of_work
        .commit(changes)
        .await
        .unwrap();
    let contracts = &docs.repositories.contracts;
    let line = contracts
        .advance_of_offset(docs.company_id(), offset_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(line.balance(), 60_000);
    assert_eq!(line.moves[0].title_id, Some(title.id()));
    assert_eq!(
        contracts
            .advance_of_offset(Uuid::now_v7(), offset_id)
            .await
            .unwrap(),
        None
    );
    assert_eq!(cash(&docs).await, kept);

    let undone = ReverseOffsetUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(
            &docs.owner(),
            ReverseOffsetRequest {
                id: offset_id,
                reason: REASON.to_string(),
                version: title.version() + 1,
            },
        )
        .await
        .unwrap();

    assert_eq!(undone.data.title.settled(), 0);
    let lines = read(&docs, &contract).await;
    assert_eq!(lines[0].balance(), 100_000);
    let reversed = lines[0].moves[0].entry.reversed.as_ref();
    assert_eq!(reversed.unwrap().reason, REASON);
}

#[sqlx::test(migrations = false)]
async fn of_two_deductions_at_once_above_the_balance_one_is_saved(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let saved = advance(&docs, &contract, 50_000).await.unwrap();
    let (_, _, one) = deduction(&docs, &saved, 40_000).await;
    let (_, _, other) = deduction(&docs, &saved, 40_000).await;

    let work = &docs.repositories.unit_of_work;
    let (one, other) = tokio::join!(work.commit(one), work.commit(other));

    assert_ne!(one.is_ok(), other.is_ok(), "{one:?} {other:?}");
    assert!(is_conflict(one.and(other).map_err(UseCaseError::from)));
    assert_eq!(read(&docs, &contract).await[0].balance(), 10_000);
}

#[sqlx::test(migrations = false)]
async fn nothing_is_deducted_from_an_advance_reversed_meanwhile(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let saved = advance(&docs, &contract, 50_000).await.unwrap();
    let (title, _, changes) = deduction(&docs, &saved, 40_000).await;
    undo(&docs, &saved).await.unwrap();

    let result = docs.repositories.unit_of_work.commit(changes).await;

    assert!(is_conflict(result.map_err(UseCaseError::from)));
    let stored = docs
        .repositories
        .titles
        .find(docs.company_id(), title.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.settled(), 0);
}

async fn loaded(docs: &Docs, contract: &Contract) -> Uuid {
    let mut load = Purchase::new(PurchaseDraft {
        company_id: docs.company_id(),
        producer_id: docs.kit.producer,
        product_id: docs.kit.soybean.id,
        quantity: sacks(10),
        purchased_on: date("2026-02-10"),
        purchased_at: None,
        harvest_id: None,
    })
    .unwrap();
    load.price_by_contract(contract.id(), 12_000, None).unwrap();
    let load_id = load.id();
    let mut changes = test_changes(docs);
    changes.purchases.push(Stored::New(load));
    docs.repositories
        .unit_of_work
        .commit(changes)
        .await
        .unwrap();
    load_id
}

#[sqlx::test(migrations = false)]
async fn a_rejected_purchase_is_stored_with_its_deduction_given_back(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let saved = advance(&docs, &contract, 100_000).await.unwrap();
    let load_id = loaded(&docs, &contract).await;
    let work = &docs.repositories.unit_of_work;
    let (title, offset_id, changes) = deduction_of(&docs, &saved, 40_000, load_id).await;
    work.commit(changes).await.unwrap();

    RejectPurchaseUseCase::new(docs.repositories.clone())
        .handle(
            &docs.system(),
            RejectPurchaseRequest {
                purchase_id: load_id,
                code: "insufficient_stock".to_string(),
                inbox: inbox("finance.PurchaseRejected"),
            },
        )
        .await
        .unwrap();

    let stored = docs
        .repositories
        .titles
        .find(docs.company_id(), title.id())
        .await
        .unwrap()
        .unwrap();
    assert!(stored.is_reversed());
    let lines = read(&docs, &contract).await;
    assert_eq!(lines[0].balance(), 100_000);
    let entry = &lines[0].moves[0].entry;
    assert!(entry.takes(offset_id));
    assert_eq!(entry.reversed.as_ref().unwrap().by, Uuid::nil());
}

#[sqlx::test(migrations = false)]
async fn a_deduction_is_read_with_the_day_of_its_load_and_apart_in_the_bill(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let saved = advance(&docs, &contract, 100_000).await.unwrap();
    let load_id = loaded(&docs, &contract).await;
    let (title, _, changes) = deduction_of(&docs, &saved, 40_000, load_id).await;
    docs.repositories
        .unit_of_work
        .commit(changes)
        .await
        .unwrap();

    let lines = read(&docs, &contract).await;
    let line = &lines[0].moves[0];
    let settlements = &docs.repositories.settlements;
    let shares = settlements
        .not_charged_shares(docs.company_id(), &[title.id()])
        .await
        .unwrap();
    let elsewhere = settlements
        .not_charged_shares(Uuid::now_v7(), &[title.id()])
        .await
        .unwrap();

    assert_eq!(line.title_id, Some(title.id()));
    assert_eq!(line.load_on, Some(date("2026-02-10")));
    assert_eq!(shares.len(), 1);
    assert_eq!((shares[0].advance, shares[0].amount), (40_000, 0));
    assert!(elsewhere.is_empty());
}

/// A fixation of the contract, with a bill of 1.000,00 and 400,00 of the advance deducted from it.
async fn fixed(docs: &Docs, contract: &Contract) -> Title {
    let fixation = docs.kit.fixation(contract, 100, 12_000, "2026-03-01");
    let mut changes = test_changes(docs);
    changes.fixations.push(fixation.clone());
    let work = &docs.repositories.unit_of_work;
    work.commit(changes).await.unwrap();
    let origin = TitleOrigin::Fixation(fixation.id());
    let title = docs
        .title_with(TitleKind::Receivable, &docs.expense, origin)
        .await;
    let line = advance(docs, contract, 100_000).await.unwrap();
    let (title, _, changes) = deduction_on(docs, &line, 40_000, title);
    work.commit(changes).await.unwrap();
    title
}

#[sqlx::test(migrations = false)]
async fn a_fixations_deduction_has_its_day_and_never_its_month_holds_a_load(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = contract_of(&docs, ContractKind::Sale).await;
    let title = fixed(&docs, &contract).await;

    let lines = read(&docs, &contract).await;

    let line = &lines[0].moves[0];
    assert_eq!(line.title_id, Some(title.id()));
    assert_eq!(
        (line.load_on, line.fixation),
        (Some(date("2026-03-01")), true)
    );
    let version: i64 = sqlx::query_scalar("SELECT version FROM finance.titles WHERE id = $1")
        .bind(title.id())
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO finance.month_closes
           (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES (gen_random_uuid(), $1, $2, gen_random_uuid(), now(), 'manual')",
    )
    .bind(docs.company_id())
    .bind(first_of_month(today()))
    .execute(&pool)
    .await
    .unwrap();
    let mut tx = pool.begin().await.unwrap();
    let held = UndoAccounts::from([(title.id(), version)]);
    assert!(hold_undo(&mut tx, docs.company_id(), &held).await.is_ok());
}

#[sqlx::test(migrations = false)]
async fn the_expense_report_counts_the_advance_on_its_day_and_never_the_deduction(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let saved = advance(&docs, &contract, 100_000).await.unwrap();
    let (_, _, changes) = deduction_of(&docs, &saved, 40_000, Uuid::now_v7()).await;
    docs.repositories
        .unit_of_work
        .commit(changes)
        .await
        .unwrap();
    let paid = async |from, to| {
        let report = &docs.repositories.expense_report;
        let lines = report
            .sums(docs.company_id(), ExpenseRange { from, to }, false)
            .await
            .unwrap();
        lines.iter().map(|line| line.paid).sum::<i64>()
    };

    assert_eq!(paid(date("2026-02-05"), date("2026-02-05")).await, 100_000);
    assert_eq!(paid(today(), today()).await, 0);
}

async fn give_back(
    docs: &Docs,
    contract: &Contract,
    amount: i64,
) -> Result<ContractAdvanceLine, UseCaseError> {
    GiveBackAdvanceUseCase::new(docs.repositories.clone())
        .allowing_advances()
        .handle(
            &docs.owner(),
            GiveBackAdvanceRequest {
                contract_id: contract.id(),
                account_id: docs.account.id(),
                amount,
                returned_on: date("2026-02-20"),
                retry: None,
            },
        )
        .await
        .map(|response| response.data)
}

#[sqlx::test(migrations = false)]
async fn a_return_is_stored_read_and_undone_with_its_entry(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    advance(&docs, &contract, 100_000).await.unwrap();
    let kept = cash(&docs).await;

    let saved = give_back(&docs, &contract, 30_000).await.unwrap();

    assert_eq!(cash(&docs).await, kept + 30_000);
    assert_eq!(read(&docs, &contract).await, std::slice::from_ref(&saved));
    assert_eq!(saved.balance(), 70_000);
    let entry = &saved.moves[0].entry;
    let AdvanceMoveTarget::Return { transaction_id } = entry.target else {
        panic!("{entry:?}");
    };
    let contracts = &docs.repositories.contracts;
    let other = Uuid::now_v7();
    let guarded = contracts
        .advance_of_transaction(docs.company_id(), transaction_id)
        .await
        .unwrap();
    assert_eq!(guarded, Some(AdvanceEntry::Returned));
    assert_eq!(
        contracts.advance_of_return(other, entry.id).await.unwrap(),
        None
    );
    let undo_return = async || {
        UndoReturnUseCase::new(docs.repositories.clone())
            .handle(
                &docs.owner(),
                UndoReturnRequest {
                    id: entry.id,
                    reason: REASON.to_string(),
                },
            )
            .await
    };

    let (one, two) = tokio::join!(undo_return(), undo_return());

    assert_ne!(one.is_ok(), two.is_ok(), "{one:?} {two:?}");
    assert_eq!(cash(&docs).await, kept);
    assert_eq!(read(&docs, &contract).await[0].balance(), 100_000);
}

#[sqlx::test(migrations = false)]
async fn of_a_return_and_a_deduction_at_once_above_the_balance_one_is_saved(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let saved = advance(&docs, &contract, 100_000).await.unwrap();
    let (_, _, changes) = deduction(&docs, &saved, 60_000).await;
    let work = &docs.repositories.unit_of_work;

    let (deducted, given) = tokio::join!(work.commit(changes), give_back(&docs, &contract, 60_000));

    assert_ne!(deducted.is_ok(), given.is_ok(), "{deducted:?} {given:?}");
    assert_eq!(read(&docs, &contract).await[0].balance(), 40_000);
}

async fn reported(docs: &Docs, category: Uuid, from: NaiveDate, to: NaiveDate) -> [i64; 5] {
    let company_id = docs.company_id();
    let next = to + chrono::Duration::days(1);
    let mut conn = docs.pool.acquire().await.unwrap();
    let report = docs
        .repositories
        .expense_report
        .sums(company_id, ExpenseRange { from, to }, false)
        .await
        .unwrap();
    let categories = docs.repositories.categories.report(company_id, from, to);
    let months = find_categories_by_month(&mut conn, company_id, CategoryKind::Expense, from, next)
        .await
        .unwrap();
    let partners = find_paid_by_partner(&mut conn, company_id, from, next)
        .await
        .unwrap();
    let expenses = find_category_expenses(&docs.pool, company_id, &[category], from, to)
        .await
        .unwrap();
    let general = find_general_expenses(&docs.pool, company_id, from, to)
        .await
        .unwrap();
    assert_eq!(
        partners.iter().map(|line| line.amount).sum::<i64>(),
        general
    );
    [
        report.iter().map(|line| line.paid).sum(),
        categories
            .await
            .unwrap()
            .iter()
            .filter(|line| line.category_id == category)
            .map(|line| line.done)
            .sum(),
        months
            .iter()
            .filter(|line| line.id == category)
            .flat_map(|line| &line.amounts)
            .map(|amount| amount.amount)
            .sum(),
        expenses.iter().map(|line| line.amount).sum(),
        general,
    ]
}

#[sqlx::test(migrations = false)]
async fn every_report_takes_a_return_off_the_category_of_its_advance_and_only_it(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let category = docs.expense.id();
    let paid = entry(&docs, category, CashDirection::Out, "2026-02-05").await;
    link(&docs, &contract, paid.id()).await.unwrap();
    let (from, to) = (date("2026-02-01"), date("2026-02-28"));
    assert_eq!(reported(&docs, category, from, to).await, [2_000_000; 5]);

    let saved = give_back(&docs, &contract, 500_000).await.unwrap();

    assert_eq!(reported(&docs, category, from, to).await, [1_500_000; 5]);
    let day = date("2026-02-20");
    assert_eq!(reported(&docs, category, day, day).await, [-500_000; 5]);

    UndoReturnUseCase::new(docs.repositories.clone())
        .handle(
            &docs.owner(),
            UndoReturnRequest {
                id: saved.moves[0].entry.id,
                reason: REASON.to_string(),
            },
        )
        .await
        .unwrap();

    assert_eq!(reported(&docs, category, from, to).await, [2_000_000; 5]);
}

#[sqlx::test(migrations = false)]
async fn the_list_finds_the_contracts_with_something_left(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let without = purchase(&docs).await;
    advance(&docs, &contract, 100_000).await.unwrap();
    let list = async |company_id, left| {
        let filter = ContractFilter {
            advance_balance: Some(left),
            ..ContractFilter::default()
        };
        let page = PageRequest::new(None, None).unwrap();
        let contracts = &docs.repositories.contracts;
        let found = contracts.list(company_id, &filter, &page).await.unwrap();
        assert_eq!(found.total, found.items.len() as i64);
        found.items.iter().map(Contract::id).collect::<Vec<_>>()
    };

    assert_eq!(list(docs.company_id(), true).await, [contract.id()]);
    assert_eq!(list(docs.company_id(), false).await, [without.id()]);
    assert!(list(Uuid::now_v7(), true).await.is_empty());

    give_back(&docs, &contract, 100_000).await.unwrap();

    assert!(list(docs.company_id(), true).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_canceled_or_undone_sale_is_stored_with_its_deduction_given_back(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    for canceled in [true, false] {
        let contract = contract_of(&docs, ContractKind::Sale).await;
        advance(&docs, &contract, 100_000).await.unwrap();
        let sale = docs.kit.sale(docs.kit.buyer, 100, "2026-03-10T15:00:00Z");
        let mut changes = test_changes(&docs);
        changes.sales.push(Stored::New(sale.clone()));
        let work = &docs.repositories.unit_of_work;
        work.commit(changes).await.unwrap();
        SetSaleAllocationsUseCase::new(
            docs.repositories.clone(),
            docs.kit.ports.clone(),
            docs.kit.fiscal_notes.clone(),
        )
        .handle(
            &docs.owner(),
            SetSaleAllocationsRequest {
                id: sale.id(),
                version: sale.version(),
                allocations: vec![LineRequest {
                    contract_id: contract.id(),
                    quantity: sacks(if canceled { 40 } else { 100 }),
                }],
                remainder_price_per_sack: None,
                confirm_over_contract: false,
                confirm_end_allocations: true,
                correction: None,
            },
        )
        .await
        .unwrap();
        let sales = &docs.repositories.sales;
        let stored = sales.find(docs.company_id(), sale.id()).await.unwrap();
        let part = stored.unwrap().allocations().active()[0].id();
        let titles = &docs.repositories.titles;
        let bills = titles
            .by_origins(docs.company_id(), &[TitleOrigin::SaleAllocation(part)])
            .await
            .unwrap();
        let title = &bills[0];
        DeductAdvanceUseCase::new(docs.repositories.clone())
            .allowing_advances()
            .handle(
                &docs.owner(),
                DeductAdvanceRequest {
                    title_id: title.id(),
                    version: title.version(),
                    amount: 100_000,
                    retry: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(read(&docs, &contract).await[0].balance(), 0);

        if canceled {
            CancelSaleUseCase::new(docs.repositories.clone())
                .handle(&docs.owner(), CancelSaleRequest { id: sale.id() })
                .await
                .unwrap();
        } else {
            let movement = MovementRegistered {
                origin: None,
                grain_debt_action_id: None,
                price_per_sack: None,
                due_on: None,
                residue_of_ticket_id: None,
                reverses_transfer_purpose: None,
                actor_user_id: None,
                covered_quantity: None,
                movement_id: Uuid::now_v7(),
                company_id: docs.company_id(),
                product_id: docs.kit.soybean.id,
                category: "grain".to_string(),
                kind: MovementKind::Reversal,
                transfer_purpose: None,
                counterparty_id: None,
                source_ticket_id: None,
                input_purchase_id: None,
                purchase_id: None,
                reverses_id: Some(sale.movement_id()),
                occurred_at: Utc::now(),
                changes: Vec::new(),
            };
            ApplyMovementUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
                .handle(
                    &docs.system(),
                    ApplyMovementRequest {
                        movement,
                        inbox: inbox("finance.MovementRegistered"),
                    },
                )
                .await
                .unwrap();
        }

        let stored = titles
            .find_any(docs.company_id(), title.id())
            .await
            .unwrap()
            .unwrap();
        assert!(stored.is_reversed());
        let lines = read(&docs, &contract).await;
        assert_eq!(lines[0].balance(), 100_000);
        assert!(!lines[0].moves[0].entry.is_live());
    }
}

#[sqlx::test(migrations = false)]
async fn a_month_closed_after_the_check_holds_the_undo_of_a_load_deducted_in_it(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    let line = advance(&docs, &contract, 50_000).await.unwrap();
    let (title, _, move_id) = deduct(&docs, &line, 30_000).await;
    let version: i64 = sqlx::query_scalar("SELECT version FROM finance.titles WHERE id = $1")
        .bind(title.id())
        .fetch_one(&pool)
        .await
        .unwrap();
    let read = UndoAccounts::from([(title.id(), version)]);
    let month = first_of_month(today());
    sqlx::query(
        "INSERT INTO finance.month_closes
           (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES (gen_random_uuid(), $1, $2, gen_random_uuid(), now(), 'manual')",
    )
    .bind(docs.company_id())
    .bind(month)
    .execute(&pool)
    .await
    .unwrap();

    let mut tx = pool.begin().await.unwrap();
    let refused = hold_undo(&mut tx, docs.company_id(), &read).await;
    tx.rollback().await.unwrap();
    assert!(matches!(
        refused,
        Err(RepositoryError::PeriodClosed { month: closed, .. }) if closed == month
    ));

    sqlx::query(
        "UPDATE finance.contract_advance_moves
         SET reversed_by = gen_random_uuid(), reversed_at = now(), reversal_reason = 'Desfeito'
         WHERE id = $1",
    )
    .bind(move_id)
    .execute(&pool)
    .await
    .unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert!(hold_undo(&mut tx, docs.company_id(), &read).await.is_ok());
}

async fn foreseen(docs: &Docs, company_id: Uuid, until: &str, sees: bool) -> ForecastFigures {
    PgCashForecastReader::new(docs.pool.clone())
        .read(company_id, date("2026-10-15"), date(until), true, sees)
        .await
        .unwrap()
}

/// The bill of a load of the contract, of 1.000,00.
pub(super) async fn owed_on(docs: &Docs, contract: &Contract, due_on: &str) -> Title {
    let origin = TitleOrigin::Purchase(loaded(docs, contract).await);
    let title = docs
        .title_with(TitleKind::Payable, &docs.expense, origin)
        .await;
    sqlx::query("UPDATE finance.installments SET due_on = $2 WHERE title_id = $1")
        .bind(title.id())
        .bind(date(due_on))
        .execute(&docs.pool)
        .await
        .unwrap();
    title
}

fn to_pay(payable: i64) -> ForecastAmounts {
    ForecastAmounts {
        receivable: 0,
        payable,
    }
}

#[sqlx::test(migrations = false)]
async fn the_forecast_takes_the_advance_off_the_contracts_bills_the_first_due_first(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    advance(&docs, &contract, 150_000).await.unwrap();
    owed_on(&docs, &contract, "2026-10-20").await;
    owed_on(&docs, &contract, "2026-10-10").await;
    owed_on(&docs, &purchase(&docs).await, "2026-10-20").await;
    let day = date("2026-10-20");
    let company_id = docs.company_id();

    let found = foreseen(&docs, company_id, "2026-10-31", true).await;

    assert_eq!(found.overdue, to_pay(0));
    assert_eq!(found.due, BTreeMap::from([(day, to_pay(150_000))]));
    assert_eq!(found.advances, to_pay(150_000));
    let sooner = foreseen(&docs, company_id, "2026-10-16", true).await;
    assert_eq!(sooner.advances, to_pay(100_000));
    let whole = foreseen(&docs, company_id, "2026-10-31", false).await;
    assert_eq!(whole.overdue, to_pay(100_000));
    assert_eq!(whole.due, BTreeMap::from([(day, to_pay(200_000))]));
    assert_eq!(whole.advances, to_pay(0));
    let other = foreseen(&docs, Uuid::now_v7(), "2026-10-31", true).await;
    assert_eq!(other, ForecastFigures::default());
}

#[sqlx::test(migrations = false)]
async fn the_forecast_never_goes_below_zero_nor_lowers_an_undone_load(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let contract = purchase(&docs).await;
    advance(&docs, &contract, 500_000).await.unwrap();
    let undone = owed_on(&docs, &contract, "2026-10-18").await;
    owed_on(&docs, &contract, "2026-10-20").await;
    sqlx::query("UPDATE finance.purchases SET status = 'reverted' WHERE id = $1")
        .bind(undone.origin().id())
        .execute(&pool)
        .await
        .unwrap();

    let found = foreseen(&docs, docs.company_id(), "2026-10-31", true).await;

    assert!(found.due.is_empty(), "{:?}", found.due);
    assert_eq!(found.undone, to_pay(100_000));
    assert_eq!(found.advances, to_pay(100_000));
}

/// A load of 40 sacas on a contract a fixar, priced by a fixation of R$ 140,00.
pub(super) async fn fixed_load(docs: &Docs) -> (Contract, Sale) {
    let kit = &docs.kit;
    let contract = kit.contract(
        ContractKind::Sale,
        1_000,
        Pricing::ToBeFixed,
        PaymentModality::OnFixation,
        None,
        None,
    );
    let sale = kit.sale(kit.buyer, 40, "2026-03-10T15:00:00Z");
    let mut changes = test_changes(docs);
    changes.contracts.push(Stored::New(contract.clone()));
    changes.sales.push(Stored::New(sale.clone()));
    let work = &docs.repositories.unit_of_work;
    work.commit(changes).await.unwrap();
    let mut changes = test_changes(docs);
    let fixation = kit.fixation(&contract, 100, 14_000, "2026-03-01");
    changes.fixations.push(fixation);
    work.commit(changes).await.unwrap();
    (contract, sale)
}

/// The whole load goes to the contract, priced by its fixation.
pub(super) async fn delivered(docs: &Docs, contract: &Contract, sale: &Sale) {
    let request = SetSaleAllocationsRequest {
        id: sale.id(),
        version: sale.version(),
        allocations: vec![LineRequest {
            contract_id: contract.id(),
            quantity: sacks(40),
        }],
        remainder_price_per_sack: None,
        confirm_over_contract: false,
        confirm_end_allocations: true,
        correction: None,
    };
    let allocate = SetSaleAllocationsUseCase::new(
        docs.repositories.clone(),
        docs.kit.ports.clone(),
        docs.kit.fiscal_notes.clone(),
    );
    Box::pin(allocate.handle(&docs.owner(), request))
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_forecast_takes_the_advance_off_a_fixations_bill(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (contract, sale) = fixed_load(&docs).await;
    advance(&docs, &contract, 100_000).await.unwrap();
    delivered(&docs, &contract, &sale).await;

    let found = foreseen(&docs, docs.company_id(), "2027-12-31", true).await;

    let due: i64 = found.due.values().map(|amounts| amounts.receivable).sum();
    assert_eq!(due + found.overdue.receivable, 460_000);
    assert_eq!(found.advances.receivable, 100_000);
}
