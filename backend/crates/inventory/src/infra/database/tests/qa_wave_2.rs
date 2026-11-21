use std::sync::Arc;

use chrono::{Duration, Utc};
use serde_json::Value;
use shared_kernel::Caller;
use shared_kernel::events::{
    EventEnvelope, EventSubscriber, InputPurchaseItem, InputPurchaseRegistered, PurchaseRegistered,
    TicketStockRequested, TicketStockReversalRequested,
};
use shared_kernel::value_objects::TicketStockKind;
use sqlx::PgPool;
use uuid::Uuid;

use super::{saved_harvest, saved_product};
use crate::application::ports::fakes::FakeDirectory;
use crate::enterprise::entities::harvest::tests::soybean_2025;
use crate::enterprise::entities::product::tests::{diesel, soybean};
use crate::infra::events::subscribers;

fn by_type(list: &[Arc<dyn EventSubscriber>], event_type: &str) -> Arc<dyn EventSubscriber> {
    list.iter()
        .find(|subscriber| subscriber.event_type() == event_type)
        .cloned()
        .unwrap()
}

async fn payloads(pool: &PgPool, event_type: &str) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT payload->'payload' FROM outbox.events WHERE event_type = $1 ORDER BY created_at, id",
    )
    .bind(event_type)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn outbox_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM outbox.events")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn the_module_subscribes_to_the_four_events_of_wave_2_with_stable_names() {
    let pool = PgPool::connect_lazy("postgres://localhost/unused").unwrap();

    let mut pairs: Vec<(&str, &str)> = subscribers(pool, FakeDirectory::new())
        .iter()
        .map(|subscriber| (subscriber.name(), subscriber.event_type()))
        .collect();
    pairs.sort();

    assert_eq!(
        pairs,
        vec![
            (
                "inventory.InputPurchaseRegistered",
                "InputPurchaseRegistered"
            ),
            ("inventory.PurchaseRegistered", "PurchaseRegistered"),
            ("inventory.TicketStockRequested", "TicketStockRequested"),
            (
                "inventory.TicketStockReversalRequested",
                "TicketStockReversalRequested"
            ),
        ]
    );
}

#[tokio::test]
async fn a_malformed_payload_is_an_error_that_never_echoes_it() {
    let pool = PgPool::connect_lazy("postgres://localhost/unused").unwrap();
    let list = subscribers(pool, FakeDirectory::new());

    for subscriber in &list {
        let mut envelope = EventEnvelope::new(
            &Caller::system(None),
            &PurchaseRegistered {
                purchase_id: Uuid::now_v7(),
                company_id: Uuid::now_v7(),
                producer_id: Uuid::now_v7(),
                product_id: Uuid::now_v7(),
                harvest_id: None,
                quantity: 1,
                occurred_at: Utc::now(),
            },
        );
        envelope.event_type = subscriber.event_type().to_string();
        envelope.payload = serde_json::json!({ "secret": "segredo-123" });

        let error = subscriber.handle(&envelope).await.unwrap_err().to_string();

        assert_eq!(
            error,
            format!("invalid {} payload", subscriber.event_type())
        );
    }
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_ticket_posted_and_reversed_through_the_subscribers_tells_finance_and_weighing(
    pool: PgPool,
) {
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let harvest = saved_harvest(&pool, soybean_2025(company_id)).await;
    let partners = FakeDirectory::new();
    let producer = Uuid::now_v7();
    partners.add_partner(company_id, producer);
    let list = subscribers(pool.clone(), partners);
    let ticket_id = Uuid::now_v7();
    let requested = EventEnvelope::new(
        &Caller::system(None),
        &TicketStockRequested {
            ticket_id,
            company_id,
            kind: TicketStockKind::Entry,
            product_id: grain.id(),
            owner_id: Some(producer),
            counterparty_id: None,
            harvest_id: Some(harvest.id()),
            quantity_grams: 30_000_000,
            occurred_at: Utc::now() - Duration::hours(1),
        },
    );
    let post = by_type(&list, "TicketStockRequested");

    post.handle(&requested).await.unwrap();
    let after_first = outbox_count(&pool).await;
    post.handle(&requested).await.unwrap();

    assert_eq!(outbox_count(&pool).await, after_first);
    let posted = payloads(&pool, "TicketStockPosted").await;
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0]["ticket_id"], ticket_id.to_string());
    let movement_id: Uuid = posted[0]["movement_id"].as_str().unwrap().parse().unwrap();
    let registered = payloads(&pool, "MovementRegistered").await;
    assert_eq!(registered.len(), 1);
    assert_eq!(registered[0]["movement_id"], movement_id.to_string());
    assert_eq!(registered[0]["kind"], "entry");
    assert_eq!(registered[0]["source_ticket_id"], ticket_id.to_string());
    assert_eq!(registered[0]["changes"][0]["delta"], 30_000_000);
    assert_eq!(
        registered[0]["changes"][0]["harvest_id"],
        harvest.id().to_string()
    );

    let reversal = EventEnvelope::new(
        &Caller::system(None),
        &TicketStockReversalRequested {
            ticket_id,
            company_id,
            movement_id,
        },
    );
    let reverse = by_type(&list, "TicketStockReversalRequested");
    reverse.handle(&reversal).await.unwrap();
    let second = EventEnvelope::new(
        &Caller::system(None),
        &TicketStockReversalRequested {
            ticket_id,
            company_id,
            movement_id,
        },
    );
    reverse.handle(&second).await.unwrap();

    let reversed = payloads(&pool, "TicketStockReversed").await;
    assert_eq!(reversed.len(), 2);
    assert_eq!(reversed[0]["movement_id"], reversed[1]["movement_id"]);
    let registered = payloads(&pool, "MovementRegistered").await;
    assert_eq!(registered.len(), 2);
    assert_eq!(registered[1]["kind"], "reversal");
    assert_eq!(registered[1]["reverses_id"], movement_id.to_string());
    assert_eq!(registered[1]["source_ticket_id"], ticket_id.to_string());
    assert_eq!(registered[1]["movement_id"], reversed[0]["movement_id"]);
    assert_eq!(registered[1]["changes"][0]["delta"], -30_000_000);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn purchases_through_the_subscribers_carry_their_ids_to_finance(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let harvest = saved_harvest(&pool, soybean_2025(company_id)).await;
    let partners = FakeDirectory::new();
    let producer = Uuid::now_v7();
    partners.add_partner(company_id, producer);
    let list = subscribers(pool.clone(), partners);
    by_type(&list, "TicketStockRequested")
        .handle(&EventEnvelope::new(
            &Caller::system(None),
            &TicketStockRequested {
                ticket_id: Uuid::now_v7(),
                company_id,
                kind: TicketStockKind::Entry,
                product_id: grain.id(),
                owner_id: Some(producer),
                counterparty_id: None,
                harvest_id: Some(harvest.id()),
                quantity_grams: 60_000,
                occurred_at: Utc::now() - Duration::hours(1),
            },
        ))
        .await
        .unwrap();
    let purchase_id = Uuid::now_v7();
    let input_purchase_id = Uuid::now_v7();

    by_type(&list, "PurchaseRegistered")
        .handle(&EventEnvelope::new(
            &Caller::system(None),
            &PurchaseRegistered {
                purchase_id,
                company_id,
                producer_id: producer,
                product_id: grain.id(),
                harvest_id: Some(harvest.id()),
                quantity: 60_000,
                occurred_at: Utc::now() + Duration::days(2),
            },
        ))
        .await
        .unwrap();
    by_type(&list, "InputPurchaseRegistered")
        .handle(&EventEnvelope::new(
            &Caller::system(None),
            &InputPurchaseRegistered {
                input_purchase_id,
                company_id,
                occurred_at: Utc::now() - Duration::hours(1),
                items: vec![InputPurchaseItem {
                    product_id: fuel.id(),
                    quantity: 1_000_000,
                    cost: 610_000,
                }],
            },
        ))
        .await
        .unwrap();

    let registered = payloads(&pool, "MovementRegistered").await;
    assert_eq!(registered.len(), 3);
    assert_eq!(registered[1]["kind"], "transfer");
    assert_eq!(registered[1]["transfer_purpose"], "purchase");
    assert_eq!(registered[1]["purchase_id"], purchase_id.to_string());
    assert_eq!(
        registered[1]["changes"][0]["owner_id"],
        producer.to_string()
    );
    assert_eq!(registered[1]["changes"][1]["owner_id"], Value::Null);
    let occurred: chrono::DateTime<Utc> =
        serde_json::from_value(registered[1]["occurred_at"].clone()).unwrap();
    assert!(occurred <= Utc::now());
    assert_eq!(registered[2]["kind"], "entry");
    assert_eq!(
        registered[2]["input_purchase_id"],
        input_purchase_id.to_string()
    );
    assert_eq!(registered[2]["category"], "fuel");
    let balance: (i64, i64) = sqlx::query_as(
        "SELECT quantity, value FROM inventory.stock_balances WHERE product_id = $1 AND owner_id IS NULL",
    )
    .bind(fuel.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(balance, (1_000_000, 610_000));
    assert!(payloads(&pool, "PurchaseRejected").await.is_empty());
}
