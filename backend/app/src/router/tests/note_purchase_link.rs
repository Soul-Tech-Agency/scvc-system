//! The purchase of a received note: the link its message brings, what the note's page says of it,
//! the note free again once it is canceled, and the note removed and sent again, through the real
//! router, the real dispatcher and a real database (#154, AC-17, AC-42, AC-43 and AC-47).
#![allow(clippy::unwrap_used)]

use shared_kernel::events::{EventEnvelope, PurchaseRegistered};
use shared_kernel::{Caller, outbox};

use super::fix_invoice_detail_matching::{World, access_key, note_xml_of};
use super::titles_from_notes::{attach, remove};
use super::*;

async fn import(world: &World, number: u32) -> String {
    let key = access_key(number);
    world.import(&key, &note_xml_of(&key, "30000.00", "")).await
}

/// A purchase registered from the note. The stock has no such product, so finance cancels it.
async fn registered_from(world: &World, note: &str) -> Uuid {
    let purchase_id = world.purchase().await;
    let message = PurchaseRegistered {
        purchase_id,
        company_id: world.company_id(),
        producer_id: Uuid::now_v7(),
        product_id: Uuid::now_v7(),
        harvest_id: None,
        quantity: 1000,
        occurred_at: shared_kernel::now(),
        fiscal_invoice_id: Some(note.parse().unwrap()),
    };
    let mut conn = world.api.pool.acquire().await.unwrap();
    outbox::enqueue_events(
        &mut conn,
        &[EventEnvelope::new(&Caller::system(None), &message)],
    )
    .await
    .unwrap();
    drop(conn);
    world.api.dispatcher.deliver_pending().await;
    let state: Vec<Value> = sqlx::query_scalar(
        "SELECT jsonb_build_object('queue', to_jsonb(e) - 'payload') FROM outbox.events e
         UNION ALL SELECT jsonb_build_object('inventory', to_jsonb(i)) FROM inventory.inbox i
         UNION ALL SELECT jsonb_build_object('finance', to_jsonb(i)) FROM finance.inbox i
         UNION ALL SELECT jsonb_build_object('fiscal', to_jsonb(i)) FROM fiscal.inbox i
         UNION ALL SELECT jsonb_build_object('purchase', jsonb_strip_nulls(to_jsonb(p)))
           FROM finance.purchases p",
    )
    .fetch_all(&world.api.pool)
    .await
    .unwrap();
    for line in state {
        eprintln!("STATE {line}");
    }
    purchase_id
}

#[sqlx::test]
async fn a_purchase_becomes_the_link_of_its_note_and_frees_it_when_canceled(pool: PgPool) {
    let world = World::start(pool).await;
    let note = import(&world, 4821).await;
    let page = format!("/invoices/{note}");

    for _ in 0..2 {
        let purchase = registered_from(&world, &note).await;

        let (status, shown) = world.call("GET", &page, None).await;
        let (opened, draft) = world
            .call("GET", &format!("{page}/purchase-draft"), None)
            .await;

        assert_eq!(status, StatusCode::OK, "{shown}");
        assert_eq!(shown["data"]["operation"], "purchase");
        assert_eq!(shown["data"]["operation_id"], purchase.to_string());
        assert_eq!(
            shown["data"]["purchase"],
            json!({
                "id": purchase,
                "purchased_on": "2026-10-01",
                "status": "canceled",
                "opened_from_note": false
            })
        );
        assert_eq!(opened, StatusCode::OK, "{draft}");
    }
}

#[sqlx::test]
async fn a_note_linked_to_a_freight_keeps_its_link_when_its_purchase_arrives(pool: PgPool) {
    let world = World::start(pool).await;
    let note = import(&world, 4821).await;
    let freight = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO fiscal.invoice_operations (invoice_id, operation, operation_id)
         VALUES ($1::uuid, 'freight', $2)",
    )
    .bind(&note)
    .bind(freight)
    .execute(&world.api.pool)
    .await
    .unwrap();

    registered_from(&world, &note).await;
    let (status, shown) = world.call("GET", &format!("/invoices/{note}"), None).await;

    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(shown["data"]["operation"], "freight");
    assert_eq!(shown["data"]["operation_id"], freight.to_string());
}

async fn cancel(world: &World, purchase: Uuid) {
    sqlx::query("UPDATE finance.purchases SET status = 'canceled' WHERE id = $1")
        .bind(purchase)
        .execute(&world.api.pool)
        .await
        .unwrap();
}

#[sqlx::test]
async fn a_note_sent_again_opens_no_second_purchase_until_the_one_it_had_is_canceled(pool: PgPool) {
    let world = World::start(pool).await;
    for (number, canceled) in [(4821, false), (4822, true)] {
        let note = import(&world, number).await;
        let page = format!("/invoices/{note}");
        let purchase = world.purchase().await;
        let link = json!({ "operation": "purchase", "operation_id": purchase });
        let (linked, body) = world.call("PATCH", &page, Some(link)).await;
        assert_eq!(linked, StatusCode::OK, "{body}");
        remove(&world, &note).await;
        if canceled {
            cancel(&world, purchase).await;
        }
        let xml = note_xml_of(&access_key(number), "30000.00", "");

        let (sent, restored) = attach(&world, &[("xml", Some("nota.xml"), &xml)]).await;
        let (_, shown) = world.call("GET", &page, None).await;
        let (opened, draft) = world
            .call("GET", &format!("{page}/purchase-draft"), None)
            .await;

        assert_eq!(sent, StatusCode::OK, "{restored}");
        assert_eq!(restored["data"]["id"], note.as_str());
        if canceled {
            assert_eq!(shown["data"]["operation_id"], Value::Null, "{shown}");
            assert_eq!(opened, StatusCode::OK, "{draft}");
        } else {
            assert_eq!(shown["data"]["operation_id"], purchase.to_string());
            assert_eq!(opened, StatusCode::UNPROCESSABLE_ENTITY, "{draft}");
            assert_eq!(draft["error"]["code"], "invoice_has_purchase");
        }
    }
}

#[sqlx::test]
async fn who_does_not_read_purchases_only_knows_that_one_holds_the_note(pool: PgPool) {
    let world = World::start(pool).await;
    let note = import(&world, 1).await;
    let page = format!("/invoices/{note}");
    let reader = world.key(&["invoice:read"]).await;
    let buyer = world.key(&["invoice:read", "purchase:read"]).await;
    let (_, unlinked) = world.call_with_key(&buyer, "GET", &page).await;
    let purchase = world.purchase().await;
    let link = json!({ "operation": "purchase", "operation_id": purchase });
    let (linked, body) = world.call("PATCH", &page, Some(link)).await;
    assert_eq!(linked, StatusCode::OK, "{body}");

    let (_, held) = world.call_with_key(&reader, "GET", &page).await;
    let (_, read) = world.call_with_key(&buyer, "GET", &page).await;
    cancel(&world, purchase).await;
    let (_, free) = world.call_with_key(&reader, "GET", &page).await;

    let data = unlinked["data"].as_object().unwrap();
    assert_eq!(data.get("purchase"), Some(&Value::Null), "{unlinked}");
    assert_eq!(held["data"]["purchase"], json!({ "hidden": true }));
    assert_eq!(read["data"]["purchase"]["id"], purchase.to_string());
    assert_eq!(read["data"]["purchase"]["status"], "pending");
    assert_eq!(free["data"].get("purchase"), Some(&Value::Null), "{free}");
}
