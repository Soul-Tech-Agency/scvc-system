//! #107: a purchase that waits, received, undone, closed and reopened through the real queue. The
//! register refuses one while the switch is off, so it is registered as any other and then made to
//! wait by hand, before the stock hears of it.

use super::*;

const FREIGHT: i64 = 10_000;

/// So many days ago.
fn day(ago: u64) -> String {
    (chrono::Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive()
        - chrono::Days::new(ago))
    .to_string()
}

struct Waiting {
    world: World,
    request: String,
    product: String,
    purchase: String,
}

impl Waiting {
    /// Three units for R$ 1.000,00, and R$ 100,00 to a carrier: R$ 1.100,00 in the stock.
    async fn start(pool: PgPool) -> Self {
        let world = World::start(pool).await;
        let request = world.bought().await;
        let carrier = world
            .created(
                "/partners",
                json!({ "name": "José Fretes", "phone": "(14) 98888-7778",
                    "document": "529.982.247-25", "types": ["carrier"] }),
            )
            .await;
        let product = world
            .created(
                "/products",
                json!({ "name": "Cimento", "category": "other", "unit": "unit" }),
            )
            .await;
        let purchase = world
            .created(
                "/input-purchases",
                json!({ "supplier_id": world.supplier, "purchased_on": day(10),
                    "category_id": world.category, "purchase_request_id": request,
                    "items": [{ "product_id": product, "quantity": 3, "cost": TOTAL }],
                    "installments": [{ "due_on": today(), "amount": TOTAL }],
                    "freight": { "value": FREIGHT, "carrier_id": carrier, "due_on": today() } }),
            )
            .await;
        let unheard =
            sqlx::query("DELETE FROM outbox.events WHERE event_type = 'InputPurchaseRegistered'")
                .execute(&world.api.pool)
                .await
                .unwrap();
        assert_eq!(unheard.rows_affected(), 1);
        sqlx::query("UPDATE finance.input_purchases SET awaits_delivery = true")
            .execute(&world.api.pool)
            .await
            .unwrap();
        world.api.dispatcher.deliver_pending().await;
        Self {
            world,
            request,
            product,
            purchase,
        }
    }

    async fn read(&self) -> Value {
        self.world
            .ok("GET", &format!("/input-purchases/{}", self.purchase), None)
            .await
    }

    /// Sends an act on the purchase with the version it has now, and leaves its events queued.
    async fn act(&self, path: &str, mut body: Value) -> (StatusCode, Value) {
        body["version"] = self.read().await["version"].clone();
        self.world
            .call(
                "POST",
                &format!("/input-purchases/{}/{path}", self.purchase),
                Some(body),
            )
            .await
    }

    async fn receive(&self, quantity: i64, ago: u64) -> (StatusCode, Value) {
        self.act(
            "receipts",
            json!({ "received_on": day(ago), "items": [{ "line": 1, "quantity": quantity }] }),
        )
        .await
    }

    /// The id of the receipt, once the stock has its goods.
    async fn received(&self, quantity: i64, ago: u64) -> String {
        let (status, answer) = self.receive(quantity, ago).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        self.world.api.dispatcher.deliver_pending().await;
        answer["data"]["receipts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|receipt| receipt["received_on"] == day(ago))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    /// Undoes, from the entry of this receipt, only it or the whole purchase.
    async fn undo(&self, receipt: &str, scope: &str, reason: &str) {
        let entry: Uuid = sqlx::query_scalar(
            "SELECT id FROM inventory.movements
             WHERE origin = 'input_purchase' AND input_receipt_id = $1::uuid",
        )
        .bind(receipt)
        .fetch_one(&self.world.api.pool)
        .await
        .unwrap();
        self.world
            .ok(
                "POST",
                &format!("/movements/{entry}/reverse"),
                Some(json!({ "scope": scope, "reason": reason })),
            )
            .await;
        self.world.api.dispatcher.deliver_pending().await;
    }

    /// The quantity and the cost in the stock.
    async fn stock(&self) -> (i64, i64) {
        sqlx::query_as(
            "SELECT COALESCE(sum(quantity), 0)::bigint, COALESCE(sum(value), 0)::bigint
             FROM inventory.stock_balances WHERE product_id = $1::uuid",
        )
        .bind(&self.product)
        .fetch_one(&self.world.api.pool)
        .await
        .unwrap()
    }

    /// The delivery, with the quantity and the cost still to come.
    async fn missing(&self) -> (Value, Value, Value) {
        let purchase = self.read().await;
        let item = &purchase["items"][0];
        (
            purchase["delivery"].clone(),
            item["missing_quantity"].clone(),
            item["missing_cost"].clone(),
        )
    }

    /// The bill of the supplier, the one of the carrier, whether the freight stands, and whether
    /// the purchase request has its expense. The amounts of the bills never change.
    async fn bills(&self) -> (Value, Value, bool, Value) {
        let mut status = Vec::new();
        for (origin, amount) in [("input_purchase", TOTAL), ("freight", FREIGHT)] {
            let title: Uuid = sqlx::query_scalar("SELECT id FROM finance.titles WHERE origin = $1")
                .bind(origin)
                .fetch_one(&self.world.api.pool)
                .await
                .unwrap();
            let title = self
                .world
                .ok("GET", &format!("/titles/{title}"), None)
                .await;
            assert_eq!(title["amount"], amount, "{origin}");
            status.push(title["status"].clone());
        }
        let freight: bool = sqlx::query_scalar("SELECT deleted_at IS NULL FROM finance.freights")
            .fetch_one(&self.world.api.pool)
            .await
            .unwrap();
        let expense = self.world.expense(&self.request).await["recorded"].clone();
        let carrier = status.remove(1);
        (status.remove(0), carrier, freight, expense)
    }
}

fn state(delivery: &str, quantity: i64, cost: i64) -> (Value, Value, Value) {
    (json!(delivery), json!(quantity), json!(cost))
}

#[sqlx::test]
async fn a_purchase_that_waits_goes_through_its_parts_to_the_cent(pool: PgPool) {
    let waiting = Waiting::start(pool).await;
    let standing = (json!("open"), json!("open"), true, json!(true));
    assert_eq!(waiting.stock().await, (0, 0));
    assert_eq!(waiting.missing().await, state("awaiting", 3, 110_000));
    assert_eq!(waiting.bills().await, standing);

    let first = waiting.received(1, 5).await;
    assert_eq!(waiting.stock().await, (1, 36_666));
    let second = waiting.received(1, 3).await;
    assert_eq!(waiting.stock().await, (2, 73_332));
    assert_eq!(waiting.missing().await, state("partial", 1, 36_668));

    waiting.undo(&second, "receipt", "Veio trocado").await;
    assert_eq!(waiting.stock().await, (1, 36_666));
    assert_eq!(waiting.missing().await, state("partial", 2, 73_334));
    let undone = waiting.read().await["receipts"][1]["undone"].clone();
    assert_eq!(undone["reason"], "Veio trocado");
    assert_eq!(waiting.bills().await, standing);

    let (status, closed) = waiting
        .act(
            "closings",
            json!({ "lines": [1], "reason": "Não tem mais" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{closed}");
    waiting.world.api.dispatcher.deliver_pending().await;
    let closing = &closed["data"]["closings"][0];
    assert_eq!(closing["quantity"], 2);
    assert_eq!(closing["cost"], 73_334);
    assert_eq!(waiting.stock().await, (1, 36_666));
    assert_eq!(
        waiting.missing().await,
        state("received_with_difference", 0, 0)
    );
    assert_eq!(waiting.bills().await, standing);
    let (_, refused) = waiting.receive(2, 0).await;
    assert_eq!(refused["error"]["code"], "input_item_closed", "{refused}");

    let path = format!("closings/{}/reopen", closing["id"].as_str().unwrap());
    let (status, reopened) = waiting
        .act(&path, json!({ "reason": "Achou o resto" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{reopened}");
    assert_eq!(waiting.missing().await, state("partial", 2, 73_334));
    waiting.received(2, 0).await;
    assert_eq!(waiting.stock().await, (3, 110_000));
    assert_eq!(waiting.missing().await, state("received", 0, 0));
    let days: Vec<String> = sqlx::query_scalar(
        "SELECT (occurred_at AT TIME ZONE 'America/Sao_Paulo')::date::text
         FROM inventory.movements WHERE origin = 'input_purchase' ORDER BY occurred_at",
    )
    .fetch_all(&waiting.world.api.pool)
    .await
    .unwrap();
    assert_eq!(days, [day(5), day(3), day(0)]);

    waiting.undo(&first, "purchase", "Compra em dobro").await;
    assert_eq!(waiting.stock().await, (0, 0));
    let purchase = waiting.read().await;
    assert_eq!(purchase["status"], "canceled");
    assert_eq!(purchase["undone"]["reason"], "Compra em dobro");
    assert_eq!(
        waiting.bills().await,
        (json!("reversed"), json!("reversed"), false, json!(false))
    );
}

#[sqlx::test]
async fn a_product_deleted_for_good_on_the_way_undoes_its_receipt_and_the_rest_can_be_closed(
    pool: PgPool,
) {
    let waiting = Waiting::start(pool).await;
    let (status, received) = waiting.receive(1, 0).await;
    assert_eq!(status, StatusCode::CREATED, "{received}");
    waiting
        .world
        .ok(
            "POST",
            &format!("/products/{}/purge", waiting.product),
            None,
        )
        .await;

    waiting.world.api.dispatcher.deliver_pending().await;

    let undone = waiting.read().await["receipts"][0]["undone"].clone();
    assert_eq!(
        undone["reason"],
        "O estoque não pôde dar entrada neste recebimento."
    );
    assert_eq!(waiting.missing().await, state("awaiting", 3, 110_000));
    assert_eq!(waiting.stock().await, (0, 0));
    let (status, closed) = waiting
        .act(
            "closings",
            json!({ "lines": [1], "reason": "Não tem mais" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{closed}");
    assert_eq!(waiting.missing().await, state("not_received", 0, 0));
    assert_eq!(waiting.bills().await.0, "open");
}
