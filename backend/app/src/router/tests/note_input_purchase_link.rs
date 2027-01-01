//! The purchase of supplies registered from a received note: the link its message brings, what the
//! note refuses while it is in force, what it lets go once it is undone, and what the note itself
//! refuses at the register, through the real router, the real dispatcher and a real database (#184,
//! AC-9, AC-12 and AC-14 to AC-17).
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use sqlx::{Postgres, Transaction};

use super::fix_invoice_detail_matching::{World, access_key, note_xml_of};
use super::note_tickets::ticket;
use super::titles_from_notes::{attach, remove};
use super::*;

const NOTE: u32 = 5120;
const SALE: u32 = 1234;

async fn created(world: &World, path: &str, body: Value) -> String {
    let (status, answer) = world.call("POST", path, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{path} {answer}");
    answer["data"]["id"].as_str().unwrap().to_string()
}

async fn import(world: &World, number: u32) -> String {
    let key = access_key(number);
    world.import(&key, &note_xml_of(&key, "30000.00", "")).await
}

/// A company with a supplier, and what buys 10 units of a product from a note of his.
async fn start(pool: PgPool) -> (World, Value) {
    let world = World::start(pool).await;
    let supplier = world.supplier().await;
    let product = created(
        &world,
        "/products",
        json!({ "name": "Cimento", "category": "other", "unit": "unit" }),
    )
    .await;
    let category = created(
        &world,
        "/categories",
        json!({ "name": "Obras", "kind": "expense" }),
    )
    .await;
    let purchase = json!({ "supplier_id": supplier, "purchased_on": "2026-10-02",
        "category_id": category,
        "items": [{ "product_id": product, "quantity": 10, "cost": 3_000_000 }],
        "installments": [{ "due_on": "2026-11-15", "amount": 3_000_000 }] });
    (world, purchase)
}

fn from_note(purchase: &Value, note: &str) -> Value {
    let mut body = purchase.clone();
    body["fiscal_invoice_id"] = json!(note);
    body
}

async fn page_of(world: &World, note: &str) -> Value {
    let (status, page) = world.call("GET", &format!("/invoices/{note}"), None).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    page["data"].clone()
}

async fn unlink(world: &World, note: &str) -> (StatusCode, Value) {
    let link = json!({ "operation": null, "operation_id": null });
    world
        .call("PATCH", &format!("/invoices/{note}"), Some(link))
        .await
}

async fn tie(world: &World, note: &str, ticket: Uuid) -> (StatusCode, Value) {
    let body = json!({ "ticket_id": ticket });
    world
        .call("PUT", &format!("/invoices/{note}/ticket"), Some(body))
        .await
}

async fn mark(world: &World, purchase: &str, status: &str) {
    sqlx::query("UPDATE finance.input_purchases SET status = $2 WHERE id = $1::uuid")
        .bind(purchase)
        .bind(status)
        .execute(&world.api.pool)
        .await
        .unwrap();
}

#[sqlx::test]
async fn a_purchase_of_supplies_becomes_the_link_of_its_note_and_holds_it_until_undone(
    pool: PgPool,
) {
    let (world, purchase) = start(pool).await;
    let note = import(&world, NOTE).await;
    let ticket = ticket(&world, world.company_id()).await;
    let id = created(&world, "/input-purchases", from_note(&purchase, &note)).await;

    let before = page_of(&world, &note).await;
    let (_, tied) = tie(&world, &note, ticket).await;
    world.api.dispatcher.deliver_pending().await;
    let linked = page_of(&world, &note).await;
    let (_, unlinked) = unlink(&world, &note).await;
    mark(&world, &id, "reverted").await;
    let (_, still_held) = unlink(&world, &note).await;
    let (_, draft) = world
        .call(
            "GET",
            &format!("/invoices/{note}/input-purchase-draft"),
            None,
        )
        .await;

    assert_eq!(before["operation"], Value::Null);
    assert_eq!(before["input_purchase"]["id"], id);
    assert_eq!(linked["operation"], "input_purchase");
    assert_eq!(linked["operation_id"], id);
    assert_eq!(linked["purchase"], Value::Null);
    assert_eq!(
        linked["input_purchase"],
        json!({ "id": id, "purchased_on": "2026-10-02", "status": "registered",
            "opened_from_note": true })
    );
    assert_eq!(
        tied["error"]["message"],
        "Esta nota já tem uma compra de insumos, que dá entrada no estoque."
    );
    for refused in [&tied, &unlinked, &still_held, &draft] {
        assert_eq!(refused["error"]["code"], "invoice_has_purchase");
        assert_eq!(refused["error"]["input_purchase_id"], id, "{refused}");
    }

    mark(&world, &id, "canceled").await;
    let (freed, body) = unlink(&world, &note).await;
    let (tied, answer) = tie(&world, &note, ticket).await;
    assert_eq!(freed, StatusCode::OK, "{body}");
    assert_eq!(tied, StatusCode::OK, "{answer}");
}

#[sqlx::test]
async fn a_note_sent_again_comes_back_to_the_purchase_of_supplies_in_force(pool: PgPool) {
    let (world, purchase) = start(pool).await;
    let note = import(&world, NOTE).await;
    let id = created(&world, "/input-purchases", from_note(&purchase, &note)).await;
    world.api.dispatcher.deliver_pending().await;
    remove(&world, &note).await;
    let xml = note_xml_of(&access_key(NOTE), "30000.00", "");

    let (sent, restored) = attach(&world, &[("xml", Some("nota.xml"), &xml)]).await;

    assert_eq!(sent, StatusCode::OK, "{restored}");
    let page = page_of(&world, &note).await;
    assert_eq!(page["operation"], "input_purchase");
    assert_eq!(page["operation_id"], id);
}

#[sqlx::test]
async fn who_does_not_read_purchases_of_supplies_only_knows_that_one_holds_the_note(pool: PgPool) {
    let (world, purchase) = start(pool).await;
    let note = import(&world, NOTE).await;
    let id = created(&world, "/input-purchases", from_note(&purchase, &note)).await;
    let path = format!("/invoices/{note}");

    for (permissions, shown) in [
        (vec!["invoice:read", "purchase:read"], None),
        (
            vec!["invoice:read", "input_purchase:read"],
            Some(id.as_str()),
        ),
    ] {
        let key = world.key(&permissions).await;
        let (_, page) = world.call_with_key(&key, "GET", &path).await;

        let told = &page["data"]["input_purchase"];
        match shown {
            Some(id) => assert_eq!(told["id"], id, "{page}"),
            None => assert_eq!(*told, json!({ "hidden": true })),
        }
    }
}

/// The refusal of the draft and the one of the register, which writes nothing.
async fn refused(world: &World, purchase: &Value, note: &str) -> [Value; 2] {
    let draft = format!("/invoices/{note}/input-purchase-draft");
    let (_, draft) = world.call("GET", &draft, None).await;
    let (status, answer) = world
        .call("POST", "/input-purchases", Some(from_note(purchase, note)))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    let saved: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.input_purchase_fiscal_notes WHERE invoice_id = $1::uuid",
    )
    .bind(note)
    .fetch_one(&world.api.pool)
    .await
    .unwrap();
    assert_eq!(saved, 0);
    [draft, answer].map(|body| {
        let error = &body["error"];
        json!([error["code"], error["message"], error["ticket_id"]])
    })
}

#[sqlx::test]
async fn a_note_tied_to_a_ticket_registers_no_purchase_of_supplies(pool: PgPool) {
    let (world, purchase) = start(pool).await;
    let note = import(&world, NOTE).await;
    let ticket = ticket(&world, world.company_id()).await;
    let (tied, body) = tie(&world, &note, ticket).await;
    assert_eq!(tied, StatusCode::OK, "{body}");

    let [draft, register] = refused(&world, &purchase, &note).await;

    assert_eq!(register[0], "invoice_has_ticket");
    assert_eq!(register[2], ticket.to_string());
    assert_eq!(register, draft);
}

/// A transaction that holds the ticket's lock, as tying it, linking its note and sending it to the
/// stock do.
async fn holding(world: &World, ticket: Uuid) -> Transaction<'static, Postgres> {
    let mut tx = world.api.pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(fiscal::invoice_ticket_key(ticket))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx
}

/// Commits `first` only once `second`, running at the same time, waits for its lock.
async fn in_turn<T>(
    world: &World,
    first: Transaction<'static, Postgres>,
    second: impl Future<Output = T>,
) -> T {
    let committed = async {
        tokio::time::timeout(Duration::from_secs(30), async {
            while !sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM pg_locks
                 WHERE locktype = 'advisory' AND NOT granted
                   AND database = (SELECT oid FROM pg_database
                                   WHERE datname = current_database()))",
            )
            .fetch_one(&world.api.pool)
            .await
            .unwrap()
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("nobody waited for the ticket's lock");
        first.commit().await.unwrap();
    };
    tokio::join!(second, committed).0
}

async fn link_supplies(world: &World, note: &str, purchase: &str) -> (StatusCode, Value) {
    let link = json!({ "operation": "input_purchase", "operation_id": purchase });
    world
        .call("PATCH", &format!("/invoices/{note}"), Some(link))
        .await
}

/// The ticket undone in the stock, and a transaction that holds its lock and sends it there again.
async fn sent_again(world: &World, ticket: Uuid) -> Transaction<'static, Postgres> {
    let status = "UPDATE weighing.ticket_stock SET stock_status = $2 WHERE ticket_id = $1";
    sqlx::query(status)
        .bind(ticket)
        .bind("reverted")
        .execute(&world.api.pool)
        .await
        .unwrap();
    let mut tx = holding(world, ticket).await;
    sqlx::query(status)
        .bind(ticket)
        .bind("requested")
        .execute(&mut *tx)
        .await
        .unwrap();
    tx
}

#[sqlx::test]
async fn a_link_waits_for_the_ticket_sent_to_the_stock_and_is_refused(pool: PgPool) {
    let (world, purchase) = start(pool).await;
    let note = import(&world, NOTE).await;
    let ticket = ticket(&world, world.company_id()).await;
    let (tied, body) = tie(&world, &note, ticket).await;
    assert_eq!(tied, StatusCode::OK, "{body}");
    let id = created(&world, "/input-purchases", purchase).await;
    let sending = sent_again(&world, ticket).await;

    let (status, refused) = in_turn(&world, sending, link_supplies(&world, &note, &id)).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "invoice_has_ticket");
    assert_eq!(refused["error"]["ticket_id"], ticket.to_string());
    assert_eq!(page_of(&world, &note).await["operation"], Value::Null);
}

#[sqlx::test]
async fn a_tie_waits_for_the_ticket_sent_to_the_stock_and_is_refused(pool: PgPool) {
    let (world, purchase) = start(pool).await;
    let note = import(&world, NOTE).await;
    let ticket = ticket(&world, world.company_id()).await;
    let id = created(&world, "/input-purchases", from_note(&purchase, &note)).await;
    let sending = sent_again(&world, ticket).await;

    let (status, refused) = in_turn(&world, sending, tie(&world, &note, ticket)).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "invoice_has_purchase");
    assert_eq!(refused["error"]["input_purchase_id"], id);
    assert_eq!(page_of(&world, &note).await["ticket"], Value::Null);
}

#[sqlx::test]
async fn a_ticket_waits_for_the_link_of_its_note_and_stays_out_of_the_stock(pool: PgPool) {
    let (world, purchase) = start(pool).await;
    let note = import(&world, NOTE).await;
    let scale =
        NegativeStockWorld::of(&world.api, world.token.clone(), world.company.clone()).await;
    let joao = scale
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let id = scale
        .ticket("9301", "inbound", 30_000, ("15", "João", &joao))
        .await;
    let ticket: Uuid = id.parse().unwrap();
    let (tied, body) = tie(&world, &note, ticket).await;
    assert_eq!(tied, StatusCode::OK, "{body}");
    let supplies = created(&world, "/input-purchases", purchase).await;
    let mut link = holding(&world, ticket).await;
    sqlx::query(
        "INSERT INTO fiscal.invoice_operations (invoice_id, operation, operation_id)
         VALUES ($1::uuid, 'input_purchase', $2::uuid)",
    )
    .bind(&note)
    .bind(&supplies)
    .execute(&mut *link)
    .await
    .unwrap();

    in_turn(&world, link, scale.to_stock()).await;

    let kept = scale.get(&format!("/tickets/{id}")).await;
    assert_eq!(kept["data"]["stock_status"], "rejected", "{kept}");
    assert_eq!(kept["data"]["stock_rejection"], "ticket_note_has_purchase");
    assert_eq!(scale.balance_of(Some(&joao)).await, 0);
}

#[sqlx::test]
async fn weighing_hears_of_the_note_of_a_ticket_only_while_its_purchase_is_in_the_stock(
    pool: PgPool,
) {
    let (world, purchase) = start(pool).await;
    let company_id = world.company_id();
    let note = import(&world, NOTE).await;
    let ticket = ticket(&world, company_id).await;
    sqlx::query("UPDATE weighing.ticket_stock SET stock_status = 'reverted'")
        .execute(&world.api.pool)
        .await
        .unwrap();
    let supplies = FiscalNoteSupplies::new(&world.api.pool);
    let heard = |company_id| weighing::NoteSupplies::note_of(&supplies, company_id, ticket);

    let untied = heard(company_id).await.unwrap();
    let (tied, body) = tie(&world, &note, ticket).await;
    assert_eq!(tied, StatusCode::OK, "{body}");
    let without_purchase = heard(company_id).await.unwrap();
    let id = created(&world, "/input-purchases", purchase).await;
    let link = json!({ "operation": "input_purchase", "operation_id": id });
    let (linked, body) = world
        .call("PATCH", &format!("/invoices/{note}"), Some(link))
        .await;
    assert_eq!(linked, StatusCode::OK, "{body}");
    let in_stock = heard(company_id).await.unwrap();
    let another_company = heard(Uuid::now_v7()).await.unwrap();
    mark(&world, &id, "reverted").await;
    let reverted = heard(company_id).await.unwrap();
    mark(&world, &id, "canceled").await;
    let canceled = heard(company_id).await.unwrap();

    let number = page_of(&world, &note).await["number"]
        .as_str()
        .unwrap()
        .to_string();
    let id = note.parse().unwrap();
    assert_eq!(in_stock, Some(weighing::TicketNote { id, number }));
    for nothing in [
        untied,
        without_purchase,
        another_company,
        reverted,
        canceled,
    ] {
        assert_eq!(nothing, None);
    }
}

fn item(cfop: &str) -> String {
    format!(r#"<det nItem="1"><prod><CFOP>{cfop}</CFOP></prod></det>"#)
}

/// The note of the whole value of a sale for future delivery.
async fn sale_of(world: &World, number: u32, total: &str) -> String {
    let key = access_key(number);
    world
        .import(&key, &note_xml_of(&key, total, &item("5922")))
        .await
}

/// The note of one of its deliveries, which names the sale's or none.
async fn trip_of(world: &World, number: u32, total: &str, sale: Option<u32>) -> String {
    let key = access_key(number);
    let named = sale.map_or_else(String::new, |sale| {
        format!(
            "<NFref><refNFe>{}</refNFe></NFref>",
            access_key(sale).as_str()
        )
    });
    let xml = String::from_utf8(note_xml_of(&key, total, &item("5117")))
        .unwrap()
        .replace("</ide>", &format!("<finNFe>1</finNFe>{named}</ide>"));
    world.import(&key, xml.as_bytes()).await
}

/// The purchase from this note, of this amount in cents.
fn of_amount(purchase: &Value, note: &str, amount: i64) -> Value {
    let mut body = from_note(purchase, note);
    body["items"][0]["cost"] = json!(amount);
    body["installments"][0]["amount"] = json!(amount);
    body
}

#[sqlx::test]
async fn the_note_of_a_sale_asks_while_a_trip_that_names_it_is_in_a_purchase(pool: PgPool) {
    let (world, purchase) = start(pool).await;
    let sale = sale_of(&world, SALE, "30000.00").await;
    let trip = trip_of(&world, NOTE, "5000.00", Some(SALE)).await;
    let whole = of_amount(&purchase, &sale, 3_000_000);
    let draft = format!("/invoices/{sale}/input-purchase-draft");
    let bought = created(
        &world,
        "/input-purchases",
        of_amount(&purchase, &trip, 500_000),
    )
    .await;

    let (_, opened) = world.call("GET", &draft, None).await;
    let (status, asked) = world
        .call("POST", "/input-purchases", Some(whole.clone()))
        .await;
    mark(&world, &bought, "canceled").await;
    let (_, freed) = world.call("GET", &draft, None).await;

    assert_eq!(
        opened["data"]["trips_in_purchases"],
        json!([{ "note_number": "5120", "purchase_kind": "input_purchase",
            "purchase_id": bought, "purchased_on": "2026-10-02" }])
    );
    assert_eq!(status, StatusCode::CONFLICT, "{asked}");
    assert_eq!(asked["error"]["code"], "possible_duplicate_title");
    assert_eq!(
        asked["error"]["registered"],
        json!([{ "kind": "input_purchase", "id": bought,
            "label": "Compra de insumos de 02/10/2026", "date": "2026-10-02",
            "amount": 500_000, "reason": "sale_trip" }])
    );
    assert_eq!(freed["data"]["trips_in_purchases"], json!([]));
    created(&world, "/input-purchases", whole).await;
}

#[sqlx::test]
async fn a_trip_whose_note_was_removed_still_asks_while_its_purchase_is_in_force(pool: PgPool) {
    let (world, purchase) = start(pool).await;
    let sale = sale_of(&world, SALE, "30000.00").await;
    let trip = trip_of(&world, NOTE, "5000.00", Some(SALE)).await;
    let bought = created(
        &world,
        "/input-purchases",
        of_amount(&purchase, &trip, 500_000),
    )
    .await;
    remove(&world, &trip).await;

    let draft = format!("/invoices/{sale}/input-purchase-draft");
    let (_, draft) = world.call("GET", &draft, None).await;
    let whole = of_amount(&purchase, &sale, 3_000_000);
    let (status, asked) = world.call("POST", "/input-purchases", Some(whole)).await;
    let (_, listed) = world.call("GET", "/invoices", None).await;

    assert_eq!(
        draft["data"]["trips_in_purchases"][0]["purchase_id"],
        bought
    );
    assert_eq!(status, StatusCode::CONFLICT, "{asked}");
    assert_eq!(asked["error"]["registered"][0]["id"], bought);
    assert_eq!(listed["meta"]["total"], 1);
    assert_eq!(listed["data"][0]["id"], sale);
}

#[sqlx::test]
async fn a_sale_registers_after_its_trip_once_confirmed(pool: PgPool) {
    let (world, purchase) = start(pool).await;
    let sale = sale_of(&world, SALE, "30000.00").await;
    let trip = trip_of(&world, NOTE, "5000.00", Some(SALE)).await;
    created(
        &world,
        "/input-purchases",
        of_amount(&purchase, &trip, 500_000),
    )
    .await;

    let mut whole = of_amount(&purchase, &sale, 3_000_000);
    whole["confirm_duplicate"] = json!(true);

    created(&world, "/input-purchases", whole).await;
}

#[sqlx::test]
async fn a_trip_that_names_no_note_stays_apart_from_the_sale(pool: PgPool) {
    let (world, purchase) = start(pool).await;
    let sale = sale_of(&world, SALE, "30000.00").await;
    let trip = trip_of(&world, NOTE, "5000.00", None).await;
    created(
        &world,
        "/input-purchases",
        of_amount(&purchase, &trip, 500_000),
    )
    .await;

    let (_, draft) = world
        .call(
            "GET",
            &format!("/invoices/{sale}/input-purchase-draft"),
            None,
        )
        .await;

    assert_eq!(draft["data"]["trips_in_purchases"], json!([]));
    created(
        &world,
        "/input-purchases",
        of_amount(&purchase, &sale, 3_000_000),
    )
    .await;
}

/// Returns once this many connections wait for a lock.
async fn waited_by(world: &World, connections: i64) {
    tokio::time::timeout(Duration::from_secs(30), async {
        while sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM pg_locks
             WHERE locktype = 'advisory' AND NOT granted
               AND database = (SELECT oid FROM pg_database WHERE datname = current_database())",
        )
        .fetch_one(&world.api.pool)
        .await
        .unwrap()
            < connections
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("nobody waited for the sale's lock");
}

/// Both registers past their first checks, waiting for the lock of this sale's note, which goes to
/// `first` and then to `second`.
async fn at_once(
    world: &World,
    sale: u32,
    first: Value,
    second: Value,
) -> [(StatusCode, Value); 2] {
    let mut held = world.api.pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!(
            "nfe-sale:{}:{}",
            world.company_id(),
            access_key(sale).as_str()
        ))
        .execute(&mut *held)
        .await
        .unwrap();
    let second = async {
        waited_by(world, 1).await;
        world.call("POST", "/input-purchases", Some(second)).await
    };
    let released = async {
        waited_by(world, 2).await;
        held.commit().await.unwrap();
    };
    let first = world.call("POST", "/input-purchases", Some(first));
    let (first, second, ()) = tokio::join!(first, second, released);
    [first, second]
}

#[sqlx::test]
async fn of_a_sale_and_its_trip_registered_at_once_the_second_is_stopped(pool: PgPool) {
    let (world, purchase) = start(pool).await;
    for (trip_first, sale_number, totals, amounts, refusal) in [
        (
            true,
            SALE,
            ["30000.00", "5000.00"],
            [3_000_000, 500_000],
            (StatusCode::CONFLICT, "possible_duplicate_title"),
        ),
        (
            false,
            SALE + 1,
            ["40000.00", "6000.00"],
            [4_000_000, 600_000],
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                "invoice_sale_has_purchase",
            ),
        ),
    ] {
        let trip_number = sale_number + 1_000;
        let sale = sale_of(&world, sale_number, totals[0]).await;
        let trip = trip_of(&world, trip_number, totals[1], Some(sale_number)).await;
        let sale = of_amount(&purchase, &sale, amounts[0]);
        let trip = of_amount(&purchase, &trip, amounts[1]);
        let (first, second) = if trip_first {
            (trip, sale)
        } else {
            (sale, trip)
        };

        let [(saved, first), (stopped, second)] = at_once(&world, sale_number, first, second).await;

        assert_eq!(saved, StatusCode::CREATED, "{first}");
        assert_eq!(stopped, refusal.0, "{second}");
        assert_eq!(second["error"]["code"], refusal.1);
    }
}

#[sqlx::test]
async fn a_trip_registers_no_purchase_while_its_sale_is_in_one(pool: PgPool) {
    let (world, purchase) = start(pool).await;
    let sale = sale_of(&world, SALE, "30000.00").await;
    let trip = trip_of(&world, NOTE, "5000.00", Some(SALE)).await;
    created(&world, "/input-purchases", from_note(&purchase, &sale)).await;

    let [draft, register] = refused(&world, &purchase, &trip).await;

    assert_eq!(register[0], "invoice_sale_has_purchase");
    assert_eq!(register, draft);
}
