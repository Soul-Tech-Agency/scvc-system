//! A reversed payment kept as the customer's credit, against Postgres.
use shared_kernel::{DomainError, PageRequest, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::dashboard_queries::find_receiving_capacity_totals;
use super::document_tests::{Docs, form, pdf};
use super::export::export_company;
use crate::application::repositories::traits::transaction_repository::TransactionFilter;
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::document::create::CreateForm;
use crate::application::usecases::document::link::UnlinkDocumentUseCase;
use crate::application::usecases::document::replace::ReplaceDocumentUseCase;
use crate::application::usecases::fixtures::{date, inbox, owner};
use crate::application::usecases::forget_encontro_reasons::ForgetEncontroReasonsUseCase;
use crate::application::usecases::partner_credit::give_back::{
    ReturnCreditRequest, ReturnCreditUseCase,
};
use crate::application::usecases::partner_credit::undo::{
    UndoCreditMoveRequest, UndoCreditMoveUseCase,
};
use crate::application::usecases::partner_credit::use_on_bill::{
    UseCreditRequest, UseCreditUseCase,
};
use crate::application::usecases::receiving_capacity::{
    ReceivingCapacityRequest, ReceivingCapacityUseCase,
};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::title::get::{GetTitleRequest, GetTitleUseCase};
use crate::enterprise::entities::document::LinkTarget;
use crate::enterprise::entities::partner_credit::PartnerCreditMove;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::doc_type::DocType;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const REASON: &str = "Venda desfeita, o comprador deixou o valor.";
const DOWN: &str =
    include_str!("../../../migrations/20270216100000_create_partner_credits.down.sql");

async fn sold(docs: &Docs) -> (Title, Settlement) {
    let title = docs
        .title_with(
            TitleKind::Receivable,
            &docs.expense,
            TitleOrigin::Sale(Uuid::now_v7()),
        )
        .await;
    let settlement = docs.settle(&title, 40_000, 2_000, 1_000).await;
    (title, settlement)
}

async fn reverse(docs: &Docs, settlement: &Settlement, keep: bool) -> Result<(), UseCaseError> {
    RemoveSettlementUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .keeping_as_credit(keep)
        .handle(
            &docs.owner(),
            RemoveSettlementRequest {
                id: settlement.id(),
                reason: REASON.to_string(),
            },
        )
        .await
        .map(|_| ())
}

async fn count(docs: &Docs, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&docs.pool).await.unwrap()
}

const LIVE_ENTRIES: &str = "SELECT count(*) FROM finance.transactions WHERE deleted_at IS NULL";
const CREDITS: &str = "SELECT count(*) FROM finance.partner_credits";

#[sqlx::test(migrations = false)]
async fn the_credit_is_stored_read_and_exported_and_the_money_stays(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (title, settlement) = sold(&docs).await;

    reverse(&docs, &settlement, true).await.unwrap();

    assert_eq!(count(&docs, LIVE_ENTRIES).await, 1);
    let shown = GetTitleUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(&docs.owner(), GetTitleRequest { id: title.id() })
        .await
        .unwrap();
    assert_eq!(shown.data.title.open_amount(), 100_000);
    let [credit] = shown.customer_credits.as_slice() else {
        panic!("one credit: {:?}", shown.customer_credits);
    };
    assert_eq!(credit.line.credit.amount, 41_000);
    assert_eq!(credit.line.credit.settlement_id, Some(settlement.id()));
    assert_eq!(credit.line.title_id, title.id());
    assert_eq!(credit.line.settled_on, settlement.settled_on());
    assert_eq!(credit.line.reason.as_deref(), Some(REASON));

    let files = export_company(&pool, docs.company_id()).await.unwrap();
    let payments = files
        .iter()
        .find(|entry| entry.path() == "financeiro/baixas.csv")
        .unwrap();
    let text = String::from_utf8(payments.bytes().to_vec()).unwrap();
    assert!(
        text.lines()
            .any(|line| line.starts_with(&settlement.id().to_string())
                && line.contains(";Pagamento que ficou como crédito do cliente;")),
        "{text}"
    );
}

#[sqlx::test(migrations = false)]
async fn of_two_people_at_once_one_reverses_and_the_money_has_one_end(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = sold(&docs).await;

    let (kept, returned) = tokio::join!(
        reverse(&docs, &settlement, true),
        reverse(&docs, &settlement, false)
    );

    assert_ne!(kept.is_ok(), returned.is_ok(), "{kept:?} {returned:?}");
    let expected = i64::from(kept.is_ok());
    assert_eq!(count(&docs, CREDITS).await, expected);
    assert_eq!(count(&docs, LIVE_ENTRIES).await, expected);
    let refused = kept.and(returned).unwrap_err();
    assert!(
        matches!(
            refused,
            UseCaseError::NotFound(_)
                | UseCaseError::Repository(RepositoryError::Conflict(_))
                | UseCaseError::Domain(DomainError::Rule { .. })
        ),
        "{refused:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_companys_purge_takes_its_credits(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = sold(&docs).await;
    reverse(&docs, &settlement, true).await.unwrap();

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

    assert_eq!(count(&docs, CREDITS).await, 0);
    assert_eq!(
        count(&docs, "SELECT count(*) FROM finance.settlements").await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn the_migration_is_not_taken_back_over_a_credit(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = sold(&docs).await;
    reverse(&docs, &settlement, true).await.unwrap();

    let refused = sqlx::raw_sql(DOWN).execute(&pool).await;

    assert!(
        refused
            .unwrap_err()
            .to_string()
            .contains("undoing would lose it")
    );
    assert_eq!(count(&docs, CREDITS).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_forgotten_partner_loses_the_reasons_of_his_own_credits_only(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (title, settlement) = sold(&docs).await;
    reverse(&docs, &settlement, true).await.unwrap();
    let forget = ForgetEncontroReasonsUseCase::new(docs.repositories.clone());
    let reason_after = async |partner_id| {
        forget
            .handle(&docs.system(), partner_id, inbox("finance.PartnerPurged"))
            .await
            .unwrap();
        docs.repositories
            .settlements
            .partner_credits(docs.company_id(), title.partner_id().unwrap())
            .await
            .unwrap()[0]
            .reason
            .clone()
    };

    assert_eq!(reason_after(Uuid::now_v7()).await.as_deref(), Some(REASON));
    assert_eq!(
        reason_after(title.partner_id().unwrap()).await.as_deref(),
        Some("Removido a pedido do titular")
    );
}

#[sqlx::test(migrations = false)]
async fn the_kept_entry_leaves_the_category_of_the_sale_in_the_statement(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (title, settlement) = sold(&docs).await;
    let (_, other) = sold(&docs).await;
    reverse(&docs, &settlement, true).await.unwrap();
    let listed = async |category_id| {
        let filter = TransactionFilter {
            category_id,
            ..TransactionFilter::default()
        };
        docs.repositories
            .transactions
            .list(
                docs.company_id(),
                &filter,
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap()
            .items
    };

    let of_the_sale = listed(Some(title.category_id())).await;
    assert_eq!(of_the_sale.len(), 1);
    assert_eq!(
        of_the_sale[0].transaction.origin().origin_id(),
        Some(other.id())
    );
    assert!(!of_the_sale[0].customer_credit);
    let kept: Vec<_> = listed(None)
        .await
        .into_iter()
        .filter(|entry| entry.customer_credit)
        .collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(
        kept[0].transaction.origin().origin_id(),
        Some(settlement.id())
    );
    assert_eq!(
        (kept[0].category_id, kept[0].title_id),
        (None, Some(title.id()))
    );
    assert_eq!(kept[0].transaction.amount(), 41_000);
}

const WIDEN_DOWN: &str = include_str!(
    "../../../migrations/20270219100000_widen_offsets_purpose_and_transactions_origin.down.sql"
);
const MOVES_DOWN: &str =
    include_str!("../../../migrations/20270219110000_create_partner_credit_moves.down.sql");
const LIVE_MOVES: &str =
    "SELECT count(*) FROM finance.partner_credit_moves WHERE reversed_at IS NULL";

fn code<T>(result: Result<T, UseCaseError>) -> String {
    match result {
        Ok(_) => "ok".to_string(),
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code.to_string(),
        Err(UseCaseError::Conflict { code, .. }) => code.to_string(),
        Err(UseCaseError::NotFound(_)) => "not_found".to_string(),
        Err(UseCaseError::Repository(RepositoryError::Conflict(name))) => name,
        Err(error) => panic!("unexpected error: {error:?}"),
    }
}

/// A credit of 410,00 of the customer, from this payment.
async fn credited(docs: &Docs) -> (Uuid, Title, Settlement) {
    let (title, settlement) = sold(docs).await;
    reverse(docs, &settlement, true).await.unwrap();
    let credit_id = docs
        .repositories
        .settlements
        .partner_credits(docs.company_id(), title.partner_id().unwrap())
        .await
        .unwrap()[0]
        .credit
        .id;
    (credit_id, title, settlement)
}

async fn next_bill(docs: &Docs) -> Title {
    docs.title_with(TitleKind::Receivable, &docs.expense, TitleOrigin::Manual)
        .await
}

async fn use_credit(
    docs: &Docs,
    credit_id: Uuid,
    title: &Title,
    amount: i64,
) -> Result<PartnerCreditMove, UseCaseError> {
    let stored = docs
        .repositories
        .titles
        .find(docs.company_id(), title.id())
        .await?
        .unwrap();
    UseCreditUseCase::new(docs.repositories.clone())
        .handle(
            &docs.owner(),
            UseCreditRequest {
                credit_id,
                title_id: title.id(),
                version: stored.version(),
                amount,
            },
        )
        .await
}

async fn give_back(
    docs: &Docs,
    credit_id: Uuid,
    amount: i64,
    refund_document_id: Uuid,
) -> Result<PartnerCreditMove, UseCaseError> {
    ReturnCreditUseCase::new(docs.repositories.clone())
        .handle(
            &docs.owner(),
            ReturnCreditRequest {
                credit_id,
                account_id: docs.account.id(),
                amount,
                returned_on: date("2026-10-20"),
                refund_document_id,
                amount_confirmed: false,
            },
        )
        .await
}

async fn undo(docs: &Docs, entry: &PartnerCreditMove) -> Result<PartnerCreditMove, UseCaseError> {
    UndoCreditMoveUseCase::new(docs.repositories.clone())
        .handle(
            &docs.owner(),
            UndoCreditMoveRequest {
                credit_id: entry.credit_id,
                move_id: entry.id,
                reason: REASON.to_string(),
            },
        )
        .await
}

fn refund(settlement: &Settlement) -> CreateForm {
    CreateForm {
        refund: true,
        ..form(
            DocType::Comprovante,
            &[LinkTarget::Settlement(settlement.id())],
        )
    }
}

/// The id of a proof of a refund attached to this payment.
async fn proof(docs: &Docs, settlement: &Settlement, marker: &str) -> Uuid {
    let saved = docs.attach(refund(settlement), pdf(marker)).await;
    saved.view.document.id()
}

async fn unlink(docs: &Docs, document_id: Uuid) -> Result<(), UseCaseError> {
    let views = docs
        .repositories
        .documents
        .views(docs.company_id(), &[document_id], &[])
        .await?;
    let link = views[0].visible_links().next().unwrap().link.id;
    UnlinkDocumentUseCase::new(docs.documents())
        .handle(&docs.owner(), document_id, link)
        .await
        .map(|_| ())
}

async fn may_replace(docs: &Docs, document_id: Uuid) -> String {
    let permit = ReplaceDocumentUseCase::new(docs.documents())
        .authorize(&docs.owner(), document_id)
        .await;
    code(permit.map(|_| ()))
}

fn refused_field<T>(result: Result<T, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
        Err(error) => panic!("unexpected error: {error:?}"),
        Ok(_) => "ok",
    }
}

async fn balance(docs: &Docs, credit_id: Uuid) -> i64 {
    docs.repositories
        .settlements
        .partner_credit(docs.company_id(), credit_id)
        .await
        .unwrap()
        .unwrap()
        .balance()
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

/// How much grain the company may still receive, the same in the report and on the panel.
async fn capacity(docs: &Docs) -> i64 {
    let report = ReceivingCapacityUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(&docs.owner(), ReceivingCapacityRequest)
        .await
        .unwrap()
        .data;
    let mut conn = docs.pool.acquire().await.unwrap();
    let panel = find_receiving_capacity_totals(
        &mut conn,
        docs.company_id(),
        None,
        &[],
        shared_kernel::now(),
    )
    .await
    .unwrap();
    assert_eq!(panel.total, report.capacity);
    report.capacity.unwrap()
}

/// What the category of the sale received, whatever the day.
async fn received(docs: &Docs) -> i64 {
    docs.repositories
        .categories
        .report(docs.company_id(), date("2026-01-01"), today())
        .await
        .unwrap()
        .iter()
        .find(|totals| totals.category_id == docs.expense.id())
        .map_or(0, |totals| totals.done)
}

#[sqlx::test(migrations = false)]
async fn a_credit_used_counts_the_income_once_and_never_as_cash(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (credit_id, ..) = credited(&docs).await;
    let next = next_bill(&docs).await;
    let kept = cash(&docs).await;
    assert_eq!(received(&docs).await, 0);

    let entry = use_credit(&docs, credit_id, &next, 30_000).await.unwrap();

    assert_eq!(cash(&docs).await, kept);
    assert_eq!(received(&docs).await, 30_000);
    assert_eq!(balance(&docs, credit_id).await, 11_000);

    undo(&docs, &entry).await.unwrap();

    assert_eq!(cash(&docs).await, kept);
    assert_eq!(received(&docs).await, 0);
    assert_eq!(balance(&docs, credit_id).await, 41_000);
    assert_eq!(count(&docs, LIVE_MOVES).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_credit_is_returned_only_with_a_proof_no_other_return_used(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (credit_id, _, settlement) = credited(&docs).await;
    let kept = cash(&docs).await;
    assert_eq!(
        code(give_back(&docs, credit_id, 10_000, Uuid::now_v7()).await),
        "refund_proof_required"
    );

    let one = proof(&docs, &settlement, "devolucao um").await;
    let first = give_back(&docs, credit_id, 10_000, one).await.unwrap();

    assert_eq!(cash(&docs).await, kept - 10_000);
    assert_eq!(received(&docs).await, 0);
    assert_eq!(balance(&docs, credit_id).await, 31_000);
    assert_eq!(
        refused_field(give_back(&docs, credit_id, 5_000, one).await),
        "refund_document_id"
    );

    let other = proof(&docs, &settlement, "devolucao dois").await;
    assert_eq!(
        code(give_back(&docs, credit_id, 31_001, other).await),
        "customer_credit_exceeded"
    );
    give_back(&docs, credit_id, 31_000, other).await.unwrap();
    assert_eq!(cash(&docs).await, kept - 41_000);

    undo(&docs, &first).await.unwrap();

    assert_eq!(cash(&docs).await, kept - 31_000);
    assert_eq!(balance(&docs, credit_id).await, 10_000);
    assert_eq!(code(give_back(&docs, credit_id, 10_000, one).await), "ok");
}

#[sqlx::test(migrations = false)]
async fn the_report_and_the_panel_take_what_is_left_of_a_credit_off_the_capacity(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let own_money = cash(&docs).await;
    let (credit_id, sale, settlement) = credited(&docs).await;
    let next = next_bill(&docs).await;
    let expected = own_money + sale.amount();
    assert_eq!(cash(&docs).await, own_money + 41_000);
    assert_eq!(capacity(&docs).await, expected);

    let used = use_credit(&docs, credit_id, &next, 30_000).await.unwrap();
    assert_eq!(capacity(&docs).await, expected + 30_000);

    let document_id = proof(&docs, &settlement, "devolucao").await;
    give_back(&docs, credit_id, 10_000, document_id)
        .await
        .unwrap();
    assert_eq!(capacity(&docs).await, expected + 30_000);

    undo(&docs, &used).await.unwrap();
    assert_eq!(capacity(&docs).await, expected);
    for (company_id, left) in [(docs.company_id(), 31_000), (Uuid::now_v7(), 0)] {
        let credits = &docs.repositories.settlements;
        assert_eq!(
            credits.open_partner_credits(company_id).await.unwrap(),
            left
        );
    }
}

#[sqlx::test(migrations = false)]
async fn each_return_takes_only_the_proof_chosen_for_it(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (credit_id, _, settlement) = credited(&docs).await;
    let one = proof(&docs, &settlement, "devolucao um").await;
    let other = proof(&docs, &settlement, "devolucao dois").await;

    let first = give_back(&docs, credit_id, 10_000, one).await.unwrap();
    let second = give_back(&docs, credit_id, 10_000, other).await.unwrap();

    assert_eq!(first.document_ids(), [one]);
    assert_eq!(second.document_ids(), [other]);

    undo(&docs, &first).await.unwrap();
    let third = proof(&docs, &settlement, "devolucao tres").await;
    let again = give_back(&docs, credit_id, 10_000, third).await.unwrap();

    assert_eq!(again.document_ids(), [third]);
}

#[sqlx::test(migrations = false)]
async fn the_proof_of_another_payment_proves_no_return(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (credit_id, _, settlement) = credited(&docs).await;
    proof(&docs, &settlement, "devolucao").await;
    let (_, _, other) = credited(&docs).await;
    let foreign = proof(&docs, &other, "devolucao de outro").await;

    let refused = give_back(&docs, credit_id, 10_000, foreign).await;

    assert_eq!(refused_field(refused), "refund_document_id");
    assert_eq!(count(&docs, LIVE_MOVES).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_wrong_file_is_taken_off_while_no_live_return_uses_it(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (credit_id, _, settlement) = credited(&docs).await;
    let wrong = proof(&docs, &settlement, "arquivo errado").await;
    assert_eq!(may_replace(&docs, wrong).await, "ok");
    unlink(&docs, wrong).await.unwrap();
    assert_eq!(
        code(give_back(&docs, credit_id, 10_000, wrong).await),
        "refund_proof_required"
    );

    let right = proof(&docs, &settlement, "devolucao").await;
    let entry = give_back(&docs, credit_id, 10_000, right).await.unwrap();
    assert_eq!(code(unlink(&docs, right).await), "refund_proof_kept");
    assert_eq!(may_replace(&docs, right).await, "refund_proof_kept");

    undo(&docs, &entry).await.unwrap();
    assert_eq!(may_replace(&docs, right).await, "ok");
    assert_eq!(code(unlink(&docs, right).await), "ok");
}

#[sqlx::test(migrations = false)]
async fn a_proof_is_never_taken_off_and_used_at_the_same_moment(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (credit_id, _, settlement) = credited(&docs).await;
    let document_id = proof(&docs, &settlement, "devolucao").await;

    let (removed, returned) = tokio::join!(
        unlink(&docs, document_id),
        give_back(&docs, credit_id, 10_000, document_id)
    );

    assert_ne!(
        removed.is_ok(),
        returned.is_ok(),
        "{removed:?} {returned:?}"
    );
    assert_eq!(count(&docs, LIVE_MOVES).await, i64::from(returned.is_ok()));
}

#[sqlx::test(migrations = false)]
async fn only_the_payment_kept_as_a_credit_takes_a_proof_after_it_was_reversed(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, _, kept) = credited(&docs).await;
    let (_, returned) = sold(&docs).await;
    reverse(&docs, &returned, false).await.unwrap();

    let refused = docs
        .create(&docs.owner(), refund(&returned), pdf("tarde"))
        .await;
    let payment = CreateForm {
        refund: false,
        ..refund(&kept)
    };
    let of_the_payment = docs.create(&docs.owner(), payment, pdf("outro")).await;

    assert_eq!(code(refused.map(|_| ())), "settlement_reversed");
    assert_eq!(code(of_the_payment.map(|_| ())), "settlement_reversed");
    docs.attach(refund(&kept), pdf("devolucao")).await;
}

#[sqlx::test(migrations = false)]
async fn two_people_never_take_more_than_the_credit_has(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (credit_id, ..) = credited(&docs).await;
    let (one, other) = (next_bill(&docs).await, next_bill(&docs).await);

    let (first, second) = tokio::join!(
        use_credit(&docs, credit_id, &one, 30_000),
        use_credit(&docs, credit_id, &other, 30_000)
    );

    assert_ne!(first.is_ok(), second.is_ok(), "{first:?} {second:?}");
    let refused = code(first.and(second));
    assert!(
        ["finance.partner_credits", "customer_credit_exceeded"].contains(&refused.as_str()),
        "{refused}"
    );
    assert_eq!(balance(&docs, credit_id).await, 11_000);
    assert_eq!(count(&docs, LIVE_MOVES).await, 1);
}

#[sqlx::test(migrations = false)]
async fn two_returns_at_once_never_share_a_proof(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (credit_id, _, settlement) = credited(&docs).await;
    let kept = cash(&docs).await;
    let document_id = proof(&docs, &settlement, "devolucao").await;

    let (first, second) = tokio::join!(
        give_back(&docs, credit_id, 10_000, document_id),
        give_back(&docs, credit_id, 10_000, document_id)
    );

    assert_ne!(first.is_ok(), second.is_ok(), "{first:?} {second:?}");
    assert_eq!(cash(&docs).await, kept - 10_000);
    assert_eq!(count(&docs, LIVE_MOVES).await, 1);
}

#[sqlx::test(migrations = false)]
async fn of_two_people_undoing_the_same_use_one_undoes_it(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (credit_id, ..) = credited(&docs).await;
    let next = next_bill(&docs).await;
    let entry = use_credit(&docs, credit_id, &next, 10_000).await.unwrap();

    let (first, second) = tokio::join!(undo(&docs, &entry), undo(&docs, &entry));

    assert_ne!(first.is_ok(), second.is_ok(), "{first:?} {second:?}");
    assert_eq!(balance(&docs, credit_id).await, 41_000);
}

#[sqlx::test(migrations = false)]
async fn another_company_finds_no_credit(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (credit_id, _, settlement) = credited(&docs).await;
    let refund_document_id = proof(&docs, &settlement, "devolucao").await;
    let stranger = owner(Uuid::now_v7());

    let result = ReturnCreditUseCase::new(docs.repositories.clone())
        .handle(
            &stranger,
            ReturnCreditRequest {
                credit_id,
                account_id: docs.account.id(),
                amount: 1_000,
                returned_on: date("2026-10-20"),
                refund_document_id,
                amount_confirmed: false,
            },
        )
        .await;

    assert_eq!(code(result), "not_found");
    assert_eq!(count(&docs, LIVE_MOVES).await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_export_names_the_use_and_the_return(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (credit_id, _, settlement) = credited(&docs).await;
    let next = next_bill(&docs).await;
    let used = use_credit(&docs, credit_id, &next, 10_000).await.unwrap();
    let document_id = proof(&docs, &settlement, "devolucao").await;
    let returned = give_back(&docs, credit_id, 5_000, document_id)
        .await
        .unwrap();
    undo(&docs, &used).await.unwrap();

    let files = export_company(&pool, docs.company_id()).await.unwrap();

    for (path, label) in [
        ("financeiro/baixas.csv", ";Crédito do cliente usado;"),
        ("financeiro/compensacoes.csv", ";Crédito do cliente usado;"),
        ("financeiro/lancamentos.csv", ";Devolução a cliente;"),
    ] {
        let file = files.iter().find(|entry| entry.path() == path).unwrap();
        let text = String::from_utf8(file.bytes().to_vec()).unwrap();
        assert_eq!(text.matches(label).count(), 1, "{path}: {text}");
    }
    let sheet = "financeiro/movimentos_dos_creditos_de_clientes.csv";
    let file = files.iter().find(|entry| entry.path() == sheet).unwrap();
    let text = String::from_utf8(file.bytes().to_vec()).unwrap();
    let row = |id: Uuid| {
        text.lines()
            .find(|line| line.starts_with(&id.to_string()))
            .unwrap()
    };
    let paid = settlement.id();
    assert!(
        row(used.id).starts_with(&format!("{};{credit_id};{paid};Uso em uma conta;", used.id)),
        "{text}"
    );
    assert!(row(used.id).ends_with(&format!(";{REASON}")), "{text}");
    assert!(
        row(returned.id).starts_with(&format!(
            "{};{credit_id};{paid};Devolução a cliente;;",
            returned.id
        )),
        "{text}"
    );
    assert!(
        row(returned.id).contains(&format!(";{document_id};50,00;20/10/2026;")),
        "{text}"
    );
}

#[sqlx::test(migrations = false)]
async fn a_forgotten_partner_loses_the_reasons_of_what_was_undone(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (credit_id, title, _) = credited(&docs).await;
    let next = next_bill(&docs).await;
    let entry = use_credit(&docs, credit_id, &next, 10_000).await.unwrap();
    undo(&docs, &entry).await.unwrap();
    let kept = "SELECT (SELECT count(*) FROM finance.partner_credit_moves
                        WHERE reversal_reason LIKE 'Venda desfeita%')
                     + (SELECT count(*) FROM finance.offsets
                        WHERE reversal_reason LIKE 'Venda desfeita%')
                     + (SELECT count(*) FROM finance.settlements
                        WHERE offset_id IS NOT NULL AND reversal_reason LIKE 'Venda desfeita%')";
    assert_eq!(count(&docs, kept).await, 3);

    ForgetEncontroReasonsUseCase::new(docs.repositories.clone())
        .handle(
            &docs.system(),
            title.partner_id().unwrap(),
            inbox("finance.PartnerPurged"),
        )
        .await
        .unwrap();

    assert_eq!(count(&docs, kept).await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_migrations_are_taken_back_only_while_no_row_holds_a_new_value(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (credit_id, _, settlement) = credited(&docs).await;
    let next = next_bill(&docs).await;
    use_credit(&docs, credit_id, &next, 10_000).await.unwrap();

    for down in [MOVES_DOWN, WIDEN_DOWN] {
        let refused = sqlx::raw_sql(down).execute(&pool).await.unwrap_err();
        assert!(
            refused.to_string().contains("undoing would lose it"),
            "{refused}"
        );
    }
    let document_id = proof(&docs, &settlement, "devolucao").await;
    give_back(&docs, credit_id, 5_000, document_id)
        .await
        .unwrap();
    assert_eq!(count(&docs, LIVE_MOVES).await, 2);
}

#[sqlx::test(migrations = false)]
async fn the_checks_come_back_as_they_were_and_are_validated(pool: PgPool) {
    super::testing::migrate(&pool).await;
    let checks = async || -> Vec<(String, bool)> {
        sqlx::query_as(
            "SELECT pg_get_constraintdef(oid), convalidated FROM pg_constraint
             WHERE conname IN ('offsets_purpose_check', 'transactions_origin_check')
             ORDER BY conname",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let guard = async || -> String {
        sqlx::query_scalar(
            "SELECT pg_get_functiondef('finance.assert_offsets_checks_known()'::regprocedure)",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let (wide, wide_guard) = (checks().await, guard().await);
    assert!(wide.iter().all(|(_, valid)| *valid));
    assert!(wide[0].0.contains("'credit_use'") && wide[0].0.contains("'contract_advance'"));
    assert!(wide[1].0.contains("'credit_return'"));

    super::testing::revert_after(&pool, "20270218110000").await;

    let before = checks().await;
    assert!(before.iter().all(|(_, valid)| *valid));
    assert!(
        before
            .iter()
            .all(|(text, _)| !text.contains("credit_") && !text.contains("advance"))
    );
    super::testing::reapply_after(&pool, "20270218110000").await;
    assert_eq!((checks().await, guard().await), (wide, wide_guard));
}
