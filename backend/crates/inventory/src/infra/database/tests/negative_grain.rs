use std::sync::Arc;

use chrono::{TimeZone, Utc};
use shared_kernel::events::{InboxEntry, PurchaseRegistered, TicketStockRequested};
use shared_kernel::value_objects::{MovementKind, TicketStockKind};
use shared_kernel::{PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::{balance, outbox_types, registered, saved_harvest, saved_product, single};
use crate::application::ports::fakes::FakeDirectory;
use crate::application::repositories::{StockBalanceFilter, StockBalanceRepository};
use crate::application::usecases::movement::post_ticket_stock::{
    PostTicketStockRequest, PostTicketStockUseCase,
};
use crate::application::usecases::movement::register_purchase_transfer::{
    RegisterPurchaseTransferRequest, RegisterPurchaseTransferUseCase,
};
use crate::enterprise::entities::harvest::tests::soybean_2025;
use crate::enterprise::entities::product::tests::{diesel, soybean, soybean_seed};
use crate::infra::database::{
    PgHarvestRepository, PgMovementRepository, PgProductRepository, PgStockBalanceRepository,
};

fn inbox(subscriber: &'static str) -> InboxEntry {
    InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber,
    }
}

async fn force_quantity(
    pool: &PgPool,
    company_id: Uuid,
    product_id: Uuid,
    quantity: i64,
) -> Result<u64, sqlx::Error> {
    sqlx::query(
        "UPDATE inventory.stock_balances SET quantity = $3 \
         WHERE company_id = $1 AND product_id = $2",
    )
    .bind(company_id)
    .bind(product_id)
    .bind(quantity)
    .execute(pool)
    .await
    .map(|r| r.rows_affected())
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_database_refuses_an_item_balance_below_zero_as_the_old_check(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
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

    let error = force_quantity(&pool, company_id, fuel.id(), -1)
        .await
        .unwrap_err();
    let inserted = sqlx::query(
        "INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value) \
         VALUES ($1, $2, $3, NULL, -1, 0)",
    )
    .bind(company_id)
    .bind(fuel.id())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await;

    let database = error.as_database_error().unwrap();
    assert_eq!(database.code().as_deref(), Some("23514"));
    assert_eq!(database.constraint(), Some("stock_balances_quantity_check"));
    assert!(inserted.is_err());
    assert_eq!(
        balance(&pool, company_id, fuel.id(), None, None).await,
        Some((5, 50))
    );
    let unexpected = RepositoryError::from(error);
    assert!(matches!(unexpected, RepositoryError::Unexpected(_)));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_database_accepts_a_grain_balance_below_zero(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let owner = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value) \
         VALUES ($1, $2, $3, NULL, -7, 0)",
    )
    .bind(company_id)
    .bind(grain.id())
    .bind(owner)
    .execute(&pool)
    .await
    .unwrap();

    let updated = force_quantity(&pool, company_id, grain.id(), -9).await;

    assert_eq!(updated.unwrap(), 1);
    assert_eq!(
        balance(&pool, company_id, grain.id(), Some(owner), None).await,
        Some((-9, 0))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_grain_exit_beyond_the_balance_leaves_it_negative_with_no_value(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            grain.id(),
            None,
            None,
            4,
            0,
        ),
    )
    .await;

    registered(
        &pool,
        single(
            MovementKind::Exit,
            company_id,
            grain.id(),
            None,
            None,
            -10,
            0,
        ),
    )
    .await;
    registered(
        &pool,
        single(
            MovementKind::Loss,
            company_id,
            grain.id(),
            Some(Uuid::now_v7()),
            None,
            -3,
            0,
        ),
    )
    .await;

    assert_eq!(
        balance(&pool, company_id, grain.id(), None, None).await,
        Some((-6, 0))
    );
    let owed: i64 = sqlx::query_scalar(
        "SELECT sum(quantity)::BIGINT FROM inventory.stock_balances WHERE company_id = $1 AND quantity < 0",
    )
    .bind(company_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(owed, -9);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_purchase_against_a_short_or_negative_balance_writes_nothing(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let producer = Uuid::now_v7();
    let directory = FakeDirectory::new();
    directory.add_partner(company_id, producer);
    let grain = saved_product(&pool, soybean(company_id)).await;
    let harvest = saved_harvest(&pool, soybean_2025(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            grain.id(),
            Some(producer),
            Some(harvest.id()),
            100,
            0,
        ),
    )
    .await;
    let usecase = RegisterPurchaseTransferUseCase::new(
        Arc::new(PgMovementRepository::new(pool.clone())),
        Arc::new(PgProductRepository::new(pool.clone())),
        Arc::new(PgHarvestRepository::new(pool.clone())),
        directory,
    );
    let actor = shared_kernel::Actor::system(None, company_id);
    let request = |quantity| RegisterPurchaseTransferRequest {
        event: PurchaseRegistered {
            purchase_id: Uuid::now_v7(),
            company_id,
            producer_id: producer,
            product_id: grain.id(),
            harvest_id: Some(harvest.id()),
            quantity,
            occurred_at: Utc.with_ymd_and_hms(2026, 1, 10, 3, 0, 0).unwrap(),
        },
        inbox: inbox("inventory.PurchaseRegistered"),
    };

    let short = usecase.handle(&actor, request(200)).await.unwrap().data;
    registered(
        &pool,
        single(
            MovementKind::Exit,
            company_id,
            grain.id(),
            Some(producer),
            Some(harvest.id()),
            -150,
            0,
        ),
    )
    .await;
    let negative = usecase.handle(&actor, request(10)).await.unwrap().data;

    assert!(short.is_none());
    assert!(negative.is_none());
    assert_eq!(
        balance(
            &pool,
            company_id,
            grain.id(),
            Some(producer),
            Some(harvest.id())
        )
        .await,
        Some((-50, 0))
    );
    assert_eq!(
        balance(&pool, company_id, grain.id(), None, Some(harvest.id())).await,
        None
    );
    let rejected = outbox_types(&pool)
        .await
        .iter()
        .filter(|t| *t == "PurchaseRejected")
        .count();
    assert_eq!(rejected, 2);
}

fn outbound(
    company_id: Uuid,
    product_id: Uuid,
    owner: Uuid,
    quantity: i64,
) -> TicketStockRequested {
    TicketStockRequested {
        ticket_id: Uuid::now_v7(),
        company_id,
        kind: TicketStockKind::Exit,
        product_id,
        owner_id: Some(owner),
        counterparty_id: None,
        harvest_id: None,
        quantity_grams: quantity,
        occurred_at: Utc.with_ymd_and_hms(2026, 2, 1, 15, 0, 0).unwrap(),
    }
}

fn post_usecase(pool: &PgPool, directory: Arc<FakeDirectory>) -> PostTicketStockUseCase {
    PostTicketStockUseCase::new(
        Arc::new(PgMovementRepository::new(pool.clone())),
        Arc::new(PgProductRepository::new(pool.clone())),
        Arc::new(PgHarvestRepository::new(pool.clone())),
        directory,
    )
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn an_uncovered_outbound_grain_ticket_posts_negative_and_an_item_one_is_rejected(
    pool: PgPool,
) {
    let company_id = Uuid::now_v7();
    let joao = Uuid::now_v7();
    let directory = FakeDirectory::new();
    directory.add_partner(company_id, joao);
    let grain = saved_product(&pool, soybean(company_id)).await;
    let seed = saved_product(&pool, soybean_seed(company_id)).await;
    let harvest = saved_harvest(&pool, soybean_2025(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            grain.id(),
            Some(joao),
            Some(harvest.id()),
            6_000_000,
            0,
        ),
    )
    .await;
    let usecase = post_usecase(&pool, directory);
    let actor = shared_kernel::Actor::system(None, company_id);

    let posted = usecase
        .handle(
            &actor,
            PostTicketStockRequest {
                event: outbound(company_id, grain.id(), joao, 18_000_000),
                inbox: inbox("inventory.TicketStockRequested"),
            },
        )
        .await
        .unwrap()
        .data
        .unwrap();
    let item = usecase
        .handle(
            &actor,
            PostTicketStockRequest {
                event: outbound(company_id, seed.id(), joao, 1_000),
                inbox: inbox("inventory.TicketStockRequested"),
            },
        )
        .await
        .unwrap()
        .data;

    assert_eq!(posted.lines().len(), 1);
    assert_eq!(posted.lines()[0].harvest_id, Some(harvest.id()));
    assert_eq!(
        balance(
            &pool,
            company_id,
            grain.id(),
            Some(joao),
            Some(harvest.id())
        )
        .await,
        Some((-12_000_000, 0))
    );
    assert!(item.is_none());
    let types = outbox_types(&pool).await;
    assert!(types.contains(&"TicketStockPosted".to_string()));
    assert!(types.contains(&"TicketStockRejected".to_string()));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn negative_lists_only_balances_below_zero_and_the_default_shows_them(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let debtor = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            grain.id(),
            None,
            None,
            1_000,
            0,
        ),
    )
    .await;
    registered(
        &pool,
        single(
            MovementKind::Exit,
            company_id,
            grain.id(),
            Some(debtor),
            None,
            -400,
            0,
        ),
    )
    .await;
    let other_company = Uuid::now_v7();
    let other_grain = saved_product(&pool, soybean(other_company)).await;
    registered(
        &pool,
        single(
            MovementKind::Exit,
            other_company,
            other_grain.id(),
            None,
            None,
            -1,
            0,
        ),
    )
    .await;
    let repository = PgStockBalanceRepository::new(pool.clone());
    let page = PageRequest::new(None, None).unwrap();

    let shown = repository
        .list(company_id, &StockBalanceFilter::default(), &page)
        .await
        .unwrap();
    let negative = repository
        .list(
            company_id,
            &StockBalanceFilter {
                negative: true,
                ..StockBalanceFilter::default()
            },
            &page,
        )
        .await
        .unwrap();

    assert_eq!(shown.total, 2);
    assert_eq!(negative.total, 1);
    assert_eq!(negative.items.len(), 1);
    assert_eq!(negative.items[0].owner_id, Some(debtor));
    assert_eq!(negative.items[0].quantity, -400);
}

#[sqlx::test(migrations = false, fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_migrations_keep_every_existing_balance_as_it_was(pool: PgPool) {
    crate::MIGRATOR.run_to(20261121030000, &pool).await.unwrap();
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let harvest = saved_harvest(&pool, soybean_2025(company_id)).await;
    for (product_id, owner_id, harvest_id, quantity, value) in [
        (grain.id(), None, None, 0_i64, 0_i64),
        (
            grain.id(),
            Some(Uuid::now_v7()),
            Some(harvest.id()),
            i64::MAX,
            0,
        ),
        (fuel.id(), None, None, 3_000_000, 1_830_000),
        (fuel.id(), Some(Uuid::now_v7()), None, 1, i64::MAX),
    ] {
        sqlx::query(
            "INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(company_id)
        .bind(product_id)
        .bind(owner_id)
        .bind(harvest_id)
        .bind(quantity)
        .bind(value)
        .execute(&pool)
        .await
        .unwrap();
    }
    let snapshot = "SELECT product_id, owner_id, harvest_id, quantity, value \
                    FROM inventory.stock_balances ORDER BY product_id, owner_id NULLS FIRST, harvest_id NULLS FIRST";
    type Row = (Uuid, Option<Uuid>, Option<Uuid>, i64, i64);
    let before: Vec<Row> = sqlx::query_as(snapshot).fetch_all(&pool).await.unwrap();

    crate::MIGRATOR.run(&pool).await.unwrap();

    let after: Vec<Row> = sqlx::query_as(snapshot).fetch_all(&pool).await.unwrap();
    assert_eq!(before.len(), 4);
    assert_eq!(before, after);
    let index: bool = sqlx::query_scalar(
        "SELECT indisvalid FROM pg_index WHERE indexrelid = 'inventory.stock_balances_negative_idx'::regclass",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(index);
}
