//! #107: what a purchase of inputs still lacks, read from PostgreSQL.
use std::sync::Arc;

use shared_kernel::idempotency::RequestKey;
use shared_kernel::{Actor, PageRequest, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::document_tests::Docs;
use super::testing::{reapply_after, revert_after};
use super::undo_hold::hold_undo;
use crate::application::repositories::traits::input_purchase_repository::InputPurchaseFilter;
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{date, inbox, owner};
use crate::application::usecases::forget_encontro_reasons::ForgetEncontroReasonsUseCase;
use crate::application::usecases::input_purchase::close_rest::{
    CloseInputRestRequest, CloseInputRestUseCase,
};
use crate::application::usecases::input_purchase::get::{
    GetInputPurchaseRequest, GetInputPurchaseResponse, GetInputPurchaseUseCase,
};
use crate::application::usecases::input_purchase::receive::{
    ReceiveInputPurchaseRequest, ReceiveInputPurchaseResponse, ReceiveInputPurchaseUseCase,
    ReceivedItemInput,
};
use crate::application::usecases::input_purchase::reject_receipt::{
    RejectInputReceiptRequest, RejectInputReceiptUseCase,
};
use crate::application::usecases::input_purchase::reopen_rest::{
    ReopenInputRestRequest, ReopenInputRestUseCase,
};
use crate::application::usecases::input_purchase::undo::{
    UndoInputPurchaseRequest, UndoInputPurchaseUseCase,
};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::undo_check::{
    UndoAccounts, UndoTargets, UndoneInputPurchase, check_undo,
};
use crate::enterprise::entities::input_delivery::{Delivered, Deliveries, InputDelivery};
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const BEFORE: &str = "20270317100000";
const DOWN: &str =
    include_str!("../../../migrations/20270318100000_create_input_receipts.down.sql");

/// A purchase of 3.000 kg for R$ 10.000,00.
async fn bought(docs: &Docs) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.input_purchases
           (id, company_id, supplier_id, purchased_on, category_id, status, created_at)
         VALUES ($1, $2, $3, $4, $5, 'registered', now())",
    )
    .bind(id)
    .bind(docs.company_id())
    .bind(docs.kit.supplier)
    .bind(date("2026-03-10"))
    .bind(docs.expense.id())
    .execute(&docs.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.input_purchase_items
           (input_purchase_id, line, product_id, quantity, cost)
         VALUES ($1, 1, $2, 3000000, 1000000)",
    )
    .bind(id)
    .bind(docs.kit.diesel.id)
    .execute(&docs.pool)
    .await
    .unwrap();
    id
}

async fn waiting(docs: &Docs) -> Uuid {
    let id = bought(docs).await;
    run(
        &docs.pool,
        "UPDATE finance.input_purchases SET awaits_delivery = true WHERE id = $1",
        id,
    )
    .await;
    id
}

async fn run(pool: &PgPool, sql: &'static str, id: Uuid) {
    sqlx::query(sql).bind(id).execute(pool).await.unwrap();
}

async fn receive(docs: &Docs, purchase: Uuid, quantity: i64, excess: i64, cost: i64) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.input_receipts
           (id, company_id, input_purchase_id, received_on, received_by, created_at)
         VALUES ($1, $2, $3, $4, $5, now())",
    )
    .bind(id)
    .bind(docs.company_id())
    .bind(purchase)
    .bind(date("2026-03-12"))
    .bind(Uuid::now_v7())
    .execute(&docs.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.input_receipt_items
           (input_receipt_id, input_purchase_id, line, quantity, excess, cost)
         VALUES ($1, $2, 1, $3, $4, $5)",
    )
    .bind(id)
    .bind(purchase)
    .bind(quantity)
    .bind(excess)
    .bind(cost)
    .execute(&docs.pool)
    .await
    .unwrap();
    id
}

async fn close(docs: &Docs, purchase: Uuid, quantity: i64, cost: i64) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.input_purchase_closings
           (id, company_id, input_purchase_id, line, quantity, cost, reason, closed_by, closed_at)
         VALUES ($1, $2, $3, 1, $4, $5, 'Acabou no fornecedor', $6, now())",
    )
    .bind(id)
    .bind(docs.company_id())
    .bind(purchase)
    .bind(quantity)
    .bind(cost)
    .bind(Uuid::now_v7())
    .execute(&docs.pool)
    .await
    .unwrap();
    id
}

async fn listed(docs: &Docs, pending_delivery: Option<bool>) -> Vec<InputPurchase> {
    let filter = InputPurchaseFilter {
        pending_delivery,
        ..InputPurchaseFilter::default()
    };
    docs.repositories
        .input_purchases
        .list(
            docs.company_id(),
            &filter,
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap()
        .items
}

async fn got(docs: &Docs, actor: &Actor, id: Uuid) -> GetInputPurchaseResponse {
    GetInputPurchaseUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(actor, GetInputPurchaseRequest { id })
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_filter_finds_what_the_delivery_says(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    bought(&docs).await;
    let awaiting = waiting(&docs).await;
    let partial = waiting(&docs).await;
    receive(&docs, partial, 1_100_000, 100_000, 333_333).await;
    let received = waiting(&docs).await;
    receive(&docs, received, 2_000_000, 0, 666_667).await;
    receive(&docs, received, 1_000_000, 0, 333_333).await;
    let settled = waiting(&docs).await;
    close(&docs, settled, 3_000_000, 1_000_000).await;
    let again = waiting(&docs).await;
    let undone = receive(&docs, again, 3_000_000, 0, 1_000_000).await;
    run(
        &pool,
        "UPDATE finance.input_receipts SET undone_at = now() WHERE id = $1",
        undone,
    )
    .await;
    let reopened = waiting(&docs).await;
    let closing = close(&docs, reopened, 3_000_000, 1_000_000).await;
    run(
        &pool,
        "UPDATE finance.input_purchase_closings
         SET reopened_at = now(), reopened_by = id, reopen_reason = 'Vai chegar' WHERE id = $1",
        closing,
    )
    .await;

    let all = listed(&docs, None).await;
    let ids: Vec<Uuid> = all.iter().map(InputPurchase::id).collect();
    let deliveries = docs
        .repositories
        .input_purchases
        .deliveries(docs.company_id(), &ids)
        .await
        .unwrap();
    let none = Deliveries::default();
    let pending: Vec<Uuid> = all
        .iter()
        .filter(|purchase| {
            let deliveries = deliveries.get(&purchase.id()).unwrap_or(&none);
            matches!(
                Delivered::of(purchase, deliveries).delivery,
                Some(InputDelivery::Awaiting | InputDelivery::Partial)
            )
        })
        .map(InputPurchase::id)
        .collect();

    assert_eq!(all.len(), 7);
    let mut expected = [awaiting, partial, again, reopened];
    expected.sort();
    let mut sorted = pending.clone();
    sorted.sort();
    assert_eq!(sorted, expected);
    let found: Vec<Uuid> = listed(&docs, Some(true))
        .await
        .iter()
        .map(InputPurchase::id)
        .collect();
    assert_eq!(found, pending);
    assert_eq!(listed(&docs, Some(false)).await.len(), 3);
}

#[sqlx::test(migrations = false)]
async fn an_undone_purchase_says_who_when_and_why_and_misses_nothing(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    let maria = Uuid::now_v7();
    docs.kit
        .members
        .set(docs.company_id(), maria, "Maria Souza");
    sqlx::query(
        "UPDATE finance.input_purchases
         SET undone_at = now(), undone_by = $2, undo_reason = 'Lançada em dobro' WHERE id = $1",
    )
    .bind(id)
    .bind(maria)
    .execute(&pool)
    .await
    .unwrap();

    let answer = got(&docs, &docs.owner(), id).await;
    let delivered = Delivered::of(&answer.data, &answer.deliveries);
    assert_eq!(delivered.delivery, None);
    assert_eq!(delivered.lines[0].missing, 0);
    let undone = answer.data.undone().unwrap();
    assert_eq!(answer.labels.member(maria), Some("Maria Souza"));
    assert_eq!(undone.by, Some(maria));
    assert_eq!(undone.reason.as_deref(), Some("Lançada em dobro"));
    assert!(listed(&docs, Some(true)).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn another_company_reads_no_receipt(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    receive(&docs, id, 1_000_000, 0, 333_333).await;
    close(&docs, id, 500_000, 166_667).await;
    let other = Uuid::now_v7();

    let theirs = docs
        .repositories
        .input_purchases
        .deliveries(other, &[id])
        .await
        .unwrap();
    assert!(theirs.is_empty());
    let answer = GetInputPurchaseUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(&owner(other), GetInputPurchaseRequest { id })
        .await;
    assert!(matches!(
        answer,
        Err(UseCaseError::NotFound("input_purchase"))
    ));
    let ours = got(&docs, &docs.owner(), id).await.deliveries;
    assert_eq!((ours.receipts.len(), ours.closings.len()), (1, 1));
}

async fn row(pool: &PgPool, id: Uuid) -> String {
    sqlx::query_scalar(
        "SELECT (to_jsonb(p) - ARRAY['awaits_delivery', 'undone_at', 'undone_by', 'undo_reason']
                 || jsonb_build_object('item', to_jsonb(i)))::text
         FROM finance.input_purchases p
         JOIN finance.input_purchase_items i ON i.input_purchase_id = p.id
         WHERE p.id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_purchase_from_before_the_migration_reads_received_with_no_value_changed(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    revert_after(&pool, BEFORE).await;
    let id = bought(&docs).await;
    let before = row(&pool, id).await;

    reapply_after(&pool, BEFORE).await;

    assert_eq!(row(&pool, id).await, before);
    let answer = got(&docs, &docs.owner(), id).await;
    let delivered = Delivered::of(&answer.data, &answer.deliveries);
    assert_eq!(delivered.delivery, Some(InputDelivery::Received));
    assert_eq!(delivered.lines[0].received, 3_000_000);
    assert_eq!(answer.data.total(), 1_000_000);
    assert_eq!(answer.data.undone(), None);
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_to_lose_a_purchase_that_waits_or_was_undone(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    assert!(refuses_to_go_back(&pool).await);

    run(
        &pool,
        "UPDATE finance.input_purchases SET awaits_delivery = false, undone_at = now()
         WHERE id = $1",
        id,
    )
    .await;
    assert!(refuses_to_go_back(&pool).await);
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_to_lose_a_receipt_or_a_closing(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = bought(&docs).await;
    let receipt = receive(&docs, id, 1_000_000, 0, 333_333).await;
    assert!(refuses_to_go_back(&pool).await);

    run(
        &pool,
        "DELETE FROM finance.input_receipts WHERE id = $1",
        receipt,
    )
    .await;
    close(&docs, id, 500_000, 166_667).await;
    assert!(refuses_to_go_back(&pool).await);
}

async fn refuses_to_go_back(pool: &PgPool) -> bool {
    sqlx::raw_sql(sqlx::AssertSqlSafe(DOWN))
        .execute(pool)
        .await
        .is_err_and(|error| error.to_string().contains("would lose them"))
}

async fn checked(docs: &Docs, id: Uuid, receipt_ids: &[Uuid], whole: bool) -> UndoAccounts {
    let targets = UndoTargets {
        input_purchase: Some(UndoneInputPurchase {
            id,
            receipt_ids: receipt_ids.to_vec(),
            whole,
            reason: Some("Nota trocada".to_string()),
        }),
        ..UndoTargets::default()
    };
    check_undo(
        &docs.repositories,
        &*docs.kit.fiscal_notes,
        &docs.owner(),
        &targets,
    )
    .await
    .unwrap()
}

async fn held(docs: &Docs, accounts: &UndoAccounts) -> Result<(), RepositoryError> {
    let mut tx = docs.pool.begin().await.unwrap();
    hold_undo(&mut tx, docs.company_id(), accounts).await?;
    tx.commit().await.unwrap();
    Ok(())
}

async fn undos_told(pool: &PgPool, action: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events WHERE payload -> 'payload' ->> 'action' = $1",
    )
    .bind(action)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_undo_of_a_purchase_keeps_who_and_why_and_takes_its_receipts(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    let first = receive(&docs, id, 1_000_000, 0, 333_333).await;
    let second = receive(&docs, id, 1_000_000, 0, 333_333).await;

    held(&docs, &checked(&docs, id, &[first, second], true).await)
        .await
        .unwrap();

    let answer = got(&docs, &docs.owner(), id).await;
    let undone = answer.data.undone().unwrap();
    assert_eq!(undone.reason.as_deref(), Some("Nota trocada"));
    assert!(undone.by.is_some());
    assert_eq!(answer.data.version(), 1);
    for receipt in &answer.deliveries.receipts {
        let with_it = receipt.undone.as_ref().unwrap();
        assert_eq!((with_it.by, &with_it.reason), (undone.by, &None));
    }
    assert_eq!(undos_told(&pool, "finance.input_purchase.undo").await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_undo_of_one_receipt_changes_no_other(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    receive(&docs, id, 1_000_000, 0, 333_333).await;
    let second = receive(&docs, id, 1_000_000, 0, 333_333).await;
    receive(&docs, id, 1_000_000, 0, 333_334).await;

    held(&docs, &checked(&docs, id, &[second], false).await)
        .await
        .unwrap();

    let answer = got(&docs, &docs.owner(), id).await;
    assert_eq!(answer.data.undone(), None);
    for receipt in &answer.deliveries.receipts {
        let reason = receipt.undone.as_ref().map(|undone| undone.reason.clone());
        let expected = (receipt.id == second).then(|| Some("Nota trocada".to_string()));
        assert_eq!(reason, expected);
    }
    let line = Delivered::of(&answer.data, &answer.deliveries).lines[0];
    assert_eq!((line.missing, line.missing_cost), (1_000_000, 333_333));
    assert_eq!(undos_told(&pool, "finance.input_receipt.undo").await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_receipt_saved_after_the_check_and_the_undo_never_both_go_through(pool: PgPool) {
    const NEW_VERSION: &str =
        "UPDATE finance.input_purchases SET version = version + 1 WHERE id = $1 AND version = 0";
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    let read = checked(&docs, id, &[], true).await;
    receive(&docs, id, 1_000_000, 0, 333_333).await;
    run(&pool, NEW_VERSION, id).await;

    let refused = held(&docs, &read).await;

    assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
    let answer = got(&docs, &docs.owner(), id).await;
    assert_eq!(answer.data.undone(), None);

    let other = waiting(&docs).await;
    held(&docs, &checked(&docs, other, &[], true).await)
        .await
        .unwrap();
    let late = sqlx::query(NEW_VERSION)
        .bind(other)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(late.rows_affected(), 0);
}

#[sqlx::test(migrations = false)]
async fn of_two_undos_of_the_same_purchase_one_goes_through(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    let receipt = receive(&docs, id, 1_000_000, 0, 333_333).await;
    let one = checked(&docs, id, &[receipt], false).await;
    let whole = checked(&docs, id, &[receipt], true).await;

    held(&docs, &one).await.unwrap();

    assert!(matches!(
        held(&docs, &whole).await,
        Err(RepositoryError::Conflict(_))
    ));
    assert_eq!(undos_told(&pool, "finance.input_purchase.undo").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_month_closed_after_the_check_refuses_the_undo_of_the_whole(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    let read = checked(&docs, id, &[], true).await;
    sqlx::query(
        "INSERT INTO finance.month_closes
           (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES (gen_random_uuid(), $1, DATE '2026-03-01', gen_random_uuid(), now(), 'manual')",
    )
    .bind(docs.company_id())
    .execute(&pool)
    .await
    .unwrap();

    assert!(matches!(
        held(&docs, &read).await,
        Err(RepositoryError::PeriodClosed { month, .. }) if month == date("2026-03-01")
    ));
}

/// Every reason of the purchase, the empty ones included.
async fn reasons(pool: &PgPool, purchase: Uuid) -> Vec<Option<String>> {
    sqlx::query_scalar(
        "SELECT v.reason FROM finance.input_purchases p
         JOIN finance.input_receipts r ON r.input_purchase_id = p.id
         JOIN finance.input_purchase_closings c ON c.input_purchase_id = p.id
         CROSS JOIN LATERAL (VALUES (1, p.undo_reason), (2, r.excess_reason), (3, r.undo_reason),
                                    (4, c.reason), (5, c.reopen_reason)) v (place, reason)
         WHERE p.id = $1 ORDER BY v.place",
    )
    .bind(purchase)
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_forgotten_supplier_loses_the_reasons_of_his_own_purchases_only(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (his, others) = (waiting(&docs).await, waiting(&docs).await);
    for id in [his, others] {
        receive(&docs, id, 1_100_000, 100_000, 333_333).await;
        close(&docs, id, 500_000, 166_667).await;
        run(
            &pool,
            "UPDATE finance.input_receipts SET excess_reason = 'Veio a mais'
             WHERE input_purchase_id = $1",
            id,
        )
        .await;
        run(
            &pool,
            "UPDATE finance.input_purchases SET undone_at = now(), undo_reason = 'Em dobro'
             WHERE id = $1",
            id,
        )
        .await;
    }
    run(
        &pool,
        "UPDATE finance.input_purchases SET supplier_id = gen_random_uuid() WHERE id = $1",
        others,
    )
    .await;
    let kept = reasons(&pool, others).await;

    ForgetEncontroReasonsUseCase::new(docs.repositories.clone())
        .handle(
            &docs.system(),
            docs.kit.supplier,
            inbox("finance.PartnerPurged"),
        )
        .await
        .unwrap();

    let gone = Some("Removido a pedido do titular".to_string());
    assert_eq!(
        reasons(&pool, his).await,
        [gone.clone(), gone.clone(), None, gone, None]
    );
    assert_eq!(reasons(&pool, others).await, kept);
}

async fn undo_by_id(docs: &Docs, id: Uuid) -> Result<GetInputPurchaseResponse, UseCaseError> {
    UndoInputPurchaseUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(
            &docs.owner(),
            UndoInputPurchaseRequest {
                id,
                version: 0,
                reason: "Pedido repetido".to_string(),
            },
        )
        .await
}

#[sqlx::test(migrations = false)]
async fn of_two_undos_of_a_purchase_nothing_came_of_one_is_refused(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;

    let (first, second) = tokio::join!(
        Box::pin(undo_by_id(&docs, id)),
        Box::pin(undo_by_id(&docs, id))
    );

    assert_ne!(first.is_ok(), second.is_ok());
    assert_eq!(undos_told(&pool, "finance.input_purchase.undo").await, 1);
    let answer = got(&docs, &docs.owner(), id).await;
    let undone = answer.data.undone().unwrap();
    assert!(undone.by.is_some());
    assert_eq!(undone.reason.as_deref(), Some("Pedido repetido"));
    assert_eq!(answer.data.version(), 1);
}

#[sqlx::test(migrations = false)]
async fn of_an_undo_and_a_payment_at_the_same_time_one_is_refused(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    let bill = docs
        .title_with(
            TitleKind::Payable,
            &docs.expense,
            TitleOrigin::InputPurchase(id),
        )
        .await;
    let settle = RegisterSettlementUseCase::new(docs.repositories.clone(), docs.kit.ports.clone());
    let owner = docs.owner();
    let payment = settle.handle(
        &owner,
        RegisterSettlementRequest {
            card_id: None,
            installments: None,
            retry: None,
            title_id: bill.id(),
            version: Some(bill.version()),
            installment_number: 1,
            account_id: docs.account.id(),
            amount: 100_000,
            interest: 0,
            discount: 0,
            settled_on: date("2026-10-12"),
        },
    );

    let (undone, paid) = tokio::join!(Box::pin(undo_by_id(&docs, id)), Box::pin(payment));

    assert_ne!(undone.is_ok(), paid.is_ok());
    let answer = got(&docs, &docs.owner(), id).await;
    assert_eq!(answer.data.is_undone(), undone.is_ok());
}

#[sqlx::test(migrations = false)]
async fn a_receipt_the_stock_refused_is_missing_again(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    let receipt = receive(&docs, id, 1_000_000, 0, 333_333).await;
    let usecase = RejectInputReceiptUseCase::new(docs.repositories.clone());

    for _ in 0..2 {
        usecase
            .handle(
                &docs.system(),
                RejectInputReceiptRequest {
                    input_purchase_id: id,
                    input_receipt_id: receipt,
                    code: "product_not_found".to_string(),
                    inbox: inbox("finance.InputReceiptRejected"),
                },
            )
            .await
            .unwrap();
    }

    let answer = got(&docs, &docs.owner(), id).await;
    let undone = answer.deliveries.receipts[0].undone.as_ref().unwrap();
    assert_eq!(undone.by, None);
    assert_eq!(
        undone.reason.as_deref(),
        Some("O estoque não pôde dar entrada neste recebimento.")
    );
    assert_eq!(answer.data.version(), 1);
    assert_eq!(
        Delivered::of(&answer.data, &answer.deliveries).delivery,
        Some(InputDelivery::Awaiting)
    );
    assert_eq!(undos_told(&pool, "finance.input_receipt.reject").await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_purge_of_the_company_leaves_no_receipt_or_closing(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    receive(&docs, id, 1_000_000, 0, 333_333).await;
    close(&docs, id, 500_000, 166_667).await;

    PurgeCompanyFinanceUseCase::new(
        Arc::new(PgCompanyDataRepository::new(pool.clone())),
        docs.repositories.unit_of_work.clone(),
        docs.kit.storage.clone(),
    )
    .handle(
        &Actor::system(None, docs.company_id()),
        PurgeCompanyFinanceRequest {
            inbox: inbox("finance.CompanyPurged"),
        },
    )
    .await
    .unwrap();

    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM finance.input_receipts)
              + (SELECT count(*) FROM finance.input_receipt_items)
              + (SELECT count(*) FROM finance.input_purchase_closings)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, 0);
}

/// 3.100 kg of the 3.000 that were bought.
async fn receive_by_id(
    docs: &Docs,
    actor: &Actor,
    id: Uuid,
    key: Option<Uuid>,
) -> Result<ReceiveInputPurchaseResponse, UseCaseError> {
    ReceiveInputPurchaseUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(
            actor,
            ReceiveInputPurchaseRequest {
                id,
                version: 0,
                received_on: date("2026-03-12"),
                excess_reason: Some("Veio a mais".to_string()),
                items: vec![ReceivedItemInput {
                    line: 1,
                    quantity: 3_100_000,
                }],
                retry: key.map(|key| RequestKey {
                    key,
                    request_hash: "same".to_string(),
                }),
            },
        )
        .await
}

const CHANGED: &str = "Esta compra mudou desde que você abriu. Atualize e tente de novo.";

fn refused_as_changed<T>(result: Result<T, UseCaseError>) -> bool {
    matches!(result, Err(UseCaseError::Conflict { message, .. }) if message == CHANGED)
}

#[sqlx::test(migrations = false)]
async fn of_two_receipts_at_the_same_time_one_is_saved_whole(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    let owner = docs.owner();

    let (first, second) = tokio::join!(
        Box::pin(receive_by_id(&docs, &owner, id, None)),
        Box::pin(receive_by_id(&docs, &owner, id, None))
    );

    assert_ne!(first.is_ok(), second.is_ok());
    assert!(refused_as_changed(first) || refused_as_changed(second));
    let answer = got(&docs, &owner, id).await;
    assert_eq!(answer.data.version(), 1);
    assert_eq!(answer.deliveries.receipts.len(), 1);
    let receipt = &answer.deliveries.receipts[0];
    assert_eq!(receipt.received_on, date("2026-03-12"));
    assert_eq!(receipt.received_by, owner.user_id().unwrap());
    assert_eq!(receipt.excess_reason.as_deref(), Some("Veio a mais"));
    let item = receipt.items[0];
    assert_eq!(
        (item.quantity, item.excess, item.cost),
        (3_100_000, 100_000, 1_000_000)
    );
    assert_eq!(undos_told(&pool, "finance.input_receipt.register").await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_same_key_twice_at_the_same_time_saves_one_receipt(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    let (owner, key) = (docs.owner(), Some(Uuid::now_v7()));

    let (first, second) = tokio::join!(
        Box::pin(receive_by_id(&docs, &owner, id, key)),
        Box::pin(receive_by_id(&docs, &owner, id, key))
    );

    assert_ne!(first.unwrap().replayed, second.unwrap().replayed);
    let answer = got(&docs, &owner, id).await;
    assert_eq!(answer.deliveries.receipts.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_receipt_and_the_undo_of_its_purchase_never_both_go_through(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let owner = docs.owner();
    let id = waiting(&docs).await;

    let (received, undone) = tokio::join!(
        Box::pin(receive_by_id(&docs, &owner, id, None)),
        Box::pin(undo_by_id(&docs, id))
    );

    assert_ne!(received.is_ok(), undone.is_ok());
    let answer = got(&docs, &owner, id).await;
    assert_eq!(answer.data.undone().is_some(), undone.is_ok());
    assert_eq!(
        answer.deliveries.receipts.len(),
        usize::from(received.is_ok())
    );

    let first_received = waiting(&docs).await;
    receive_by_id(&docs, &owner, first_received, None)
        .await
        .unwrap();
    assert!(undo_by_id(&docs, first_received).await.is_err());
    let first_undone = waiting(&docs).await;
    undo_by_id(&docs, first_undone).await.unwrap();
    assert!(refused_as_changed(
        receive_by_id(&docs, &owner, first_undone, None).await
    ));
}

async fn close_by_id(
    docs: &Docs,
    actor: &Actor,
    id: Uuid,
) -> Result<GetInputPurchaseResponse, UseCaseError> {
    CloseInputRestUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(
            actor,
            CloseInputRestRequest {
                id,
                version: 0,
                lines: vec![1],
                reason: "Não vem mais".to_string(),
            },
        )
        .await
}

#[sqlx::test(migrations = false)]
async fn of_two_closings_at_the_same_time_one_is_saved(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    let owner = docs.owner();

    let (first, second) = tokio::join!(
        Box::pin(close_by_id(&docs, &owner, id)),
        Box::pin(close_by_id(&docs, &owner, id))
    );

    assert_ne!(first.is_ok(), second.is_ok());
    assert!(refused_as_changed(first) || refused_as_changed(second));
    let answer = got(&docs, &owner, id).await;
    assert_eq!(answer.data.version(), 1);
    assert_eq!(answer.deliveries.closings.len(), 1);
    let closing = &answer.deliveries.closings[0];
    assert_eq!(
        (closing.line, closing.quantity, closing.cost),
        (1, 3_000_000, 1_000_000)
    );
    assert_eq!(closing.reason.as_deref(), Some("Não vem mais"));
    assert_eq!(closing.closed_by, owner.user_id().unwrap());
}

#[sqlx::test(migrations = false)]
async fn a_closing_and_a_receipt_of_the_same_line_never_both_go_through(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    let owner = docs.owner();

    let (closed, received) = tokio::join!(
        Box::pin(close_by_id(&docs, &owner, id)),
        Box::pin(receive_by_id(&docs, &owner, id, None))
    );

    assert_ne!(closed.is_ok(), received.is_ok());
    let deliveries = got(&docs, &owner, id).await.deliveries;
    assert_eq!(deliveries.closings.len() + deliveries.receipts.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn of_two_reopenings_at_the_same_time_one_is_saved(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let id = waiting(&docs).await;
    let owner = docs.owner();
    let closed = close_by_id(&docs, &owner, id).await.unwrap();
    let closing_id = closed.deliveries.closings[0].id;
    let reopen = ReopenInputRestUseCase::new(docs.repositories.clone(), docs.kit.ports.clone());
    let request = || ReopenInputRestRequest {
        id,
        closing_id,
        version: 1,
        reason: "Chegou".to_string(),
    };

    let (first, second) = tokio::join!(
        Box::pin(reopen.handle(&owner, request())),
        Box::pin(reopen.handle(&owner, request()))
    );

    assert_ne!(first.is_ok(), second.is_ok());
    assert!(refused_as_changed(first) || refused_as_changed(second));
    let answer = got(&docs, &owner, id).await;
    assert_eq!(answer.data.version(), 2);
    let undone = answer.deliveries.closings[0].reopened.as_ref().unwrap();
    assert_eq!(undone.by, owner.user_id());
    assert_eq!(undone.reason.as_deref(), Some("Chegou"));
}
