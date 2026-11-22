use std::sync::Arc;

use chrono::{TimeZone, Utc};
use shared_kernel::Actor;
use shared_kernel::events::{
    InboxEntry, InputPurchaseItem, InputPurchaseRegistered, PurchaseRegistered,
    TicketStockRequested, TicketStockReversalRequested,
};
use shared_kernel::value_objects::{MovementKind, TicketStockKind};
use sqlx::PgPool;
use uuid::Uuid;

use super::{balance, outbox_types, registered, saved_harvest, saved_product, single};
use crate::application::ports::fakes::FakeDirectory;
use crate::application::usecases::movement::post_ticket_stock::{
    PostTicketStockRequest, PostTicketStockUseCase,
};
use crate::application::usecases::movement::register_input_purchase_entries::{
    RegisterInputPurchaseEntriesRequest, RegisterInputPurchaseEntriesUseCase,
};
use crate::application::usecases::movement::register_purchase_transfer::{
    RegisterPurchaseTransferRequest, RegisterPurchaseTransferUseCase,
};
use crate::application::usecases::movement::reverse_ticket_stock::{
    ReverseTicketStockRequest, ReverseTicketStockUseCase,
};
use crate::enterprise::entities::Harvest;
use crate::enterprise::entities::harvest::tests::{date, soybean_2025};
use crate::enterprise::entities::product::tests::{diesel, soybean};
use crate::enterprise::value_objects::{Crop, MovementOrigin};
use crate::infra::database::{PgHarvestRepository, PgMovementRepository, PgProductRepository};

fn inbox(subscriber: &'static str) -> InboxEntry {
    InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber,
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

fn exit_ticket(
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

async fn inbox_rows(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM inventory.inbox")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn an_outbound_ticket_picks_its_harvest_under_lock(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let owner = Uuid::now_v7();
    let directory = FakeDirectory::new();
    directory.add_partner(company_id, owner);
    let grain = saved_product(&pool, soybean(company_id)).await;
    let newest = saved_harvest(&pool, soybean_2025(company_id)).await;
    let older = saved_harvest(
        &pool,
        Harvest::new(
            company_id,
            "Soja 2024/25",
            Crop::Soybean,
            date("2024-09-01"),
            date("2025-04-30"),
        )
        .unwrap(),
    )
    .await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            grain.id(),
            Some(owner),
            Some(older.id()),
            100,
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
            Some(owner),
            Some(newest.id()),
            40,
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
            Some(owner),
            None,
            500,
            0,
        ),
    )
    .await;
    let usecase = post_usecase(&pool, directory);
    let actor = Actor::system(None, company_id);
    let post = |quantity| PostTicketStockRequest {
        event: exit_ticket(company_id, grain.id(), owner, quantity),
        inbox: inbox("inventory.TicketStockRequested"),
    };

    let first = usecase
        .handle(&actor, post(40))
        .await
        .unwrap()
        .data
        .unwrap();
    let second = usecase
        .handle(&actor, post(60))
        .await
        .unwrap()
        .data
        .unwrap();
    let third = usecase
        .handle(&actor, post(300))
        .await
        .unwrap()
        .data
        .unwrap();

    assert_eq!(first.lines()[0].harvest_id, Some(newest.id()));
    assert_eq!(second.lines()[0].harvest_id, Some(older.id()));
    assert_eq!(third.lines()[0].harvest_id, None);
    assert_eq!(
        balance(&pool, company_id, grain.id(), Some(owner), Some(older.id())).await,
        Some((40, 0))
    );
    assert_eq!(
        balance(&pool, company_id, grain.id(), Some(owner), None).await,
        Some((200, 0))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn concurrent_outbound_tickets_never_take_more_than_the_producer_has(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let owner = Uuid::now_v7();
    let directory = FakeDirectory::new();
    directory.add_partner(company_id, owner);
    let grain = saved_product(&pool, soybean(company_id)).await;
    let harvest = saved_harvest(&pool, soybean_2025(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            grain.id(),
            Some(owner),
            Some(harvest.id()),
            100,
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
            Some(owner),
            None,
            50,
            0,
        ),
    )
    .await;
    let tasks: Vec<_> = (0..6)
        .map(|_| {
            let usecase = post_usecase(&pool, directory.clone());
            let event = exit_ticket(company_id, grain.id(), owner, 40);
            tokio::spawn(async move {
                usecase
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
            })
        })
        .collect();

    let mut posted = 0;
    for task in tasks {
        if task.await.unwrap().is_some() {
            posted += 1;
        }
    }

    assert_eq!(posted, 3);
    let left_harvest = balance(
        &pool,
        company_id,
        grain.id(),
        Some(owner),
        Some(harvest.id()),
    )
    .await
    .unwrap()
    .0;
    let left_sem = balance(&pool, company_id, grain.id(), Some(owner), None)
        .await
        .unwrap()
        .0;
    assert_eq!(left_harvest + left_sem, 30);
    let rejected = outbox_types(&pool)
        .await
        .iter()
        .filter(|t| *t == "TicketStockRejected")
        .count();
    assert_eq!(rejected, 3);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_rejection_writes_only_the_inbox_and_the_answer_and_a_redelivery_nothing(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let before = outbox_types(&pool).await.len();
    let usecase = post_usecase(&pool, FakeDirectory::new());
    let request = PostTicketStockRequest {
        event: exit_ticket(company_id, grain.id(), Uuid::now_v7(), 10),
        inbox: inbox("inventory.TicketStockRequested"),
    };
    let entry = request.inbox.clone();
    let event = request.event.clone();
    let actor = Actor::system(None, company_id);

    usecase.handle(&actor, request).await.unwrap();
    usecase
        .handle(
            &actor,
            PostTicketStockRequest {
                event,
                inbox: entry,
            },
        )
        .await
        .unwrap();

    let types = outbox_types(&pool).await;
    assert_eq!(types[before..], ["TicketStockRejected".to_string()]);
    assert_eq!(inbox_rows(&pool).await, 1);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_posted_ticket_is_reversed_and_answered(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let owner = Uuid::now_v7();
    let directory = FakeDirectory::new();
    directory.add_partner(company_id, owner);
    let grain = saved_product(&pool, soybean(company_id)).await;
    let mut entry = exit_ticket(company_id, grain.id(), owner, 1_000);
    entry.kind = TicketStockKind::Entry;
    let ticket_id = entry.ticket_id;
    let actor = Actor::system(None, company_id);
    let posted = post_usecase(&pool, directory.clone())
        .handle(
            &actor,
            PostTicketStockRequest {
                event: entry,
                inbox: inbox("inventory.TicketStockRequested"),
            },
        )
        .await
        .unwrap()
        .data
        .unwrap();
    let reverse = ReverseTicketStockUseCase::new(
        Arc::new(PgMovementRepository::new(pool.clone())),
        Arc::new(PgProductRepository::new(pool.clone())),
        directory,
    );
    let request = || ReverseTicketStockRequest {
        event: TicketStockReversalRequested {
            ticket_id,
            company_id,
            movement_id: posted.id(),
        },
        inbox: inbox("inventory.TicketStockReversalRequested"),
    };

    let reversal = reverse
        .handle(&actor, request())
        .await
        .unwrap()
        .data
        .unwrap();
    let again = reverse.handle(&actor, request()).await.unwrap().data;

    assert!(again.is_none());
    assert_eq!(
        balance(&pool, company_id, grain.id(), Some(owner), None).await,
        Some((0, 0))
    );
    let reversed: Vec<String> = outbox_types(&pool)
        .await
        .into_iter()
        .filter(|t| t == "TicketStockReversed")
        .collect();
    assert_eq!(reversed.len(), 2);
    let stored: Uuid = sqlx::query_scalar(
        "SELECT id FROM inventory.movements WHERE origin = 'reversal' AND origin_id = $1",
    )
    .bind(posted.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, reversal.id());
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_ticket_is_not_reversed_when_its_owner_was_purged_but_is_when_only_removed(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let owner = Uuid::now_v7();
    let directory = FakeDirectory::new();
    directory.add_partner(company_id, owner);
    let grain = saved_product(&pool, soybean(company_id)).await;
    let mut entry = exit_ticket(company_id, grain.id(), owner, 1_000);
    entry.kind = TicketStockKind::Entry;
    let ticket_id = entry.ticket_id;
    let actor = Actor::system(None, company_id);
    let posted = post_usecase(&pool, directory.clone())
        .handle(
            &actor,
            PostTicketStockRequest {
                event: entry,
                inbox: inbox("inventory.TicketStockRequested"),
            },
        )
        .await
        .unwrap()
        .data
        .unwrap();
    directory.purge_partner(company_id, owner);
    let before = outbox_types(&pool).await.len();

    let reverse = ReverseTicketStockUseCase::new(
        Arc::new(PgMovementRepository::new(pool.clone())),
        Arc::new(PgProductRepository::new(pool.clone())),
        directory.clone(),
    );
    let request = || ReverseTicketStockRequest {
        event: TicketStockReversalRequested {
            ticket_id,
            company_id,
            movement_id: posted.id(),
        },
        inbox: inbox("inventory.TicketStockReversalRequested"),
    };

    let result = reverse.handle(&actor, request()).await.unwrap();
    let after_purged = outbox_types(&pool).await;
    let reversals: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM inventory.movements WHERE origin = 'reversal' AND origin_id = $1",
    )
    .bind(posted.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    directory.add_partner(company_id, owner);
    directory.remove_partner(company_id, owner);
    let removed = reverse.handle(&actor, request()).await.unwrap();

    assert!(result.data.is_none());
    assert_eq!(
        after_purged[before..],
        ["TicketStockReversalRejected".to_string()]
    );
    assert_eq!(reversals, 0);
    assert_eq!(
        removed.data.unwrap().origin(),
        MovementOrigin::Reversal(posted.id())
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_purchase_moves_grain_or_is_rejected(pool: PgPool) {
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
            1_000,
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
    let actor = Actor::system(None, company_id);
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

    let moved = usecase.handle(&actor, request(600)).await.unwrap().data;
    let refused = usecase.handle(&actor, request(600)).await.unwrap().data;

    assert!(moved.is_some());
    assert!(refused.is_none());
    assert_eq!(
        balance(&pool, company_id, grain.id(), None, Some(harvest.id())).await,
        Some((600, 0))
    );
    assert!(
        outbox_types(&pool)
            .await
            .contains(&"PurchaseRejected".to_string())
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn input_purchase_entries_land_even_for_a_removed_product(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    sqlx::query("UPDATE inventory.products SET deleted_at = now() WHERE id = $1")
        .bind(fuel.id())
        .execute(&pool)
        .await
        .unwrap();
    let usecase = RegisterInputPurchaseEntriesUseCase::new(
        Arc::new(PgMovementRepository::new(pool.clone())),
        Arc::new(PgProductRepository::new(pool.clone())),
    );
    let entry = inbox("inventory.InputPurchaseRegistered");
    let event = InputPurchaseRegistered {
        input_purchase_id: Uuid::now_v7(),
        company_id,
        occurred_at: Utc.with_ymd_and_hms(2026, 1, 10, 3, 0, 0).unwrap(),
        items: vec![InputPurchaseItem {
            product_id: fuel.id(),
            quantity: 2_000_000,
            cost: 1_200_000,
        }],
    };
    let actor = Actor::system(None, company_id);

    let entries = usecase
        .handle(
            &actor,
            RegisterInputPurchaseEntriesRequest {
                event: event.clone(),
                inbox: entry.clone(),
            },
        )
        .await
        .unwrap()
        .data;
    let again = usecase
        .handle(
            &actor,
            RegisterInputPurchaseEntriesRequest {
                event,
                inbox: entry,
            },
        )
        .await
        .unwrap()
        .data;

    assert_eq!(entries.len(), 1);
    assert!(again.is_empty());
    let audited: Vec<String> = sqlx::query_scalar(
        "SELECT payload->'payload'->>'action' FROM outbox.events WHERE event_type = 'ActionPerformed' \
         AND payload->'payload'->>'entity_id' = $1::TEXT",
    )
    .bind(entries[0].id())
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        audited,
        vec!["inventory.movement.register_input_purchase_entries".to_string()]
    );
    assert_eq!(
        balance(&pool, company_id, fuel.id(), None, None).await,
        Some((2_000_000, 1_200_000))
    );
    assert_eq!(inbox_rows(&pool).await, 1);
}
