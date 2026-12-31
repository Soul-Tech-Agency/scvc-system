//! The rows the next version writes of the company's grain that left without a buyer, against
//! Postgres.
use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, BalanceChange, MovementRegistered};
use shared_kernel::value_objects::MovementKind;
use sqlx::PgPool;
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::document_tests::Docs;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{inbox, moment};
use crate::application::usecases::forget_encontro_reasons::ForgetEncontroReasonsUseCase;
use crate::application::usecases::movement::apply::{
    ApplyMovementRequest, ApplyMovementUseCase, MovementOutcome,
};
use crate::application::usecases::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};
use crate::enterprise::entities::offset::FORGOTTEN_REASON;
use crate::enterprise::entities::sale::Sale;

const WHY: &str = "Festa da comunidade";

/// The row of an exit whose sale the next version canceled: waiting for why the grain left, or
/// with it and who received it.
async fn left(docs: &Docs, company_id: Uuid, movement_id: Uuid, recipient_id: Option<Uuid>) {
    let answered = recipient_id.map(|_| ("donation", WHY, shared_kernel::now()));
    sqlx::query(
        "INSERT INTO finance.company_withdrawals
           (id, company_id, movement_id, product_id, quantity, withdrawn_on, occurred_at, status,
            purpose, reason, recipient_id, answered_at, created_at)
         VALUES ($1, $2, $3, $4, 600000, DATE '2026-03-10', now(), $5, $6, $7, $8, $9, now())",
    )
    .bind(Uuid::now_v7())
    .bind(company_id)
    .bind(movement_id)
    .bind(docs.kit.soybean.id)
    .bind(answered.map_or("waiting", |_| "answered"))
    .bind(answered.map(|(purpose, _, _)| purpose))
    .bind(answered.map(|(_, reason, _)| reason))
    .bind(recipient_id)
    .bind(answered.map(|(_, _, at)| at))
    .execute(&docs.pool)
    .await
    .unwrap();
}

/// Its status, its reason and its version.
async fn row_of(docs: &Docs, movement_id: Uuid) -> (String, Option<String>, i64) {
    sqlx::query_as(
        "SELECT status, reason, version FROM finance.company_withdrawals WHERE movement_id = $1",
    )
    .bind(movement_id)
    .fetch_one(&docs.pool)
    .await
    .unwrap()
}

fn row(status: &str, reason: Option<&str>, version: i64) -> (String, Option<String>, i64) {
    (status.to_string(), reason.map(str::to_string), version)
}

async fn canceled_exit(docs: &Docs) -> Sale {
    let sale = docs.kit.sale_without_buyer(10, "2026-03-10T15:00:00Z");
    let mut changes = Changes::audited(ActionPerformed::new(
        &docs.system(),
        "finance.test",
        "test",
        docs.company_id(),
    ));
    changes.sales.push(Stored::New(sale.clone()));
    let unit_of_work = &docs.repositories.unit_of_work;
    assert!(unit_of_work.commit(changes).await.unwrap());
    CancelSaleUseCase::new(docs.repositories.clone())
        .handle(&docs.owner(), CancelSaleRequest { id: sale.id() })
        .await
        .unwrap()
        .data
}

async fn undo(docs: &Docs, sale: &Sale) -> MovementOutcome {
    let kit = &docs.kit;
    let movement = MovementRegistered {
        movement_id: Uuid::now_v7(),
        company_id: kit.company_id,
        product_id: kit.soybean.id,
        category: "grain".to_string(),
        kind: MovementKind::Reversal,
        transfer_purpose: None,
        counterparty_id: None,
        source_ticket_id: None,
        input_purchase_id: None,
        purchase_id: None,
        reverses_id: Some(sale.movement_id()),
        occurred_at: moment("2026-03-11T15:00:00Z"),
        changes: vec![BalanceChange {
            company_id: kit.company_id,
            product_id: kit.soybean.id,
            owner_id: None,
            harvest_id: Some(kit.harvest.id),
            delta: sale.quantity(),
        }],
        origin: None,
        grain_debt_action_id: None,
        price_per_sack: None,
        due_on: None,
        residue_of_ticket_id: None,
        reverses_transfer_purpose: None,
        actor_user_id: None,
    };
    ApplyMovementUseCase::new(docs.repositories.clone(), kit.ports.clone())
        .handle(
            &docs.system(),
            ApplyMovementRequest {
                movement,
                inbox: inbox("finance.MovementRegistered"),
            },
        )
        .await
        .unwrap()
        .data
}

#[sqlx::test(migrations = false)]
async fn undoing_an_exit_ends_the_row_of_its_grain_once_and_no_other(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    for (recipient_id, status, reason) in [
        (None, "waiting", None),
        (Some(docs.kit.producer), "answered", Some(WHY)),
    ] {
        let exit = canceled_exit(&docs).await;
        let another = canceled_exit(&docs).await;
        for sale in [&exit, &another] {
            left(&docs, docs.company_id(), sale.movement_id(), recipient_id).await;
        }

        for _ in 0..2 {
            assert_eq!(undo(&docs, &exit).await, MovementOutcome::Ignored);
        }

        let kept = row_of(&docs, another.movement_id()).await;
        assert_eq!(kept, row(status, reason, 0));
        let ended = row_of(&docs, exit.movement_id()).await;
        assert_eq!(ended, row("undone", reason, 1));
    }
    let told: Vec<String> = sqlx::query_scalar(
        "SELECT payload->'payload'->'before'->>'status' FROM outbox.events
         WHERE payload->'payload'->>'action' = 'finance.company_withdrawal.apply_movement'
           AND payload->'payload'->'after'->>'status' = 'undone'
         ORDER BY 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(told, ["answered", "waiting"]);
}

#[sqlx::test(migrations = false)]
async fn the_row_of_an_exit_that_became_a_sale_is_left_to_the_sale(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let exit = canceled_exit(&docs).await;
    left(&docs, docs.company_id(), exit.movement_id(), None).await;
    sqlx::query("UPDATE finance.company_withdrawals SET status = 'sold'")
        .execute(&pool)
        .await
        .unwrap();

    undo(&docs, &exit).await;

    let kept = row_of(&docs, exit.movement_id()).await;
    assert_eq!(kept, row("sold", None, 0));
}

#[sqlx::test(migrations = false)]
async fn a_forgotten_partner_loses_the_reason_of_the_grain_he_received_only(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (his, anothers) = (Uuid::now_v7(), Uuid::now_v7());
    left(&docs, docs.company_id(), his, Some(docs.kit.producer)).await;
    left(&docs, docs.company_id(), anothers, Some(docs.kit.buyer)).await;

    ForgetEncontroReasonsUseCase::new(docs.repositories.clone())
        .handle(
            &docs.system(),
            docs.kit.producer,
            inbox("finance.PartnerPurged"),
        )
        .await
        .unwrap();

    let forgotten = row("answered", Some(FORGOTTEN_REASON), 1);
    assert_eq!(row_of(&docs, his).await, forgotten);
    let kept = row("answered", Some(WHY), 0);
    assert_eq!(row_of(&docs, anothers).await, kept);
}

#[sqlx::test(migrations = false)]
async fn the_companys_purge_takes_its_rows_and_no_other(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let anothers = Uuid::now_v7();
    left(&docs, docs.company_id(), Uuid::now_v7(), None).await;
    left(&docs, Uuid::now_v7(), anothers, None).await;

    PurgeCompanyFinanceUseCase::new(
        Arc::new(PgCompanyDataRepository::new(pool.clone())),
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

    let kept: Vec<Uuid> = sqlx::query_scalar("SELECT movement_id FROM finance.company_withdrawals")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(kept, [anothers]);
}
