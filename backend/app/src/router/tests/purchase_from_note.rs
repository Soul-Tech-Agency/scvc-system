//! The purchase opened from a received note, from end to end: `POST /purchases`, the link its
//! message brings, the undo of its grain and the note free for the next one, through the real
//! router, the real dispatcher and a real database (#154, AC-17, AC-20 and AC-41 to AC-44; ADR
//! 0060).
#![allow(clippy::unwrap_used)]

use super::fix_invoice_detail_matching::{World, access_key, note_xml_of};
use super::titles_from_notes::leave_one_connection;
use super::*;

const DUPLICATA: &str =
    "<cobr><dup><nDup>001</nDup><dVenc>2026-11-15</dVenc><vDup>30000.00</vDup></dup></cobr>";

async fn created(world: &World, path: &str, body: Value) -> String {
    let (status, answer) = world.call("POST", path, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{path} {answer}");
    answer["data"]["id"].as_str().unwrap().to_string()
}

/// A note of a producer who has 60.000 kg of soybeans, and what buys 10.000 kg of them from it.
async fn start(pool: PgPool) -> (World, String, Value) {
    let world = World::start(pool).await;
    let producer = world.supplier().await;
    let today = chrono::Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive();
    let soy = created(
        &world,
        "/products",
        json!({ "name": "Soja", "category": "grain", "subcategory": "soybean",
            "unit": "kilogram" }),
    )
    .await;
    let harvest = created(
        &world,
        "/harvests",
        json!({ "name": "Soja atual", "crop": "soybean",
            "starts_on": (today - chrono::TimeDelta::days(30)).to_string(),
            "ends_on": (today + chrono::TimeDelta::days(200)).to_string() }),
    )
    .await;
    created(
        &world,
        "/movements",
        json!({ "kind": "entry", "lines": [{ "product_id": soy, "owner_id": producer,
            "harvest_id": harvest, "quantity": 60_000_000 }] }),
    )
    .await;
    world.api.dispatcher.deliver_pending().await;
    let key = access_key(4821);
    let note = world
        .import(&key, &note_xml_of(&key, "30000.00", DUPLICATA))
        .await;
    let purchase = json!({
        "producer_id": producer, "product_id": soy, "harvest_id": harvest,
        "quantity": 10_000_000, "purchased_on": today.to_string(), "fiscal_invoice_id": note
    });
    (world, note, purchase)
}

#[sqlx::test]
async fn a_note_opens_one_purchase_and_is_free_again_once_it_is_undone(pool: PgPool) {
    let (world, note, body) = start(pool).await;
    let page = format!("/invoices/{note}");
    let used_by = [
        (format!("{page}/purchase-draft"), "invoice_has_purchase"),
        (
            format!("/fiscal-notes/{note}/title-draft"),
            "invoice_operation_has_title",
        ),
    ];

    for _ in 0..2 {
        for (draft, _) in &used_by {
            let (status, free) = world.call("GET", draft, None).await;
            assert_eq!(status, StatusCode::OK, "{free}");
        }

        let (status, saved) = world.call("POST", "/purchases", Some(body.clone())).await;
        assert_eq!(status, StatusCode::CREATED, "{saved}");
        let named = json!({ "invoice_id": note, "number": "4821" });
        assert_eq!(saved["data"]["fiscal_note"], named);
        let purchase = saved["data"]["id"].as_str().unwrap();
        for (draft, code) in &used_by {
            let (_, refused) = world.call("GET", draft, None).await;
            assert_eq!(refused["error"]["code"], *code, "{refused}");
        }
        let (_, again) = world.call("POST", "/purchases", Some(body.clone())).await;
        assert_eq!(again["error"]["code"], "invoice_has_purchase", "{again}");
        assert_eq!(again["error"]["purchase_id"], purchase);

        world.api.dispatcher.deliver_pending().await;
        let (_, linked) = world.call("GET", &page, None).await;
        assert_eq!(linked["data"]["operation"], "purchase", "{linked}");
        assert_eq!(linked["data"]["purchase"]["id"], purchase);
        assert_eq!(linked["data"]["purchase"]["status"], "pending");
        assert_eq!(linked["data"]["purchase"]["opened_from_note"], true);

        let (_, read) = world
            .call("GET", &format!("/purchases/{purchase}"), None)
            .await;
        let movement = read["data"]["stock_movement_id"].as_str().unwrap();
        let (status, undone) = world
            .call(
                "POST",
                &format!("/movements/{movement}/reverse"),
                Some(json!({ "reason": "Compra em dobro" })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{undone}");
        world.api.dispatcher.deliver_pending().await;
        let (_, freed) = world.call("GET", &page, None).await;
        assert_eq!(freed["data"]["purchase"]["status"], "canceled", "{freed}");
    }
}

/// The purchase reads the note again while it holds the note's key.
#[sqlx::test]
async fn a_note_opens_a_purchase_with_a_single_free_connection(pool: PgPool) {
    let (world, note, body) = start(pool).await;
    let _taken = leave_one_connection(&world.api.pool).await;

    let (status, saved) = world.call("POST", "/purchases", Some(body)).await;

    assert_eq!(status, StatusCode::CREATED, "{saved}");
    assert_eq!(saved["data"]["fiscal_note"]["invoice_id"], note);
}

/// Ten bags of the supplier of `grain`, for R$ 30.000,00.
async fn supplies_of(world: &World, grain: &Value) -> Value {
    let product = created(
        world,
        "/products",
        json!({ "name": "Cimento", "category": "other", "unit": "unit" }),
    )
    .await;
    let category = created(
        world,
        "/categories",
        json!({ "name": "Obras", "kind": "expense" }),
    )
    .await;
    json!({ "supplier_id": grain["producer_id"], "purchased_on": "2026-10-02",
        "category_id": category,
        "items": [{ "product_id": product, "quantity": 10, "cost": 3_000_000 }],
        "installments": [{ "due_on": "2026-11-15", "amount": 3_000_000 }] })
}

/// The tie holds the note's key, as `PUT /invoices/{id}/ticket` does, and is committed while the
/// register, which had found no ticket, waits for that key.
#[sqlx::test]
async fn a_ticket_tied_while_the_register_waits_refuses_the_supplies(pool: PgPool) {
    let (world, note, grain) = start(pool).await;
    let mut body = supplies_of(&world, &grain).await;
    body["fiscal_invoice_id"] = json!(note);
    let pool = &world.api.pool;
    let mut tie = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('nfe-title:' || $1::text, 0))")
        .bind(&note)
        .execute(&mut *tie)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO fiscal.invoice_tickets
           (invoice_id, ticket_id, company_id, ticket_code, created_at)
         SELECT id, gen_random_uuid(), company_id, '48250', now()
         FROM fiscal.invoices WHERE id = $1::uuid",
    )
    .bind(&note)
    .execute(&mut *tie)
    .await
    .unwrap();
    let committed = async {
        tokio::time::timeout(std::time::Duration::from_secs(30), async {
            loop {
                let waiting: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM pg_locks
                     WHERE locktype = 'advisory' AND NOT granted
                       AND database = (SELECT oid FROM pg_database
                                       WHERE datname = current_database()))",
                )
                .fetch_one(pool)
                .await
                .unwrap();
                if waiting {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the register never waited for the note's key");
        tie.commit().await.unwrap();
    };

    let ((status, refused), ()) = tokio::join!(
        world.call("POST", "/input-purchases", Some(body)),
        committed
    );

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "invoice_has_ticket", "{refused}");
    let saved: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.input_purchases")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(saved, 0);
}

/// Supplies of a note enter the stock once, in the answers the purchase tells its note, and grain
/// and a bill are refused it (#184, AC-9 to AC-11 and AC-13).
#[sqlx::test]
async fn a_note_opens_one_purchase_of_supplies_and_no_other_record(pool: PgPool) {
    let (world, note, grain) = start(pool).await;
    let bought = supplies_of(&world, &grain).await;
    let supplies = |note: &str| {
        let mut body = bought.clone();
        body["fiscal_invoice_id"] = json!(note);
        body
    };

    let id = created(&world, "/input-purchases", supplies(&note)).await;
    world.api.dispatcher.deliver_pending().await;

    let (_, read) = world
        .call("GET", &format!("/input-purchases/{id}"), None)
        .await;
    let named = json!({ "invoice_id": note, "number": "4821" });
    assert_eq!(read["data"]["fiscal_note"], named, "{read}");
    let entries: i64 =
        sqlx::query_scalar("SELECT count(*) FROM inventory.movements WHERE origin_id = $1::uuid")
            .bind(&id)
            .fetch_one(&world.api.pool)
            .await
            .unwrap();
    assert_eq!(entries, 1);
    for (path, body) in [
        ("/input-purchases", supplies(&note)),
        ("/purchases", grain.clone()),
    ] {
        let (_, refused) = world.call("POST", path, Some(body)).await;
        assert_eq!(
            refused["error"]["code"], "invoice_has_purchase",
            "{refused}"
        );
        assert_eq!(refused["error"]["input_purchase_id"], id);
    }
    let bill = format!("/fiscal-notes/{note}/title-draft");
    let (_, refused) = world.call("GET", &bill, None).await;
    assert_eq!(refused["error"]["code"], "invoice_operation_has_title");

    let key = access_key(4822);
    let second = world
        .import(&key, &note_xml_of(&key, "30000.00", DUPLICATA))
        .await;
    let mut body = supplies(&second);
    let (status, asked) = world
        .call("POST", "/input-purchases", Some(body.clone()))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{asked}");
    assert_eq!(asked["error"]["code"], "possible_duplicate_title");
    assert_eq!(asked["error"]["registered"][0]["kind"], "input_purchase");
    assert_eq!(asked["error"]["registered"][0]["id"], id);
    body["confirm_duplicate"] = json!(true);
    created(&world, "/input-purchases", body).await;
}
