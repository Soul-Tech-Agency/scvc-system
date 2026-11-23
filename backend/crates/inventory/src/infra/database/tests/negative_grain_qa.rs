use std::sync::Arc;
use std::time::Duration;

use chrono::{NaiveDate, TimeZone, Utc};
use shared_kernel::events::{
    InboxEntry, PurchaseRegistered, TicketStockRequested, TicketStockReversalRequested,
};
use shared_kernel::value_objects::{MovementKind, TicketStockKind, TransferPurpose};
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    balance, boxed, done, outbox_types, refusal, registered, saved_harvest, saved_product, single,
};
use crate::application::ports::fakes::FakeDirectory;
use crate::application::repositories::{
    MovementRepository, Outcome, Refusal, StockBalanceFilter, StockBalanceRepository, WriteExtra,
    fixed_events,
};
use crate::application::usecases::movement::post_ticket_stock::{
    PostTicketStockRequest, PostTicketStockUseCase,
};
use crate::application::usecases::movement::register_purchase_transfer::{
    RegisterPurchaseTransferRequest, RegisterPurchaseTransferUseCase,
};
use crate::application::usecases::movement::reverse::{
    ReverseMovementRequest, ReverseMovementUseCase,
};
use crate::application::usecases::movement::reverse_ticket_stock::{
    ReverseTicketStockRequest, ReverseTicketStockUseCase,
};
use crate::application::usecases::support::owner;
use crate::enterprise::entities::harvest::tests::date;
use crate::enterprise::entities::product::tests::{diesel, soybean, soybean_seed};
use crate::enterprise::entities::{Harvest, Movement, MovementDraft, MovementLine};
use crate::enterprise::value_objects::{Crop, MovementOrigin};
use crate::infra::database::{
    PgHarvestRepository, PgMovementRepository, PgProductRepository, PgStockBalanceRepository,
};

fn inbox(subscriber: &'static str) -> InboxEntry {
    InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber,
    }
}

fn harvest(company_id: Uuid, name: &str, from: &str, to: &str) -> Harvest {
    Harvest::new(company_id, name, Crop::Soybean, date(from), date(to)).unwrap()
}

fn post_usecase(pool: &PgPool, directory: Arc<FakeDirectory>) -> PostTicketStockUseCase {
    PostTicketStockUseCase::new(
        Arc::new(PgMovementRepository::new(pool.clone())),
        Arc::new(PgProductRepository::new(pool.clone())),
        Arc::new(PgHarvestRepository::new(pool.clone())),
        directory,
    )
}

fn ticket(
    company_id: Uuid,
    product_id: Uuid,
    owner_id: Uuid,
    kind: TicketStockKind,
    quantity: i64,
    on: &str,
) -> TicketStockRequested {
    let day: NaiveDate = date(on);
    TicketStockRequested {
        ticket_id: Uuid::now_v7(),
        company_id,
        kind,
        product_id,
        owner_id: Some(owner_id),
        counterparty_id: None,
        harvest_id: None,
        quantity_grams: quantity,
        occurred_at: Utc.from_utc_datetime(&day.and_hms_opt(15, 0, 0).unwrap()),
    }
}

async fn post(
    pool: &PgPool,
    directory: &Arc<FakeDirectory>,
    event: TicketStockRequested,
) -> Option<Movement> {
    let company_id = event.company_id;
    post_usecase(pool, directory.clone())
        .handle(
            &Actor::system(None, company_id),
            PostTicketStockRequest {
                event,
                inbox: inbox("inventory.TicketStockRequested"),
            },
        )
        .await
        .unwrap()
        .data
}

fn transfer(purpose: TransferPurpose, origin: MovementLine, destination: MovementLine) -> Movement {
    Movement::new(
        MovementDraft {
            company_id: origin.company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Manual,
            transfer_purpose: Some(purpose),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now() - chrono::Duration::minutes(1),
            grain: false,
            lines: vec![origin, destination],
        },
        Utc::now(),
    )
    .unwrap()
}

async fn write(
    pool: PgPool,
    movement: Movement,
) -> Result<Outcome<Vec<Movement>>, shared_kernel::RepositoryError> {
    PgMovementRepository::new(pool)
        .register(
            vec![movement.clone()],
            boxed(movement.id()),
            fixed_events(vec![]),
            WriteExtra::default(),
        )
        .await
}

async fn row_count(pool: &PgPool, company_id: Uuid, product_id: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM inventory.stock_balances WHERE company_id = $1 AND product_id = $2",
    )
    .bind(company_id)
    .bind(product_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn concurrent_grain_exits_and_purchases_never_let_a_purchase_overdraw_the_producer(
    pool: PgPool,
) {
    let company_id = Uuid::now_v7();
    let producer = Uuid::now_v7();
    let directory = FakeDirectory::new();
    directory.add_partner(company_id, producer);
    let grain = saved_product(&pool, soybean(company_id)).await;
    let crop = saved_harvest(
        &pool,
        harvest(company_id, "Soja 2025/26", "2025-09-01", "2026-04-30"),
    )
    .await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            grain.id(),
            Some(producer),
            Some(crop.id()),
            100,
            0,
        ),
    )
    .await;
    let mut tasks = Vec::new();
    for _ in 0..4 {
        let usecase = RegisterPurchaseTransferUseCase::new(
            Arc::new(PgMovementRepository::new(pool.clone())),
            Arc::new(PgProductRepository::new(pool.clone())),
            Arc::new(PgHarvestRepository::new(pool.clone())),
            directory.clone(),
        );
        let event = PurchaseRegistered {
            purchase_id: Uuid::now_v7(),
            company_id,
            producer_id: producer,
            product_id: grain.id(),
            harvest_id: Some(crop.id()),
            quantity: 40,
            occurred_at: Utc.with_ymd_and_hms(2026, 1, 10, 3, 0, 0).unwrap(),
        };
        tasks.push(tokio::spawn(async move {
            usecase
                .handle(
                    &Actor::system(None, company_id),
                    RegisterPurchaseTransferRequest {
                        event,
                        inbox: inbox("inventory.PurchaseRegistered"),
                    },
                )
                .await
                .unwrap()
                .data
                .is_some()
        }));
        let exit = single(
            MovementKind::Exit,
            company_id,
            grain.id(),
            Some(producer),
            Some(crop.id()),
            -30,
            0,
        );
        let pool = pool.clone();
        tasks.push(tokio::spawn(async move {
            done(write(pool, exit).await);
            false
        }));
    }

    let mut purchases = 0;
    for task in tasks {
        if task.await.unwrap() {
            purchases += 1;
        }
    }

    assert!(purchases <= 2);
    assert_eq!(
        balance(
            &pool,
            company_id,
            grain.id(),
            Some(producer),
            Some(crop.id())
        )
        .await,
        Some((100 - 40 * purchases - 120, 0))
    );
    let own = balance(&pool, company_id, grain.id(), None, Some(crop.id())).await;
    assert_eq!(own.map(|b| b.0).unwrap_or(0), 40 * purchases);
    let rejected = outbox_types(&pool)
        .await
        .iter()
        .filter(|t| *t == "PurchaseRejected")
        .count() as i64;
    assert_eq!(rejected, 4 - purchases);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn opposite_grain_transfers_tickets_and_exits_going_negative_do_not_deadlock(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let producer = Uuid::now_v7();
    let directory = FakeDirectory::new();
    directory.add_partner(company_id, producer);
    let grain = saved_product(&pool, soybean(company_id)).await;
    let crop = saved_harvest(
        &pool,
        harvest(company_id, "Soja 2025/26", "2025-09-01", "2026-04-30"),
    )
    .await;
    let mut tasks = Vec::new();
    for n in 0..12_i64 {
        let (from, to) = if n % 2 == 0 {
            (None, Some(crop.id()))
        } else {
            (Some(crop.id()), None)
        };
        let movement = transfer(
            TransferPurpose::Correction,
            MovementLine::new(1, company_id, grain.id(), Some(producer), from, -5, 0),
            MovementLine::new(2, company_id, grain.id(), Some(producer), to, 5, 0),
        );
        let task_pool = pool.clone();
        tasks.push(tokio::spawn(async move {
            done(write(task_pool, movement).await);
        }));
        let event = ticket(
            company_id,
            grain.id(),
            producer,
            TicketStockKind::Exit,
            3,
            "2026-02-01",
        );
        let task_pool = pool.clone();
        let task_directory = directory.clone();
        tasks.push(tokio::spawn(async move {
            assert!(post(&task_pool, &task_directory, event).await.is_some());
        }));
        let exit = single(
            MovementKind::Exit,
            company_id,
            grain.id(),
            Some(producer),
            if n % 3 == 0 { None } else { Some(crop.id()) },
            -2,
            0,
        );
        let task_pool = pool.clone();
        tasks.push(tokio::spawn(async move {
            done(write(task_pool, exit).await);
        }));
    }

    tokio::time::timeout(Duration::from_secs(60), async {
        for task in tasks {
            task.await.unwrap();
        }
    })
    .await
    .unwrap();

    let total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(quantity), 0)::BIGINT FROM inventory.stock_balances WHERE company_id = $1",
    )
    .bind(company_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(total, -12 * (3 + 2));
    assert!(
        !outbox_types(&pool)
            .await
            .contains(&"TicketStockRejected".to_string())
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn an_uncovered_outbound_ticket_takes_the_latest_started_harvest_on_or_before_its_date(
    pool: PgPool,
) {
    let company_id = Uuid::now_v7();
    let producer = Uuid::now_v7();
    let directory = FakeDirectory::new();
    directory.add_partner(company_id, producer);
    let grain = saved_product(&pool, soybean(company_id)).await;
    let h24 = saved_harvest(
        &pool,
        harvest(company_id, "Soja 2024/25", "2024-09-01", "2025-04-30"),
    )
    .await;
    let h25 = saved_harvest(
        &pool,
        harvest(company_id, "Soja 2025/26", "2025-09-01", "2026-04-30"),
    )
    .await;
    let h26 = saved_harvest(
        &pool,
        harvest(company_id, "Soja 2026/27", "2026-09-01", "2027-04-30"),
    )
    .await;
    for (harvest_id, quantity) in [(None, 50), (Some(h24.id()), 500), (Some(h25.id()), 100)] {
        registered(
            &pool,
            single(
                MovementKind::Entry,
                company_id,
                grain.id(),
                Some(producer),
                harvest_id,
                quantity,
                0,
            ),
        )
        .await;
    }
    let exit = |quantity, on| {
        ticket(
            company_id,
            grain.id(),
            producer,
            TicketStockKind::Exit,
            quantity,
            on,
        )
    };

    let covered_by_older = post(&pool, &directory, exit(300, "2026-02-01"))
        .await
        .unwrap();
    let uncovered = post(&pool, &directory, exit(900, "2026-02-01"))
        .await
        .unwrap();
    let in_the_next_crop = post(&pool, &directory, exit(250, "2026-10-01"))
        .await
        .unwrap();
    let in_the_first_crop = post(&pool, &directory, exit(700, "2024-12-01"))
        .await
        .unwrap();
    let before_every_harvest = post(&pool, &directory, exit(80, "2024-06-01"))
        .await
        .unwrap();

    assert_eq!(covered_by_older.lines()[0].harvest_id, Some(h24.id()));
    assert_eq!(uncovered.lines()[0].harvest_id, Some(h25.id()));
    assert_eq!(uncovered.lines().len(), 1);
    assert_eq!(in_the_next_crop.lines()[0].harvest_id, Some(h26.id()));
    assert_eq!(in_the_first_crop.lines()[0].harvest_id, Some(h24.id()));
    assert_eq!(before_every_harvest.lines()[0].harvest_id, None);
    let at = |h: Option<Uuid>| balance(&pool, company_id, grain.id(), Some(producer), h);
    assert_eq!(at(Some(h24.id())).await, Some((500 - 300 - 700, 0)));
    assert_eq!(at(Some(h25.id())).await, Some((100 - 900, 0)));
    assert_eq!(at(Some(h26.id())).await, Some((-250, 0)));
    assert_eq!(at(None).await, Some((50 - 80, 0)));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_removed_harvest_is_not_a_candidate_for_the_negative_fallback(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let producer = Uuid::now_v7();
    let directory = FakeDirectory::new();
    directory.add_partner(company_id, producer);
    let grain = saved_product(&pool, soybean(company_id)).await;
    let old = saved_harvest(
        &pool,
        harvest(company_id, "Soja 2024/25", "2024-09-01", "2025-04-30"),
    )
    .await;
    let removed = saved_harvest(
        &pool,
        harvest(company_id, "Soja 2025/26", "2025-09-01", "2026-04-30"),
    )
    .await;
    sqlx::query("UPDATE inventory.harvests SET deleted_at = now() WHERE id = $1")
        .bind(removed.id())
        .execute(&pool)
        .await
        .unwrap();

    let movement = post(
        &pool,
        &directory,
        ticket(
            company_id,
            grain.id(),
            producer,
            TicketStockKind::Exit,
            10,
            "2026-02-01",
        ),
    )
    .await
    .unwrap();

    assert_eq!(movement.lines()[0].harvest_id, Some(old.id()));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_own_stock_and_a_partner_go_negative_in_separate_single_rows(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let partner = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    for _ in 0..2 {
        registered(
            &pool,
            single(
                MovementKind::Exit,
                company_id,
                grain.id(),
                None,
                None,
                -4,
                0,
            ),
        )
        .await;
    }
    registered(
        &pool,
        single(
            MovementKind::Loss,
            company_id,
            grain.id(),
            Some(partner),
            None,
            -7,
            0,
        ),
    )
    .await;

    assert_eq!(
        balance(&pool, company_id, grain.id(), None, None).await,
        Some((-8, 0))
    );
    assert_eq!(
        balance(&pool, company_id, grain.id(), Some(partner), None).await,
        Some((-7, 0))
    );
    assert_eq!(row_count(&pool, company_id, grain.id()).await, 2);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_negative_grain_balance_recovers_with_an_entry_and_keeps_value_zero(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let partner = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Exit,
            company_id,
            grain.id(),
            Some(partner),
            None,
            -6_000,
            0,
        ),
    )
    .await;

    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            grain.id(),
            Some(partner),
            None,
            18_000,
            0,
        ),
    )
    .await;

    assert_eq!(
        balance(&pool, company_id, grain.id(), Some(partner), None).await,
        Some((12_000, 0))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn an_item_decrease_without_enough_or_without_a_row_is_refused_and_writes_nothing(
    pool: PgPool,
) {
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let seed = saved_product(&pool, soybean_seed(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            None,
            None,
            5,
            50,
        ),
    )
    .await;

    let beyond = write(
        pool.clone(),
        single(MovementKind::Exit, company_id, fuel.id(), None, None, -6, 0),
    )
    .await;
    let without_row = write(
        pool.clone(),
        single(MovementKind::Exit, company_id, seed.id(), None, None, -1, 0),
    )
    .await;

    assert_eq!(refusal(beyond), Some(Refusal::InsufficientStock));
    assert_eq!(refusal(without_row), Some(Refusal::InsufficientStock));
    assert_eq!(
        balance(&pool, company_id, fuel.id(), None, None).await,
        Some((5, 50))
    );
    assert_eq!(row_count(&pool, company_id, seed.id()).await, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn concurrent_item_exits_never_take_the_balance_below_zero(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let seed = saved_product(&pool, soybean_seed(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            seed.id(),
            None,
            None,
            10,
            100,
        ),
    )
    .await;
    let tasks: Vec<_> = (0..6)
        .map(|_| {
            let pool = pool.clone();
            let exit = single(MovementKind::Exit, company_id, seed.id(), None, None, -3, 0);
            tokio::spawn(async move { refusal(write(pool, exit).await).is_none() })
        })
        .collect();

    let mut written = 0;
    for task in tasks {
        if task.await.unwrap() {
            written += 1;
        }
    }

    assert_eq!(written, 3);
    assert_eq!(
        balance(&pool, company_id, seed.id(), None, None)
            .await
            .map(|b| b.0),
        Some(1)
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn reversing_a_consumed_inbound_grain_ticket_goes_negative_and_an_item_one_is_refused(
    pool: PgPool,
) {
    let company_id = Uuid::now_v7();
    let producer = Uuid::now_v7();
    let directory = FakeDirectory::new();
    directory.add_partner(company_id, producer);
    let grain = saved_product(&pool, soybean(company_id)).await;
    let seed = saved_product(&pool, soybean_seed(company_id)).await;
    let reverse = ReverseTicketStockUseCase::new(
        Arc::new(PgMovementRepository::new(pool.clone())),
        Arc::new(PgProductRepository::new(pool.clone())),
        directory.clone(),
    );
    let mut results = Vec::new();
    for product in [grain.id(), seed.id()] {
        let entry_event = ticket(
            company_id,
            product,
            producer,
            TicketStockKind::Entry,
            1_000,
            "2026-01-10",
        );
        let ticket_id = entry_event.ticket_id;
        let entry = post(&pool, &directory, entry_event).await.unwrap();
        registered(
            &pool,
            single(
                MovementKind::Exit,
                company_id,
                product,
                Some(producer),
                None,
                -600,
                0,
            ),
        )
        .await;
        let reversal = reverse
            .handle(
                &Actor::system(None, company_id),
                ReverseTicketStockRequest {
                    event: TicketStockReversalRequested {
                        ticket_id,
                        company_id,
                        movement_id: entry.id(),
                    },
                    inbox: inbox("inventory.TicketStockReversalRequested"),
                },
            )
            .await
            .unwrap()
            .data;
        results.push(reversal.is_some());
    }

    assert_eq!(results, vec![true, false]);
    assert_eq!(
        balance(&pool, company_id, grain.id(), Some(producer), None).await,
        Some((-600, 0))
    );
    assert_eq!(
        balance(&pool, company_id, seed.id(), Some(producer), None)
            .await
            .map(|b| b.0),
        Some(400)
    );
    let types = outbox_types(&pool).await;
    assert!(types.contains(&"TicketStockReversed".to_string()));
    assert!(types.contains(&"TicketStockReversalRejected".to_string()));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn reversing_a_purchase_whose_grain_was_sold_takes_own_stock_negative(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let producer = Uuid::now_v7();
    let directory = FakeDirectory::new();
    directory.add_partner(company_id, producer);
    let grain = saved_product(&pool, soybean(company_id)).await;
    let crop = saved_harvest(
        &pool,
        harvest(company_id, "Soja 2025/26", "2025-09-01", "2026-04-30"),
    )
    .await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            grain.id(),
            Some(producer),
            Some(crop.id()),
            1_000,
            0,
        ),
    )
    .await;
    let purchase = RegisterPurchaseTransferUseCase::new(
        Arc::new(PgMovementRepository::new(pool.clone())),
        Arc::new(PgProductRepository::new(pool.clone())),
        Arc::new(PgHarvestRepository::new(pool.clone())),
        directory.clone(),
    )
    .handle(
        &Actor::system(None, company_id),
        RegisterPurchaseTransferRequest {
            event: PurchaseRegistered {
                purchase_id: Uuid::now_v7(),
                company_id,
                producer_id: producer,
                product_id: grain.id(),
                harvest_id: Some(crop.id()),
                quantity: 1_000,
                occurred_at: Utc.with_ymd_and_hms(2026, 1, 10, 3, 0, 0).unwrap(),
            },
            inbox: inbox("inventory.PurchaseRegistered"),
        },
    )
    .await
    .unwrap()
    .data
    .unwrap();
    registered(
        &pool,
        single(
            MovementKind::Exit,
            company_id,
            grain.id(),
            None,
            Some(crop.id()),
            -700,
            0,
        ),
    )
    .await;

    let reversal = ReverseMovementUseCase::new(
        Arc::new(PgMovementRepository::new(pool.clone())),
        Arc::new(PgProductRepository::new(pool.clone())),
        directory,
    )
    .handle(
        &owner(company_id),
        ReverseMovementRequest { id: purchase.id() },
    )
    .await
    .unwrap()
    .data;

    assert_eq!(reversal.origin(), MovementOrigin::Reversal(purchase.id()));
    assert_eq!(
        balance(&pool, company_id, grain.id(), None, Some(crop.id())).await,
        Some((-700, 0))
    );
    assert_eq!(
        balance(
            &pool,
            company_id,
            grain.id(),
            Some(producer),
            Some(crop.id())
        )
        .await,
        Some((1_000, 0))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn reversing_a_sale_whose_grain_was_already_withdrawn_goes_negative_and_an_item_one_is_refused(
    pool: PgPool,
) {
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let producer = Uuid::now_v7();
    let directory = FakeDirectory::new();
    directory.add_partner(company_id, producer);
    let usecase = ReverseMovementUseCase::new(
        Arc::new(PgMovementRepository::new(pool.clone())),
        Arc::new(PgProductRepository::new(pool.clone())),
        directory,
    );
    let mut outcomes = Vec::new();
    for (product, cost) in [(grain.id(), 0), (fuel.id(), 100)] {
        registered(
            &pool,
            single(
                MovementKind::Entry,
                company_id,
                product,
                None,
                None,
                10,
                cost,
            ),
        )
        .await;
        let sale = registered(
            &pool,
            transfer(
                TransferPurpose::Sale,
                MovementLine::new(1, company_id, product, None, None, -10, 0),
                MovementLine::new(2, company_id, product, Some(producer), None, 10, 0),
            ),
        )
        .await;
        registered(
            &pool,
            single(
                MovementKind::Exit,
                company_id,
                product,
                Some(producer),
                None,
                -8,
                0,
            ),
        )
        .await;
        outcomes.push(
            usecase
                .handle(&owner(company_id), ReverseMovementRequest { id: sale.id() })
                .await,
        );
    }

    assert!(outcomes[0].is_ok());
    assert!(matches!(
        &outcomes[1],
        Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
            code: "insufficient_stock",
            ..
        }))
    ));
    assert_eq!(
        balance(&pool, company_id, grain.id(), Some(producer), None).await,
        Some((-8, 0))
    );
    assert_eq!(
        balance(&pool, company_id, fuel.id(), Some(producer), None)
            .await
            .map(|b| b.0),
        Some(2)
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_grain_sale_transfer_from_the_own_stock_goes_negative_but_a_seed_one_is_refused(
    pool: PgPool,
) {
    let company_id = Uuid::now_v7();
    let producer = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let seed = saved_product(&pool, soybean_seed(company_id)).await;
    let sale = |product| {
        transfer(
            TransferPurpose::Sale,
            MovementLine::new(1, company_id, product, None, None, -5, 0),
            MovementLine::new(2, company_id, product, Some(producer), None, 5, 0),
        )
    };

    let grain_sale = write(pool.clone(), sale(grain.id())).await;
    let seed_sale = write(pool.clone(), sale(seed.id())).await;

    done(grain_sale);
    assert_eq!(refusal(seed_sale), Some(Refusal::InsufficientStock));
    assert_eq!(
        balance(&pool, company_id, grain.id(), None, None).await,
        Some((-5, 0))
    );
    assert_eq!(
        balance(&pool, company_id, grain.id(), Some(producer), None).await,
        Some((5, 0))
    );
    assert_eq!(row_count(&pool, company_id, seed.id()).await, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_negative_filter_is_scoped_to_the_company(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let other = Uuid::now_v7();
    let debtor = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let other_grain = saved_product(&pool, soybean(other)).await;
    registered(
        &pool,
        single(
            MovementKind::Exit,
            company_id,
            grain.id(),
            Some(debtor),
            None,
            -9,
            0,
        ),
    )
    .await;
    registered(
        &pool,
        single(
            MovementKind::Exit,
            other,
            other_grain.id(),
            Some(debtor),
            None,
            -9,
            0,
        ),
    )
    .await;
    let repository = PgStockBalanceRepository::new(pool.clone());
    let filter = StockBalanceFilter {
        negative: true,
        ..Default::default()
    };

    let negatives = repository
        .list(
            company_id,
            &filter,
            &shared_kernel::PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(negatives.total, 1);
    assert_eq!(negatives.items[0].product_id, grain.id());
    assert_eq!(negatives.items[0].quantity, -9);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn owner_has_stock_counts_a_negative_balance(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let debtor = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Exit,
            company_id,
            grain.id(),
            Some(debtor),
            None,
            -1,
            0,
        ),
    )
    .await;

    assert!(
        crate::application::queries::owner_has_stock(&pool, company_id, debtor)
            .await
            .unwrap()
    );
}

#[sqlx::test(migrations = false, fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_widening_migration_reverts_and_runs_again(pool: PgPool) {
    crate::MIGRATOR.run(&pool).await.unwrap();
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let insert = |product_id: Uuid, quantity: i64| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value) \
                 VALUES ($1, $2, NULL, NULL, $3, 0)",
            )
            .bind(company_id)
            .bind(product_id)
            .bind(quantity)
            .execute(&pool)
            .await
        }
    };
    insert(grain.id(), -3).await.unwrap();

    crate::MIGRATOR.undo(&pool, 20261121030000).await.unwrap();

    let trigger: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_trigger WHERE tgname = 'stock_balances_quantity_guard')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let index: bool = sqlx::query_scalar(
        "SELECT to_regclass('inventory.stock_balances_negative_idx') IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let constraint: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'stock_balances_quantity_check')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!trigger);
    assert!(!index);
    assert!(constraint);
    assert!(insert(fuel.id(), -1).await.is_err());

    crate::MIGRATOR.run(&pool).await.unwrap();

    assert_eq!(
        balance(&pool, company_id, grain.id(), None, None).await,
        Some((-3, 0))
    );
    assert!(insert(fuel.id(), -1).await.is_err());
}
