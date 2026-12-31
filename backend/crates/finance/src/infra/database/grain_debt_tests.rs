use shared_kernel::events::{
    ActionPerformed, BalanceChange, MovementRegistered, ORIGIN_GRAIN_DEBT,
};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Caller, DomainError, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::queries::{
    find_board_prices_in_effect, find_sale_titles_by_movement, find_shareholder_ids,
};
use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::fixtures::{Kit, inbox, moment, sacks};
use crate::application::usecases::movement::apply::{
    ApplyMovementRequest, ApplyMovementUseCase, MovementOutcome,
};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::undo_check::UndoTargets;
use crate::enterprise::value_objects::calendar::today;

fn charge(kit: &Kit, price: i64) -> MovementRegistered {
    MovementRegistered {
        origin: Some(ORIGIN_GRAIN_DEBT.to_string()),
        grain_debt_action_id: Some(Uuid::now_v7()),
        price_per_sack: Some(price),
        due_on: None,
        residue_of_ticket_id: None,
        reverses_transfer_purpose: None,
        actor_user_id: None,
        covered_quantity: None,
        movement_id: Uuid::now_v7(),
        company_id: kit.company_id,
        product_id: kit.soybean.id,
        category: "grain".to_string(),
        kind: MovementKind::Transfer,
        transfer_purpose: Some(TransferPurpose::Sale),
        counterparty_id: None,
        source_ticket_id: None,
        input_purchase_id: None,
        purchase_id: None,
        reverses_id: None,
        occurred_at: moment("2026-11-10T15:00:00Z"),
        changes: vec![
            BalanceChange {
                company_id: kit.company_id,
                product_id: kit.soybean.id,
                owner_id: None,
                harvest_id: Some(kit.harvest.id),
                delta: -sacks(10),
            },
            BalanceChange {
                company_id: kit.company_id,
                product_id: kit.soybean.id,
                owner_id: Some(kit.producer),
                harvest_id: Some(kit.harvest.id),
                delta: sacks(10),
            },
        ],
    }
}

async fn apply(
    pool: &PgPool,
    kit: &Kit,
    movement: MovementRegistered,
) -> Result<MovementOutcome, UseCaseError> {
    ApplyMovementUseCase::new(pg_repositories(pool), kit.ports.clone())
        .handle(
            &kit.system(),
            ApplyMovementRequest {
                movement,
                inbox: inbox("finance.MovementRegistered"),
            },
        )
        .await
        .map(|response| response.data)
}

#[sqlx::test(migrations = false)]
async fn a_charge_stores_its_action_and_the_title_is_found_by_its_movement(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let movement = charge(&kit, 9_000);

    apply(&pool, &kit, movement.clone()).await.unwrap();

    let (action, price): (Option<Uuid>, Option<i64>) = sqlx::query_as(
        "SELECT s.grain_debt_action_id, i.price_per_sack
         FROM finance.sales s JOIN finance.sale_items i ON i.sale_id = s.id
         WHERE s.movement_id = $1",
    )
    .bind(movement.movement_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (action, price),
        (movement.grain_debt_action_id, Some(9_000))
    );
    let titles = find_sale_titles_by_movement(
        &pool,
        kit.company_id,
        &[movement.movement_id, Uuid::now_v7()],
    )
    .await
    .unwrap();
    assert_eq!(titles.len(), 1);
    let amount: i64 = sqlx::query_scalar(
        "SELECT SUM(amount)::bigint FROM finance.installments WHERE title_id = $1",
    )
    .bind(titles[&movement.movement_id])
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(amount, 90_000);
    assert!(
        find_sale_titles_by_movement(&pool, Uuid::now_v7(), &[movement.movement_id])
            .await
            .unwrap()
            .is_empty()
    );
}

async fn title_counts(pool: &PgPool, company_id: Uuid) -> (i64, i64) {
    sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE deleted_at IS NULL)
         FROM finance.titles WHERE company_id = $1",
    )
    .bind(company_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

fn reversal_of(movement: &MovementRegistered) -> MovementRegistered {
    MovementRegistered {
        movement_id: Uuid::now_v7(),
        kind: MovementKind::Reversal,
        transfer_purpose: None,
        reverses_id: Some(movement.movement_id),
        reverses_transfer_purpose: Some(TransferPurpose::Sale),
        actor_user_id: Some(Uuid::now_v7()),
        changes: movement
            .changes
            .iter()
            .map(|change| BalanceChange {
                delta: -change.delta,
                ..change.clone()
            })
            .collect(),
        ..movement.clone()
    }
}

/// The status of the charge's sale, and whether its bill is reversed, with nothing left open.
async fn undone(pool: &PgPool, company_id: Uuid) -> (String, bool) {
    sqlx::query_as(
        "SELECT s.status,
                t.reversed_by_offset_id IS NOT NULL
                  AND (SELECT SUM(i.amount - i.settled) = 0 FROM finance.installments i
                       WHERE i.title_id = t.id)
         FROM finance.sales s
         JOIN finance.titles t ON t.origin = 'sale' AND t.origin_id = s.id
         WHERE s.company_id = $1",
    )
    .bind(company_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_charges_reversal_reverses_its_receivable_and_deletes_nothing(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let movement = charge(&kit, 9_000);
    apply(&pool, &kit, movement.clone()).await.unwrap();
    assert_eq!(title_counts(&pool, kit.company_id).await, (1, 1));
    let bill = find_sale_titles_by_movement(&pool, kit.company_id, &[movement.movement_id])
        .await
        .unwrap();
    assert_eq!(bill.len(), 1);
    let reversal = reversal_of(&movement);

    apply(&pool, &kit, reversal.clone()).await.unwrap();

    assert_eq!(
        find_sale_titles_by_movement(&pool, kit.company_id, &[movement.movement_id])
            .await
            .unwrap(),
        bill
    );
    assert_eq!(title_counts(&pool, kit.company_id).await, (1, 1));
    assert_eq!(
        undone(&pool, kit.company_id).await,
        ("canceled".to_string(), true)
    );
    let stored: (i64, String, Option<Uuid>) = sqlx::query_as(
        "SELECT amount, reason_code, created_by FROM finance.offsets
         WHERE company_id = $1 AND purpose = 'reversal'",
    )
    .bind(kit.company_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        stored,
        (90_000, "sale_canceled".to_string(), reversal.actor_user_id)
    );
}

#[sqlx::test(migrations = false)]
async fn a_charges_reversal_delivered_twice_at_once_is_applied_once(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let movement = charge(&kit, 9_000);
    apply(&pool, &kit, movement.clone()).await.unwrap();
    let reversal = reversal_of(&movement);

    let (one, other) = tokio::join!(
        apply(&pool, &kit, reversal.clone()),
        apply(&pool, &kit, reversal.clone())
    );

    assert!(one.is_ok() || other.is_ok(), "{one:?} {other:?}");
    apply(&pool, &kit, reversal).await.unwrap();
    assert_eq!(
        undone(&pool, kit.company_id).await,
        ("canceled".to_string(), true)
    );
    let reversals: i64 =
        sqlx::query_scalar("SELECT count(*) FROM finance.offsets WHERE purpose = 'reversal'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(reversals, 1);
}

/// A receipt of part of the charge's bill, on an account already stored.
async fn receipt(
    pool: &PgPool,
    kit: &Kit,
    movement: &MovementRegistered,
) -> RegisterSettlementRequest {
    let title_id = find_sale_titles_by_movement(pool, kit.company_id, &[movement.movement_id])
        .await
        .unwrap()[&movement.movement_id];
    let account = kit.account("Caixa", 0);
    let account_id = account.id();
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "test",
        account_id,
    ));
    changes.accounts.push(Stored::New(account));
    assert!(
        pg_repositories(pool)
            .unit_of_work
            .commit(changes)
            .await
            .unwrap()
    );
    RegisterSettlementRequest {
        card_id: None,
        installments: None,
        retry: None,
        title_id,
        version: None,
        installment_number: 1,
        account_id,
        amount: 1_000,
        interest: 0,
        discount: 0,
        settled_on: today(),
    }
}

async fn settle(
    pool: &PgPool,
    kit: &Kit,
    request: RegisterSettlementRequest,
) -> Result<Uuid, UseCaseError> {
    RegisterSettlementUseCase::new(pg_repositories(pool), kit.ports.clone())
        .handle(&kit.owner(), request)
        .await
        .map(|response| response.data.id())
}

/// The payment kept the charge's sale and its bill; without it, both are undone.
async fn reverse_the_last_payment(pool: &PgPool, kit: &Kit, id: Uuid) {
    assert_eq!(
        undone(pool, kit.company_id).await,
        ("reverted".to_string(), false)
    );
    RemoveSettlementUseCase::new(pg_repositories(pool), kit.ports.clone())
        .stating_correction(Some(false))
        .handle(
            &kit.owner(),
            RemoveSettlementRequest {
                id,
                reason: "Cobrança estornada.".to_string(),
            },
        )
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_charge_paid_before_its_reversal_ends_canceled_with_its_last_payment(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let movement = charge(&kit, 9_000);
    apply(&pool, &kit, movement.clone()).await.unwrap();
    let request = receipt(&pool, &kit, &movement).await;
    let payment = settle(&pool, &kit, request).await.unwrap();

    apply(&pool, &kit, reversal_of(&movement)).await.unwrap();
    reverse_the_last_payment(&pool, &kit, payment).await;

    assert_eq!(
        undone(&pool, kit.company_id).await,
        ("canceled".to_string(), true)
    );
    assert_eq!(title_counts(&pool, kit.company_id).await, (1, 1));
}

#[sqlx::test(migrations = false)]
async fn a_payment_and_a_charges_reversal_at_once_never_disagree(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let movement = charge(&kit, 9_000);
    apply(&pool, &kit, movement.clone()).await.unwrap();
    let request = receipt(&pool, &kit, &movement).await;
    let reversal = reversal_of(&movement);

    let (applied, payment) = tokio::join!(
        apply(&pool, &kit, reversal.clone()),
        settle(&pool, &kit, request)
    );
    if applied.is_err() {
        apply(&pool, &kit, reversal).await.unwrap();
    }

    match payment {
        Ok(id) => reverse_the_last_payment(&pool, &kit, id).await,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        | Err(UseCaseError::Domain(DomainError::Rule {
            code: "settlement_exceeds_installment",
            ..
        })) => {}
        Err(error) => panic!("the payment failed for another reason: {error:?}"),
    }
    assert_eq!(
        undone(&pool, kit.company_id).await,
        ("canceled".to_string(), true)
    );
    assert_eq!(title_counts(&pool, kit.company_id).await, (1, 1));
}

/// A charge's sale always has a bill, so no account in the answer means `finance` doesn't have the
/// sale yet.
#[sqlx::test(migrations = false)]
async fn the_undo_of_a_charge_answers_its_bill_only_once_it_is_applied(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let movement = charge(&kit, 9_000);
    let targets = UndoTargets {
        movement_ids: vec![movement.movement_id],
        ..UndoTargets::default()
    };

    let before = crate::check_undo(&pool, &*kit.fiscal_notes, &kit.owner(), &targets)
        .await
        .unwrap();
    apply(&pool, &kit, movement.clone()).await.unwrap();
    let after = crate::check_undo(&pool, &*kit.fiscal_notes, &kit.owner(), &targets)
        .await
        .unwrap();

    let bills = find_sale_titles_by_movement(&pool, kit.company_id, &[movement.movement_id])
        .await
        .unwrap();
    assert!(before.is_empty());
    assert_eq!(bills.len(), 1);
    assert!(bills.values().all(|bill| after.titles.contains_key(bill)));
}

#[sqlx::test(migrations = false)]
async fn the_shareholder_ids_are_the_companys_settings(pool: PgPool) {
    migrate(&pool).await;
    let (company, other) = (Uuid::now_v7(), Uuid::now_v7());
    let (first, second, foreign) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    for (company_id, partner_id) in [(company, first), (company, second), (other, foreign)] {
        sqlx::query(
            "INSERT INTO finance.settings_shareholders (company_id, partner_id) VALUES ($1, $2)",
        )
        .bind(company_id)
        .bind(partner_id)
        .execute(&pool)
        .await
        .unwrap();
    }

    let ids = find_shareholder_ids(&pool, company).await.unwrap();

    assert_eq!(ids, [first, second].into_iter().collect());
    assert!(
        find_shareholder_ids(&pool, Uuid::now_v7())
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn the_board_price_in_effect_is_the_latest_up_to_the_moment(pool: PgPool) {
    migrate(&pool).await;
    let (company, other) = (Uuid::now_v7(), Uuid::now_v7());
    let (soy, corn, without) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let mut ids = Vec::new();
    for (company_id, product_id, at, price) in [
        (company, soy, "2026-11-01T12:00:00Z", 12_000),
        (company, soy, "2026-11-09T12:00:00Z", 12_500),
        (company, soy, "2026-11-11T12:00:00Z", 13_000),
        (company, corn, "2026-10-01T12:00:00Z", 6_000),
        (other, without, "2026-10-01T12:00:00Z", 1_000),
    ] {
        let id = Uuid::now_v7();
        ids.push(id);
        sqlx::query(
            "INSERT INTO finance.board_prices (id, company_id, product_id, effective_at, price_per_sack, created_at)
             VALUES ($1, $2, $3, $4, $5, now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(product_id)
        .bind(moment(at))
        .bind(price)
        .execute(&pool)
        .await
        .unwrap();
    }

    let found = find_board_prices_in_effect(
        &pool,
        company,
        &[soy, corn, without],
        moment("2026-11-10T15:00:00Z"),
    )
    .await
    .unwrap();

    assert_eq!(found.len(), 2);
    assert_eq!(found[&soy].price_per_sack, 12_500);
    assert_eq!(found[&soy].board_price_id, ids[1]);
    assert_eq!(found[&corn].price_per_sack, 6_000);
    assert!(
        find_board_prices_in_effect(&pool, company, &[], moment("2026-11-10T15:00:00Z"))
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn the_board_price_in_effect_includes_the_exact_moment(pool: PgPool) {
    migrate(&pool).await;
    let (company, product, id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let at = moment("2026-11-10T15:00:00Z");
    sqlx::query(
        "INSERT INTO finance.board_prices (id, company_id, product_id, effective_at, price_per_sack, created_at)
         VALUES ($1, $2, $3, $4, 11000, now())",
    )
    .bind(id)
    .bind(company)
    .bind(product)
    .bind(at)
    .execute(&pool)
    .await
    .unwrap();

    let found = find_board_prices_in_effect(&pool, company, &[product], at)
        .await
        .unwrap();
    let before =
        find_board_prices_in_effect(&pool, company, &[product], moment("2026-11-10T14:59:59Z"))
            .await
            .unwrap();

    assert_eq!(found[&product].board_price_id, id);
    assert!(before.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_removed_receivable_is_not_found_by_its_movement(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let movement = charge(&kit, 9_000);
    apply(&pool, &kit, movement.clone()).await.unwrap();
    sqlx::query("UPDATE finance.titles SET deleted_at = now() WHERE company_id = $1")
        .bind(kit.company_id)
        .execute(&pool)
        .await
        .unwrap();

    let titles = find_sale_titles_by_movement(&pool, kit.company_id, &[movement.movement_id])
        .await
        .unwrap();

    assert!(titles.is_empty());
}

#[sqlx::test(migrations = false)]
async fn an_ordinary_sale_has_no_grain_debt_action(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let movement = MovementRegistered {
        origin: None,
        grain_debt_action_id: None,
        price_per_sack: None,
        ..charge(&kit, 9_000)
    };

    apply(&pool, &kit, movement.clone()).await.unwrap();

    let marked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.sales WHERE movement_id = $1 AND grain_debt_action_id IS NOT NULL",
    )
    .bind(movement.movement_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(marked, 0);
}

#[sqlx::test(migrations = false)]
async fn the_charge_marker_has_its_partial_index(pool: PgPool) {
    migrate(&pool).await;

    let definition: String = sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes WHERE schemaname = 'finance' AND indexname = 'sales_grain_debt_action_id_idx'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert!(definition.contains("WHERE (grain_debt_action_id IS NOT NULL)"));
}

const MARKER_UP: &str =
    include_str!("../../../migrations/20261216130000_add_sales_grain_debt_action_id.up.sql");
const MARKER_DOWN: &str =
    include_str!("../../../migrations/20261216130000_add_sales_grain_debt_action_id.down.sql");
const INDEX_UP: &str =
    include_str!("../../../migrations/20261216130100_add_sales_grain_debt_action_id_index.up.sql");
const INDEX_DOWN: &str = include_str!(
    "../../../migrations/20261216130100_add_sales_grain_debt_action_id_index.down.sql"
);

async fn run(pool: &PgPool, sql: &'static str) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(pool)
        .await
        .map(|_| ())
}

async fn marker_column_exists(pool: &PgPool) -> bool {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM information_schema.columns
         WHERE table_schema = 'finance' AND table_name = 'sales' AND column_name = 'grain_debt_action_id')",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_marker_migrations_revert_and_run_again_on_an_empty_table(pool: PgPool) {
    migrate(&pool).await;

    run(&pool, INDEX_DOWN).await.unwrap();
    run(&pool, MARKER_DOWN).await.unwrap();
    assert!(!marker_column_exists(&pool).await);
    run(&pool, MARKER_UP).await.unwrap();
    run(&pool, INDEX_UP).await.unwrap();
    run(&pool, MARKER_UP).await.unwrap();
    run(&pool, INDEX_UP).await.unwrap();

    assert!(marker_column_exists(&pool).await);
}

#[sqlx::test(migrations = false)]
async fn the_marker_down_refuses_while_a_charge_exists(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    apply(&pool, &kit, charge(&kit, 9_000)).await.unwrap();

    let refused = run(&pool, MARKER_DOWN).await;

    assert!(refused.is_err());
    assert!(marker_column_exists(&pool).await);
}
