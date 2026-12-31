use shared_kernel::events::{EventEnvelope, PurchaseRequestExpenseChanged};
use shared_kernel::{Caller, outbox};

use super::*;

mod input_receipts;

const TOTAL: i64 = 100_000;

struct World {
    api: Running,
    session: String,
    company: String,
    account: String,
    category: String,
    supplier: String,
}

fn today() -> String {
    chrono::Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive()
        .to_string()
}

impl World {
    async fn start(pool: PgPool) -> Self {
        let api = Running::start(pool).await;
        let session = api.sign_up_and_log_in().await;
        let company = api.company_of(&session).await;
        let mut world = Self {
            api,
            session,
            company,
            account: String::new(),
            category: String::new(),
            supplier: String::new(),
        };
        world.account = world
            .created(
                "/accounts",
                json!({ "name": "Caixa", "kind": "cash", "opening_balance": 10_000_000,
                    "opening_on": "2026-01-01" }),
            )
            .await;
        world.category = world
            .created("/categories", json!({ "name": "Obras", "kind": "expense" }))
            .await;
        world.supplier = world
            .created(
                "/partners",
                json!({ "name": "Loja B", "phone": "(14) 98888-7777",
                    "document": "111.444.777-35", "types": ["supplier"] }),
            )
            .await;
        world
    }

    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let (status, _, answer) = self
            .api
            .call(method, path, Some(&self.session), Some(&self.company), body)
            .await;
        (status, answer)
    }

    async fn ok(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let (status, answer) = self.call(method, path, body).await;
        assert!(status.is_success(), "{method} {path} {status} {answer}");
        answer["data"].clone()
    }

    async fn created(&self, path: &str, body: Value) -> String {
        self.ok("POST", path, Some(body)).await["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    async fn bought(&self) -> String {
        let id = self
            .created(
                "/purchase-requests",
                json!({ "item": "Cimento", "quantity": "10", "unit": "bag", "requested_by": "Ana" }),
            )
            .await;
        self.ok(
            "POST",
            &format!("/purchase-requests/{id}/buy"),
            Some(json!({ "store_name": "Loja B", "amount": TOTAL, "bought_by": "Ana" })),
        )
        .await;
        id
    }

    /// The purchase, its account and its entry in the stock.
    async fn input_purchase(&self) -> (String, String, Uuid) {
        let product = self
            .created(
                "/products",
                json!({ "name": "Cimento", "category": "other", "unit": "unit" }),
            )
            .await;
        let purchase = self
            .created(
                "/input-purchases",
                json!({ "supplier_id": self.supplier, "purchased_on": today(),
                    "category_id": self.category,
                    "items": [{ "product_id": product, "quantity": 10, "cost": TOTAL }],
                    "installments": [{ "due_on": today(), "amount": TOTAL }] }),
            )
            .await;
        let entry = self
            .api
            .after_delivery("SELECT id FROM inventory.movements")
            .await;
        let title: Uuid = sqlx::query_scalar(
            "SELECT id FROM finance.titles WHERE origin = 'input_purchase' AND origin_id = $1::uuid",
        )
        .bind(&purchase)
        .fetch_one(&self.api.pool)
        .await
        .unwrap();
        (purchase, title.to_string(), entry)
    }

    async fn payable(&self) -> String {
        self.created(
            "/titles",
            json!({ "kind": "payable", "description": "Cimento", "category_id": self.category,
                "installments": [{ "due_on": today(), "amount": TOTAL }] }),
        )
        .await
    }

    fn payable_of(&self, request: &str, amount: i64) -> Value {
        json!({ "kind": "payable", "description": "Cimento", "category_id": self.category,
            "purchase_request_id": request,
            "installments": [{ "due_on": today(), "amount": amount }] })
    }

    async fn tell(&self, request: &str, origin: &str, origin_id: &str, recorded: bool) {
        let event = EventEnvelope::new(
            &Caller::system(None),
            &PurchaseRequestExpenseChanged {
                company_id: self.company.parse().unwrap(),
                purchase_request_id: request.parse().unwrap(),
                origin: origin.to_string(),
                origin_id: origin_id.parse().unwrap(),
                amount: TOTAL,
                recorded,
            },
        );
        let mut conn = self.api.pool.acquire().await.unwrap();
        outbox::enqueue_events(&mut conn, &[event]).await.unwrap();
        drop(conn);
        self.api.dispatcher.deliver_pending().await;
    }

    async fn pay(&self, title: &str, amount: i64) {
        self.created(
            "/settlements",
            json!({ "title_id": title, "installment_number": 1, "account_id": self.account,
                "amount": amount, "settled_on": today() }),
        )
        .await;
    }

    async fn forgive(&self, title: &str, amount: i64) {
        let version = self.ok("GET", &format!("/titles/{title}"), None).await["version"].clone();
        let mut body = json!({ "amount": amount, "settled_on": today(),
            "reason": "Combinado com a loja.", "version": version });
        let path = format!("/titles/{title}/not-charged");
        let preview = self
            .ok("POST", &format!("{path}/preview"), Some(body.clone()))
            .await;
        body["preview_token"] = preview["preview_token"].clone();
        self.ok("POST", &path, Some(body)).await;
    }

    async fn expense(&self, request: &str) -> Value {
        let read = self
            .ok("GET", &format!("/purchase-requests/{request}"), None)
            .await["expense"]
            .clone();
        let listed = self.ok("GET", "/purchase-requests", None).await;
        let listed = listed
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == request)
            .unwrap();
        assert_eq!(listed["expense"], read);
        read
    }
}

#[sqlx::test]
async fn ac14c_the_expense_follows_its_account_until_it_is_fully_paid(pool: PgPool) {
    let world = World::start(pool).await;
    let request = world.bought().await;
    let title = world.payable().await;
    world.tell(&request, "title", &title, true).await;

    let open = world.expense(&request).await;
    world.pay(&title, 40_000).await;
    let partial = world.expense(&request).await;
    world.pay(&title, 60_000).await;
    let paid = world.expense(&request).await;

    assert_eq!(
        open,
        json!({ "origin": "title", "origin_id": title, "amount": TOTAL, "recorded": true,
            "payment": "open" })
    );
    assert_eq!(partial["payment"], "partial");
    assert_eq!(paid["payment"], "paid");
}

#[sqlx::test]
async fn ac14c_what_was_forgiven_does_not_count_as_paid(pool: PgPool) {
    let world = World::start(pool).await;
    let (part, whole) = (world.bought().await, world.bought().await);
    let (part_title, whole_title) = (world.payable().await, world.payable().await);
    world.tell(&part, "title", &part_title, true).await;
    world.tell(&whole, "title", &whole_title, true).await;

    world.pay(&part_title, 90_000).await;
    world.forgive(&part_title, 10_000).await;
    world.forgive(&whole_title, TOTAL).await;

    assert_eq!(world.expense(&part).await["payment"], "partial");
    assert_eq!(world.expense(&whole).await["payment"], "open");
}

#[sqlx::test]
async fn ac14c_a_removed_account_has_no_payment_and_the_undone_expense_stays_undone(pool: PgPool) {
    let world = World::start(pool).await;
    let request = world.bought().await;
    let title = world.payable().await;
    world.tell(&request, "title", &title, true).await;

    let (status, answer) = world
        .call("DELETE", &format!("/titles/{title}"), None)
        .await;
    assert!(status.is_success(), "{answer}");
    let removed = world.expense(&request).await;
    world.tell(&request, "title", &title, false).await;
    let undone = world.expense(&request).await;

    assert_eq!(removed["recorded"], true);
    assert_eq!(removed["payment"], Value::Null);
    assert_eq!(undone["recorded"], false);
    assert_eq!(undone["payment"], Value::Null);
}

#[sqlx::test]
async fn ac14c_an_input_purchase_paid_between_its_reversal_and_the_answer_keeps_the_account(
    pool: PgPool,
) {
    let world = World::start(pool).await;
    let request = world.bought().await;
    let (purchase, title, entry) = world.input_purchase().await;
    world
        .tell(&request, "input_purchase", &purchase, true)
        .await;
    let open = world.expense(&request).await;

    world
        .ok("POST", &format!("/movements/{entry}/reverse"), None)
        .await;
    world.pay(&title, 25_000).await;
    let status: String = world
        .api
        .after_delivery("SELECT status FROM finance.input_purchases")
        .await;

    assert_eq!(open["payment"], "open");
    assert_eq!(status, "reverted");
    let reverted = world.expense(&request).await;
    assert_eq!(reverted["origin"], "input_purchase");
    assert_eq!(reverted["payment"], "partial");
}

#[sqlx::test]
async fn a_paid_input_purchase_is_undone_only_after_its_payment_is_reversed(pool: PgPool) {
    let world = World::start(pool).await;
    let (_, title, entry) = world.input_purchase().await;
    let settlement = world
        .created(
            "/settlements",
            json!({ "title_id": title, "installment_number": 1, "account_id": world.account,
                "amount": 25_000, "settled_on": today() }),
        )
        .await;
    let reverse = format!("/movements/{entry}/reverse");

    let (status, refused) = world.call("POST", &reverse, None).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "title_has_settlements");
    assert_eq!(
        refused["error"]["details"],
        json!([{ "path": "title_id", "message": title },
            { "path": "title_kind", "message": "payable" }])
    );
    let written: i64 = world
        .api
        .after_delivery("SELECT count(*) FROM inventory.movements")
        .await;
    assert_eq!(written, 1);

    world
        .ok(
            "DELETE",
            &format!("/settlements/{settlement}"),
            Some(json!({ "reason": "Pagamento devolvido." })),
        )
        .await;
    world.ok("POST", &reverse, None).await;
    let status: String = world
        .api
        .after_delivery(
            "SELECT status || ' ' || (undone_at IS NOT NULL AND undo_reason IS NULL)
             FROM finance.input_purchases",
        )
        .await;
    assert_eq!(status, "canceled true");
}

/// The receipt is written by hand: finance registers none yet.
#[sqlx::test]
async fn one_receipt_of_a_paid_input_purchase_goes_back_and_the_whole_does_not(pool: PgPool) {
    let world = World::start(pool).await;
    let (purchase, title, entry) = world.input_purchase().await;
    let receipt = Uuid::now_v7();
    for statement in [
        "UPDATE inventory.movements SET input_receipt_id = $1
         WHERE input_receipt_id IS NULL AND $2::uuid IS NOT NULL",
        "WITH waiting AS (
           UPDATE finance.input_purchases SET awaits_delivery = true WHERE id = $2
           RETURNING id, company_id)
         INSERT INTO finance.input_receipts
           (id, company_id, input_purchase_id, received_on, received_by, created_at)
         SELECT $1, company_id, id, current_date, $1, now() FROM waiting",
        "INSERT INTO finance.input_receipt_items
           (input_receipt_id, input_purchase_id, line, quantity, excess, cost)
         SELECT $1, input_purchase_id, line, quantity, 0, 0
         FROM finance.input_purchase_items WHERE input_purchase_id = $2",
    ] {
        sqlx::query(statement)
            .bind(receipt)
            .bind(purchase.parse::<Uuid>().unwrap())
            .execute(&world.api.pool)
            .await
            .unwrap();
    }
    world.pay(&title, 25_000).await;
    let reverse = format!("/movements/{entry}/reverse");
    let undo = |scope: &str| Some(json!({ "scope": scope, "reason": "Nota trocada" }));

    let (_, whole) = world.call("POST", &reverse, undo("purchase")).await;
    let (status, one) = world.call("POST", &reverse, undo("receipt")).await;

    assert_eq!(whole["error"]["code"], "title_has_settlements");
    assert_eq!(status, StatusCode::OK, "{one}");
    let kept: String = world
        .api
        .after_delivery(
            "SELECT p.status || ' ' || r.undo_reason
             FROM finance.input_purchases p
             JOIN finance.input_receipts r ON r.input_purchase_id = p.id",
        )
        .await;
    assert_eq!(kept, "registered Nota trocada");
}

#[sqlx::test]
async fn a_purchase_redone_after_it_was_read_refuses_the_expense_of_the_old_value(pool: PgPool) {
    let world = World::start(pool).await;
    let request = world.bought().await;
    let path = format!("/purchase-requests/{request}");
    let seen = world.ok("GET", &path, None).await["version"].clone();
    let payable = |amount: i64, version: &Value| {
        let mut body = world.payable_of(&request, amount);
        body["purchase_request_version"] = version.clone();
        body
    };

    world
        .ok("POST", &format!("{path}/undo-buy"), Some(json!({})))
        .await;
    world
        .ok(
            "POST",
            &format!("{path}/buy"),
            Some(json!({ "store_name": "Loja C", "amount": 2 * TOTAL, "bought_by": "Ana" })),
        )
        .await;
    let (status, refused) = world
        .call("POST", "/titles", Some(payable(TOTAL, &seen)))
        .await;
    let now = world.ok("GET", &path, None).await["version"].clone();
    let title = world
        .ok("POST", "/titles", Some(payable(2 * TOTAL, &now)))
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "purchase_request_changed");
    assert_eq!(title["purchase_request_id"], request.as_str());
}

#[sqlx::test]
async fn a_payable_naming_the_request_is_its_expense_from_the_register_to_the_last_payment(
    pool: PgPool,
) {
    let world = World::start(pool).await;
    let request = world.bought().await;

    let title = world
        .ok("POST", "/titles", Some(world.payable_of(&request, TOTAL)))
        .await;
    world.api.dispatcher.deliver_pending().await;
    let id = title["id"].as_str().unwrap();
    let open = world.expense(&request).await;
    let (status, refused) = world
        .call("POST", "/titles", Some(world.payable_of(&request, TOTAL)))
        .await;
    world.pay(id, 40_000).await;
    let partial = world.expense(&request).await;
    world.pay(id, 60_000).await;
    let paid = world.expense(&request).await;

    let number = world
        .ok("GET", &format!("/purchase-requests/{request}"), None)
        .await["number"]
        .clone();
    assert_eq!(title["purchase_request_id"], request.as_str());
    assert_eq!(title["purchase_request_number"], number);
    assert_eq!(
        open,
        json!({ "origin": "title", "origin_id": id, "amount": TOTAL, "recorded": true,
            "payment": "open" })
    );
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "purchase_request_has_expense");
    assert_eq!(partial["payment"], "partial");
    assert_eq!(paid["payment"], "paid");
}

#[sqlx::test]
async fn an_input_purchase_naming_the_request_is_its_expense_from_the_register_to_the_last_payment(
    pool: PgPool,
) {
    let world = World::start(pool).await;
    let request = world.bought().await;
    let product = world
        .created(
            "/products",
            json!({ "name": "Cimento", "category": "other", "unit": "unit" }),
        )
        .await;

    let purchase = world
        .ok(
            "POST",
            "/input-purchases",
            Some(
                json!({ "supplier_id": world.supplier, "purchased_on": today(),
                "category_id": world.category, "purchase_request_id": request,
                "items": [{ "product_id": product, "quantity": 10, "cost": TOTAL }],
                "installments": [{ "due_on": today(), "amount": TOTAL }] }),
            ),
        )
        .await;
    world.api.dispatcher.deliver_pending().await;
    let open = world.expense(&request).await;
    let title: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.titles WHERE origin = 'input_purchase' AND origin_id = $1::uuid",
    )
    .bind(purchase["id"].as_str().unwrap())
    .fetch_one(&world.api.pool)
    .await
    .unwrap();
    world.pay(&title.to_string(), 40_000).await;
    let partial = world.expense(&request).await;
    world.pay(&title.to_string(), 60_000).await;
    let paid = world.expense(&request).await;

    assert_eq!(purchase["purchase_request_id"], request.as_str());
    assert_eq!(
        open,
        json!({ "origin": "input_purchase", "origin_id": purchase["id"], "amount": TOTAL,
            "recorded": true, "payment": "open" })
    );
    assert_eq!(partial["payment"], "partial");
    assert_eq!(paid["payment"], "paid");
}

#[sqlx::test]
async fn the_request_follows_a_new_total_and_a_removed_payable_until_another_expense(pool: PgPool) {
    let world = World::start(pool).await;
    let request = world.bought().await;
    let title = world
        .created("/titles", world.payable_of(&request, TOTAL))
        .await;
    world.api.dispatcher.deliver_pending().await;

    world
        .ok(
            "PATCH",
            &format!("/titles/{title}"),
            Some(json!({ "installments": [{ "due_on": today(), "amount": 120_000 }] })),
        )
        .await;
    world.api.dispatcher.deliver_pending().await;
    let changed = world.expense(&request).await;
    world.ok("DELETE", &format!("/titles/{title}"), None).await;
    world.api.dispatcher.deliver_pending().await;
    let undone = world.expense(&request).await;
    let another = world
        .created("/titles", world.payable_of(&request, 90_000))
        .await;
    world.api.dispatcher.deliver_pending().await;
    let recorded = world.expense(&request).await;

    assert_eq!(changed["amount"], 120_000);
    assert_eq!(undone["recorded"], false);
    assert_eq!(recorded["origin_id"], another.as_str());
    assert_eq!(recorded["amount"], 90_000);
    assert_eq!(recorded["recorded"], true);
}

#[sqlx::test]
async fn ac14c_an_account_of_another_company_is_never_read(pool: PgPool) {
    let mut world = World::start(pool).await;
    let foreign = world.payable().await;
    let (status, _, other) = world
        .api
        .call(
            "POST",
            "/companies",
            Some(&world.session),
            None,
            Some(
                json!({ "name": "Fazenda Boa Vista", "document": "11.444.777/0001-61",
                "kind": "farm" }),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{other}");
    world.company = other["data"]["id"].as_str().unwrap().to_string();
    let request = world.bought().await;

    world.tell(&request, "title", &foreign, true).await;

    let expense = world.expense(&request).await;
    assert_eq!(expense["recorded"], true);
    assert_eq!(expense["payment"], Value::Null);
}

#[sqlx::test]
async fn ac14c_interest_does_not_count_and_a_discount_does(pool: PgPool) {
    let world = World::start(pool).await;
    let (late, early) = (world.bought().await, world.bought().await);
    let (late_title, early_title) = (world.payable().await, world.payable().await);
    world.tell(&late, "title", &late_title, true).await;
    world.tell(&early, "title", &early_title, true).await;

    for (title, amount, interest, discount) in [
        (&late_title, 40_000, 90_000, 0),
        (&early_title, TOTAL, 0, 5_000),
    ] {
        world
            .created(
                "/settlements",
                json!({ "title_id": title, "installment_number": 1,
                    "account_id": world.account, "amount": amount, "interest": interest,
                    "discount": discount, "settled_on": today() }),
            )
            .await;
    }

    assert_eq!(world.expense(&late).await["payment"], "partial");
    assert_eq!(world.expense(&early).await["payment"], "paid");
}

#[sqlx::test]
async fn the_limits_of_writes_cover_the_five_routes_and_the_observations_of_the_real_router(
    pool: PgPool,
) {
    let world = World::start(pool).await;
    let request = format!("/purchase-requests/{}", Uuid::now_v7());
    for _ in 0..120 {
        let (status, answer) = world
            .call(
                "POST",
                &format!("{request}/mark"),
                Some(json!({ "quote_id": Uuid::now_v7() })),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{answer}");
    }

    for (method, path) in [
        ("POST", "/purchase-requests".to_string()),
        ("POST", format!("{request}/quotes")),
        ("PATCH", format!("{request}/quotes/{}", Uuid::now_v7())),
        ("POST", format!("{request}/mark")),
        ("POST", format!("{request}/unmark")),
    ] {
        let (status, answer) = world.call(method, &path, Some(json!({}))).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{path}: {answer}");
    }
    let (status, answer) = world.call("GET", &request, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{answer}");

    for _ in 0..120 {
        let (status, answer) = world.call("POST", "/observations", Some(json!({}))).await;
        assert_ne!(status, StatusCode::TOO_MANY_REQUESTS, "{answer}");
        assert!(status.is_client_error(), "{status}: {answer}");
    }
    let (status, answer) = world.call("POST", "/observations", Some(json!({}))).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{answer}");
}
