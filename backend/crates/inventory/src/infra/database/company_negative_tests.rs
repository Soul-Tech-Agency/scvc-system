//! EST-10: the company's own stock below zero, in the database, in this release (which only reads
//! it) and with the next one's rule switched on.
use std::sync::Arc;

use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use sqlx::PgPool;
use uuid::Uuid;

use super::movement_repository::PgMovementRepository;
use super::product_repository::PgProductRepository;
use super::testing::{action, migrate};
use crate::application::ports::fakes::closed_months::FakeClosedMonths;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{
    MovementRecords, MovementRepository, NegativeBalance, Registration,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::fixtures::{diesel, entry, soybean, soybean_harvest};
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::entities::product::Product;
use crate::enterprise::stock_policy::company_negative;
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;
use crate::infra::database::harvest_repository::PgHarvestRepository;

const BEFORE: i64 = 20270214100100;
const SNAPSHOT: &str = "SELECT string_agg(concat_ws('|', company_id, product_id, owner_id, harvest_id, quantity, value), ',' ORDER BY product_id, owner_id NULLS FIRST) FROM inventory.stock_balances";

fn records(saved: &[Movement], _: &[NegativeBalance]) -> MovementRecords {
    MovementRecords {
        actions: saved.iter().map(|movement| action(movement.id())).collect(),
        events: Vec::new(),
    }
}

async fn stored(pool: &PgPool, products: &[&Product]) {
    let repository = PgProductRepository::new(pool.clone());
    for product in products {
        repository
            .register(product, &action(product.id()))
            .await
            .unwrap();
    }
}

fn movement(
    kind: MovementKind,
    origin: MovementOrigin,
    product: &Product,
    lines: &[(Option<Uuid>, Option<Uuid>, i64)],
) -> Movement {
    Movement::new(MovementDraft {
        company_id: product.company_id(),
        kind,
        origin,
        transfer_purpose: (kind == MovementKind::Transfer).then_some(TransferPurpose::Correction),
        reason: None,
        counterparty_id: None,
        used_in_harvest_id: None,
        occurred_at: shared_kernel::now(),
        lines: lines
            .iter()
            .map(|(owner_id, harvest_id, quantity)| {
                let cost = match (kind, *quantity > 0) {
                    (MovementKind::Transfer, true) => LineCost::FromOrigin,
                    (_, true) => LineCost::Known(0),
                    _ => LineCost::Average,
                };
                MovementLine::new(
                    product.company_id(),
                    product.id(),
                    *owner_id,
                    *harvest_id,
                    *quantity,
                    cost,
                )
            })
            .collect(),
    })
    .unwrap()
}

/// An own load leaving by the scale, sem safra.
fn load(product: &Product, quantity: i64) -> Movement {
    movement(
        MovementKind::Exit,
        MovementOrigin::Ticket(Uuid::now_v7()),
        product,
        &[(None, None, -quantity)],
    )
}

fn manual_exit(product: &Product, quantity: i64) -> Movement {
    movement(
        MovementKind::Exit,
        MovementOrigin::Manual,
        product,
        &[(None, None, -quantity)],
    )
}

async fn register(repository: &PgMovementRepository, movement: &Movement) -> Registration {
    repository
        .register(std::slice::from_ref(movement), None, &records)
        .await
        .unwrap()
}

async fn settled(repository: &PgMovementRepository, movement: &Movement) -> Movement {
    match register(repository, movement).await {
        Registration::Registered(mut saved, _) => saved.remove(0),
        other => panic!("expected the movement, got {other:?}"),
    }
}

/// The company's own balance sem safra.
async fn own(pool: &PgPool, product: &Product) -> (i64, i64) {
    sqlx::query_as(
        "SELECT quantity, value FROM inventory.stock_balances
         WHERE company_id = $1 AND product_id = $2 AND owner_id IS NULL AND harvest_id IS NULL",
    )
    .bind(product.company_id())
    .bind(product.id())
    .fetch_optional(pool)
    .await
    .unwrap()
    .unwrap_or_default()
}

/// Writes a balance as the next release would leave it.
async fn put(
    pool: &PgPool,
    (company_id, product_id): (Uuid, Uuid),
    owner_id: Option<Uuid>,
    quantity: i64,
    value: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO inventory.stock_balances
           (company_id, product_id, owner_id, harvest_id, quantity, value)
         VALUES ($1, $2, $3, NULL, $4, $5)
         ON CONFLICT (company_id, product_id, owner_id, harvest_id)
         DO UPDATE SET quantity = EXCLUDED.quantity, value = EXCLUDED.value",
    )
    .bind(company_id)
    .bind(product_id)
    .bind(owner_id)
    .bind(quantity)
    .bind(value)
    .execute(pool)
    .await
    .map(|_| ())
}

fn key(product: &Product) -> (Uuid, Uuid) {
    (product.company_id(), product.id())
}

#[sqlx::test(migrations = false)]
async fn the_database_takes_only_the_companys_grain_below_zero(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let (soybean, diesel) = (soybean(company_id), diesel(company_id));
    stored(&pool, &[&soybean, &diesel]).await;
    let joao = Some(Uuid::now_v7());

    assert!(put(&pool, key(&soybean), None, -1, 0).await.is_ok());
    assert!(put(&pool, key(&soybean), None, -1, 1).await.is_err());
    assert!(put(&pool, key(&diesel), joao, -1, 0).await.is_ok());
    assert!(put(&pool, key(&diesel), joao, -1, 1).await.is_err());
    assert!(put(&pool, key(&diesel), None, 0, 0).await.is_ok());
    let another_company = (Uuid::now_v7(), soybean.id());
    for refused in [key(&diesel), another_company] {
        let error = put(&pool, refused, None, -1, 0).await.unwrap_err();
        assert_eq!(
            error
                .as_database_error()
                .and_then(|error| error.constraint()),
            Some("stock_balances_company_negative_check")
        );
    }
    assert_eq!(own(&pool, &diesel).await, (0, 0));
}

#[sqlx::test(migrations = false)]
async fn the_migration_changes_no_row_and_goes_back_only_without_a_negative_of_the_company(
    pool: PgPool,
) {
    let migrator = sqlx::migrate!();
    migrator.run_to(BEFORE, &pool).await.unwrap();
    let grain = (Uuid::now_v7(), Uuid::now_v7());
    sqlx::query(
        "INSERT INTO inventory.products
           (id, company_id, name, normalized_name, category, subcategory, unit, created_at)
         VALUES ($2, $1, 'Milho', 'milho', 'grain', 'corn', 'kilogram', now())",
    )
    .bind(grain.0)
    .bind(grain.1)
    .execute(&pool)
    .await
    .unwrap();
    put(&pool, grain, None, 10, 0).await.unwrap();
    put(&pool, grain, Some(Uuid::now_v7()), -500, 0)
        .await
        .unwrap();
    put(&pool, (grain.0, Uuid::now_v7()), None, 10, 7)
        .await
        .unwrap();
    let snapshot = || async {
        sqlx::query_scalar::<_, String>(SNAPSHOT)
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let before = snapshot().await;
    assert!(put(&pool, grain, None, -1, 0).await.is_err());

    migrator.run(&pool).await.unwrap();

    assert_eq!(snapshot().await, before);
    put(&pool, grain, None, -1, 0).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    let refused = sqlx::raw_sql(include_str!(
        "../../../migrations/20270220100000_allow_negative_company_grain.down.sql"
    ))
    .execute(&mut *tx)
    .await;
    assert!(refused.is_err());
    tx.rollback().await.unwrap();
    let kept: i64 = sqlx::query_scalar(
        "SELECT quantity FROM inventory.stock_balances WHERE owner_id IS NULL AND quantity < 0",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kept, -1);

    put(&pool, grain, None, 10, 0).await.unwrap();
    migrator.undo(&pool, BEFORE).await.unwrap();
    assert_eq!(snapshot().await, before);
    assert!(put(&pool, grain, None, -1, 0).await.is_err());

    migrator.run(&pool).await.unwrap();
    assert_eq!(snapshot().await, before);
    put(&pool, grain, None, -1, 0).await.unwrap();
}

/// The way back from the next release: a negative it wrote is still there and this one refuses to
/// make another, but a transfer covers it.
#[sqlx::test(migrations = false)]
async fn while_it_is_off_nothing_goes_below_zero_and_a_transfer_covers_a_stored_negative(
    pool: PgPool,
) {
    migrate(&pool).await;
    let soybean = soybean(Uuid::now_v7());
    stored(&pool, &[&soybean]).await;
    let harvest = soybean_harvest(soybean.company_id());
    PgHarvestRepository::new(pool.clone())
        .register(&harvest, &action(harvest.id()))
        .await
        .unwrap();
    let repository = PgMovementRepository::with_open_months(pool.clone());
    let joao = Some(Uuid::now_v7());
    for refused in [
        load(&soybean, 1),
        manual_exit(&soybean, 1).confirming_negative_balance(true),
    ] {
        assert!(matches!(
            register(&repository, &refused).await,
            Registration::InsufficientStock(_)
        ));
    }
    put(&pool, key(&soybean), None, -900, 0).await.unwrap();
    settled(
        &repository,
        &entry(&soybean, None, Some(harvest.id()), 600, 0),
    )
    .await;
    settled(&repository, &entry(&soybean, joao, None, 300, 0)).await;

    let refused = register(&repository, &load(&soybean, 1)).await;
    assert!(matches!(refused, Registration::InsufficientStock(_)));
    assert_eq!(own(&pool, &soybean).await, (-900, 0));

    for (from, quantity, left) in [
        ((None, Some(harvest.id())), 600, -300),
        ((joao, None), 300, 0),
    ] {
        let transfer = movement(
            MovementKind::Transfer,
            MovementOrigin::Manual,
            &soybean,
            &[(from.0, from.1, -quantity), (None, None, quantity)],
        );
        settled(&repository, &transfer).await;
        assert_eq!(own(&pool, &soybean).await, (left, 0));
    }
}

#[sqlx::test(migrations = false)]
async fn switched_on_loads_at_the_same_moment_add_up_and_undoing_them_brings_the_grain_back(
    pool: PgPool,
) {
    let _next_release = company_negative::switch_on();
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let (soybean, elsewhere) = (soybean(company_id), soybean(Uuid::now_v7()));
    stored(&pool, &[&soybean, &elsewhere]).await;
    let repository = Arc::new(PgMovementRepository::with_open_months(pool.clone()));
    settled(&repository, &entry(&soybean, None, None, 250, 0)).await;
    settled(&repository, &entry(&elsewhere, None, None, 40, 0)).await;

    let tasks: Vec<_> = (0..10)
        .map(|_| {
            let (repository, load) = (repository.clone(), load(&soybean, 100));
            tokio::spawn(async move { settled(&repository, &load).await })
        })
        .collect();
    let mut loads = Vec::new();
    for task in tasks {
        loads.push(task.await.unwrap());
    }

    assert_eq!(own(&pool, &soybean).await, (-750, 0));
    assert_eq!(own(&pool, &elsewhere).await, (40, 0));
    for load in &loads {
        let reversal = Movement::reversal(load, load.occurred_at()).unwrap();
        settled(&repository, &reversal).await;
    }
    assert_eq!(own(&pool, &soybean).await, (250, 0));
}

#[sqlx::test(migrations = false)]
async fn switched_on_a_manual_exit_asks_first_and_a_closed_month_and_an_input_still_refuse(
    pool: PgPool,
) {
    let _next_release = company_negative::switch_on();
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let (soybean, diesel) = (soybean(company_id), diesel(company_id));
    stored(&pool, &[&soybean, &diesel]).await;
    let months = Arc::new(FakeClosedMonths::default());
    let repository = PgMovementRepository::new(pool.clone(), months.clone());
    let exit = manual_exit(&soybean, 5);

    let unconfirmed = register(&repository, &exit).await;
    assert!(matches!(unconfirmed, Registration::NegativeUnconfirmed(_)));
    for input in [
        load(&diesel, 5),
        manual_exit(&diesel, 5).confirming_negative_balance(true),
    ] {
        assert!(matches!(
            register(&repository, &input).await,
            Registration::InsufficientStock(_)
        ));
    }
    settled(&repository, &exit.confirming_negative_balance(true)).await;
    assert_eq!(own(&pool, &soybean).await, (-5, 0));

    let late = load(&soybean, 5);
    for (company_id, month) in late.periods() {
        months.close(company_id, month);
    }
    assert!(matches!(
        register(&repository, &late).await,
        Registration::PeriodClosed(_)
    ));
    assert_eq!(own(&pool, &soybean).await, (-5, 0));
}

/// Doubt 10: only the undoing of the ticket takes its sold residue below zero, and a new entry
/// covers it.
#[sqlx::test(migrations = false)]
async fn switched_on_a_residue_goes_below_zero_only_when_its_ticket_is_undone(pool: PgPool) {
    let _next_release = company_negative::switch_on();
    migrate(&pool).await;
    let residue = diesel(Uuid::now_v7());
    stored(&pool, &[&residue]).await;
    let repository = PgMovementRepository::with_open_months(pool.clone());
    let cleaned = settled(
        &repository,
        &movement(
            MovementKind::Entry,
            MovementOrigin::TicketResidue(Uuid::now_v7()),
            &residue,
            &[(None, None, 100)],
        ),
    )
    .await;
    settled(&repository, &manual_exit(&residue, 80)).await;
    let refused = register(&repository, &load(&residue, 21)).await;
    assert!(matches!(refused, Registration::InsufficientStock(_)));

    let undone = Movement::reversal(&cleaned, cleaned.occurred_at()).unwrap();
    settled(&repository, &undone).await;

    assert_eq!(own(&pool, &residue).await, (-80, 0));
    let refused = register(&repository, &load(&residue, 1)).await;
    assert!(matches!(refused, Registration::InsufficientStock(_)));
    settled(&repository, &entry(&residue, None, None, 80, 0)).await;
    assert_eq!(own(&pool, &residue).await, (0, 0));
}

/// A sale by transfer, a loss or a purchase, of grain sem safra.
fn typed(
    kind: MovementKind,
    transfer_purpose: Option<TransferPurpose>,
    product: &Product,
    lines: &[(Option<Uuid>, i64)],
) -> Movement {
    Movement::new(MovementDraft {
        company_id: product.company_id(),
        kind,
        origin: if transfer_purpose == Some(TransferPurpose::Purchase) {
            MovementOrigin::Purchase(Uuid::now_v7())
        } else {
            MovementOrigin::Manual
        },
        transfer_purpose,
        reason: (kind == MovementKind::Loss).then(|| "Quebra".to_string()),
        counterparty_id: None,
        used_in_harvest_id: None,
        occurred_at: shared_kernel::now(),
        lines: lines
            .iter()
            .map(|(owner_id, quantity)| {
                MovementLine::new(
                    product.company_id(),
                    product.id(),
                    *owner_id,
                    None,
                    *quantity,
                    if *quantity > 0 {
                        LineCost::FromOrigin
                    } else {
                        LineCost::Average
                    },
                )
            })
            .collect(),
    })
    .unwrap()
}

fn sale(product: &Product, buyer: Option<Uuid>, quantity: i64) -> Movement {
    typed(
        MovementKind::Transfer,
        Some(TransferPurpose::Sale),
        product,
        &[(None, -quantity), (buyer, quantity)],
    )
}

fn loss(product: &Product, quantity: i64) -> Movement {
    typed(MovementKind::Loss, None, product, &[(None, -quantity)])
}

/// A purchase of all the partner delivered, already in the company's own stock.
async fn bought(
    repository: &PgMovementRepository,
    product: &Product,
    seller: Option<Uuid>,
    quantity: i64,
) -> Movement {
    settled(repository, &entry(product, seller, None, quantity, 0)).await;
    let purchase = typed(
        MovementKind::Transfer,
        Some(TransferPurpose::Purchase),
        product,
        &[(seller, -quantity), (None, quantity)],
    );
    settled(repository, &purchase).await
}

fn undo(movement: &Movement) -> Movement {
    Movement::reversal(movement, movement.occurred_at()).unwrap()
}

/// EST-10 (user, 2026-12-30): "Não é pra recusar".
#[sqlx::test(migrations = false)]
async fn a_sale_a_loss_and_an_undone_purchase_are_refused_until_switched_on_and_then_ask_first(
    pool: PgPool,
) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let (soybean, diesel) = (soybean(company_id), diesel(company_id));
    stored(&pool, &[&soybean, &diesel]).await;
    let repository = PgMovementRepository::with_open_months(pool.clone());
    let joao = Some(Uuid::now_v7());
    let purchase = bought(&repository, &soybean, joao, 100).await;
    settled(&repository, &manual_exit(&soybean, 80)).await;
    let takes = || {
        [
            sale(&soybean, joao, 25),
            loss(&soybean, 30),
            undo(&purchase),
        ]
    };

    for refused in takes() {
        assert!(matches!(
            register(&repository, &refused.confirming_negative_balance(true)).await,
            Registration::InsufficientStock(_)
        ));
    }
    let _next_release = company_negative::switch_on();
    for unconfirmed in takes() {
        assert!(matches!(
            register(&repository, &unconfirmed).await,
            Registration::NegativeUnconfirmed(_)
        ));
    }
    for input in [sale(&diesel, joao, 1), loss(&diesel, 1)] {
        assert!(matches!(
            register(&repository, &input.confirming_negative_balance(true)).await,
            Registration::InsufficientStock(_)
        ));
    }
    assert_eq!(own(&pool, &soybean).await, (20, 0));

    let mut done = Vec::new();
    for (taken, left) in takes().into_iter().zip([-5, -35, -135]) {
        done.push(settled(&repository, &taken.confirming_negative_balance(true)).await);
        assert_eq!(own(&pool, &soybean).await, (left, 0));
    }

    for (movement, left) in done[..2].iter().zip([-110, -80]) {
        settled(&repository, &undo(movement)).await;
        assert_eq!(own(&pool, &soybean).await, (left, 0));
    }
    assert!(Movement::reversal(&done[2], done[2].occurred_at()).is_err());
    settled(&repository, &entry(&soybean, None, None, 80, 0)).await;
    assert_eq!(own(&pool, &soybean).await, (0, 0));
}

#[sqlx::test(migrations = false)]
async fn switched_on_two_people_selling_or_undoing_the_same_purchase_at_once_never_lose_a_kilo(
    pool: PgPool,
) {
    let _next_release = company_negative::switch_on();
    migrate(&pool).await;
    let (soybean, elsewhere) = (soybean(Uuid::now_v7()), soybean(Uuid::now_v7()));
    stored(&pool, &[&soybean, &elsewhere]).await;
    let repository = PgMovementRepository::with_open_months(pool.clone());
    let joao = Some(Uuid::now_v7());
    let purchase = bought(&repository, &soybean, joao, 150).await;
    settled(&repository, &entry(&elsewhere, None, None, 40, 0)).await;

    let (one, other) = (sale(&soybean, joao, 100), sale(&soybean, joao, 100));
    let (one, other) = tokio::join!(register(&repository, &one), register(&repository, &other));
    let saved = |answers: &[Registration]| {
        answers
            .iter()
            .filter(|answer| matches!(answer, Registration::Registered(..)))
            .count()
    };
    assert_eq!(saved(&[one, other]), 1);
    assert_eq!(own(&pool, &soybean).await, (50, 0));

    let confirmed = || loss(&soybean, 40).confirming_negative_balance(true);
    let (one, other) = (confirmed(), confirmed());
    let (one, other) = tokio::join!(register(&repository, &one), register(&repository, &other));
    assert_eq!(saved(&[one, other]), 2);
    assert_eq!(own(&pool, &soybean).await, (-30, 0));

    let undone = || [undo(&purchase).confirming_negative_balance(true)];
    let (one, other) = (undone(), undone());
    let (one, other) = tokio::join!(
        repository.register(&one, None, &records),
        repository.register(&other, None, &records)
    );
    assert_eq!(usize::from(one.is_ok()) + usize::from(other.is_ok()), 1);
    assert_eq!(own(&pool, &soybean).await, (-180, 0));
    assert_eq!(own(&pool, &elsewhere).await, (40, 0));
}

#[sqlx::test(migrations = false)]
async fn switched_on_a_closed_month_still_refuses_the_three_even_confirmed(pool: PgPool) {
    let _next_release = company_negative::switch_on();
    migrate(&pool).await;
    let soybean = soybean(Uuid::now_v7());
    stored(&pool, &[&soybean]).await;
    let months = Arc::new(FakeClosedMonths::default());
    let repository = PgMovementRepository::new(pool.clone(), months.clone());
    let joao = Some(Uuid::now_v7());
    let purchase = bought(&repository, &soybean, joao, 100).await;
    settled(&repository, &manual_exit(&soybean, 80)).await;
    let taken = [
        sale(&soybean, joao, 25),
        loss(&soybean, 30),
        undo(&purchase),
    ];
    for (company_id, month) in taken.iter().flat_map(Movement::periods) {
        months.close(company_id, month);
    }

    for refused in taken {
        assert!(matches!(
            register(&repository, &refused.confirming_negative_balance(true)).await,
            Registration::PeriodClosed(_)
        ));
    }
    assert_eq!(own(&pool, &soybean).await, (20, 0));
}
