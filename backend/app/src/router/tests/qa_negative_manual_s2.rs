//! QA [Backend], #82 S2 (ADR 0031 D4, D5): the atomic stock batch and the
//! validate-only preview, black box through the HTTP router with Postgres.
//! SQL only reads state or holds a lock from a second connection.
//!
//! Beyond Bigorna's `negative_manual::s2_*`: the user's Problem 2 and
//! Problem 3 through a connected assistant with a real confirmation (the
//! write replays its stored refusal and never writes), a real member without
//! `stock_balance:read` (AC-24a), the request deadline with a short
//! configuration, a lock wait bounded by `lock_timeout` (not only by the
//! deadline), a held reference lock, `error.index` on a one-item batch, and
//! the preview's `balances` for every taking line (D5.1).

use std::time::{Duration, Instant};

use super::qa_78_s1a::{Person, add_member, person};
use super::*;

const QA_BATCH: &str = "/movements/batch";
const QA_PREVIEW: &str = "/movements/batch/preview";
const LONG_REASON: usize = 10_001;

/// Movements, lines, balance rows, balance sum, audit records of a batch,
/// and outbox rows other than `RequestHandled`.
async fn written(pool: &PgPool) -> (i64, i64, i64, i64, i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM inventory.movements),
                (SELECT count(*) FROM inventory.movement_lines),
                (SELECT count(*) FROM inventory.stock_balances),
                (SELECT COALESCE(sum(quantity), 0)::bigint FROM inventory.stock_balances),
                (SELECT count(*) FROM audit.change_records WHERE action LIKE 'inventory.movement.%'),
                (SELECT count(*) FROM outbox.events WHERE event_type <> 'RequestHandled')",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

fn adjustment(product: &str, owner: Option<&str>, direction: &str, quantity: i64) -> Value {
    json!({ "kind": "adjustment", "direction": direction, "reason": "Troca entre parceiros", "lines": [{ "product_id": product, "owner_id": owner, "quantity": quantity }] })
}

/// A connected "full" assistant with a grain product and two partners made
/// on the screen by the owner.
struct Assisted {
    api: Running,
    session: String,
    company: String,
    access: String,
    soy: String,
    a: String,
    b: String,
}

impl Assisted {
    async fn new(pool: PgPool) -> Self {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "full").await;
        let mut world = Self {
            api,
            session,
            company,
            access,
            soy: String::new(),
            a: String::new(),
            b: String::new(),
        };
        world.soy = world
            .screen_created("/products", json!({ "name": "Milho", "category": "grain", "subcategory": "corn", "unit": "kilogram" }))
            .await;
        world.a = world
            .screen_created("/partners", json!({ "name": "Parceiro A", "phone": "(14) 98888-7001", "document": "529.982.247-25", "types": ["producer"] }))
            .await;
        world.b = world
            .screen_created("/partners", json!({ "name": "Parceiro B", "phone": "(14) 98888-7002", "document": "111.444.777-35", "types": ["producer"] }))
            .await;
        world
    }

    async fn screen(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let (status, _, answer) = self
            .api
            .call(
                method,
                path,
                Some(&self.session),
                Some(&self.company),
                Some(body),
            )
            .await;
        (status, answer)
    }

    async fn screen_created(&self, path: &str, body: Value) -> String {
        let (status, answer) = self.screen("POST", path, body).await;
        assert_eq!(status, StatusCode::CREATED, "{path} {answer}");
        answer["data"]["id"].as_str().unwrap().to_string()
    }

    /// The assistant's confirmation of one batch write, then the write with
    /// its header, as `apply_confirmed` sends it.
    async fn confirmed_batch(&self, body: &Value) -> (String, StatusCode, Value) {
        let (token, batch) = preview(
            &self.api.router,
            &self.access,
            &[("POST", QA_BATCH, body.clone())],
        )
        .await;
        let header = format!("{token}; item=0; batch={batch}");
        let (status, answer) = mcp_send(
            &self.api.router,
            "POST",
            QA_BATCH,
            &self.access,
            Some(&header),
            body,
        )
        .await;
        (header, status, answer)
    }
}

/// Problem 2 (AC-14, AC-17): the user's swap as one assistant batch, the
/// increase on B first and a decrease on the company's stock that fails.
/// Nothing is written; the same token then replays the refusal and still writes
/// nothing; a fixed batch needs a new confirmation.
#[sqlx::test]
async fn qa_s2_problem2_an_assistant_batch_whose_second_item_fails_writes_nothing_and_replays(
    pool: PgPool,
) {
    let world = Assisted::new(pool).await;
    let before = written(&world.api.pool).await;
    let body = json!({ "movements": [
        adjustment(&world.soy, Some(&world.b), "increase", 48_315_620),
        adjustment(&world.soy, None, "decrease", 48_315_620),
    ] });

    let (header, status, refused) = world.confirmed_batch(&body).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "insufficient_stock", "{refused}");
    assert_eq!(refused["error"]["index"], 1, "{refused}");
    assert_eq!(refused["error"]["balance"]["index"], 1, "{refused}");
    assert_eq!(refused["error"]["balance"]["owner_id"], Value::Null);
    assert_eq!(written(&world.api.pool).await, before);

    // The token's only item has finished: a resend answers its stored refusal
    // (mcp-assistant AC-14) and writes nothing.
    let (status, replayed) = mcp_send(
        &world.api.router,
        "POST",
        QA_BATCH,
        &world.access,
        Some(&header),
        &body,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{replayed}");
    assert_eq!(
        replayed["error"],
        json!({ "code": "insufficient_stock", "message": refused["error"]["message"] })
    );
    assert_eq!(written(&world.api.pool).await, before);

    // The fixed swap (a decrease on A instead of company stock), on its own
    // confirmation, flagged as the preview would: both sides written.
    let mut fixed = body.clone();
    fixed["movements"][1] = adjustment(&world.soy, Some(&world.a), "decrease", 48_315_620);
    fixed["movements"][1]["confirm_negative_balance"] = json!(true);
    let (_, status, out) = world.confirmed_batch(&fixed).await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    let (movements, _, _, sum, _, _) = written(&world.api.pool).await;
    assert_eq!((movements, sum), (before.0 + 2, before.3));
}

/// Problem 3 (AC-21, AC-23, AC-22) on the preview route as the assistant
/// calls it: a 10,001-character reason and a company-stock shortfall answer the
/// write's 422 with the item's index; a partner's shortfall without the flag
/// is a 200 with `confirmation_required`. The write agrees on each.
#[sqlx::test]
async fn qa_s2_problem3_the_assistant_preview_refuses_what_the_write_refuses(pool: PgPool) {
    let world = Assisted::new(pool).await;
    let send = |path: &'static str, body: Value| {
        let world = &world;
        async move { mcp_send(&world.api.router, "POST", path, &world.access, None, &body).await }
    };
    let before = written(&world.api.pool).await;

    let mut long = adjustment(&world.soy, Some(&world.b), "increase", 1_000);
    long["reason"] = json!("x".repeat(LONG_REASON));
    let body =
        json!({ "movements": [adjustment(&world.soy, Some(&world.b), "increase", 1_000), long] });
    let (status, refused) = send(QA_PREVIEW, body.clone()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "invalid", "{refused}");
    assert_eq!(refused["error"]["field"], "reason", "{refused}");
    assert_eq!(refused["error"]["index"], 1, "{refused}");
    let (_, status, write) = world.confirmed_batch(&body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{write}");
    assert_eq!(write["error"], refused["error"], "parity");

    let body = json!({ "movements": [
        adjustment(&world.soy, Some(&world.b), "increase", 1_000),
        adjustment(&world.soy, None, "decrease", 1_000),
    ] });
    let (status, refused) = send(QA_PREVIEW, body.clone()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "insufficient_stock", "{refused}");
    assert_eq!(refused["error"]["index"], 1, "{refused}");
    assert_eq!(refused["error"]["balance"]["current"], 0, "{refused}");
    assert_eq!(
        refused["error"]["balance"]["resulting"], -1_000,
        "{refused}"
    );

    let body = json!({ "movements": [adjustment(&world.soy, Some(&world.a), "decrease", 1_000)] });
    let (status, checked) = send(QA_PREVIEW, body.clone()).await;
    assert_eq!(status, StatusCode::OK, "{checked}");
    assert_eq!(checked["data"]["balance_checked"], true, "{checked}");
    let line = &checked["data"]["negative_balances"][0];
    assert_eq!(line["confirmation_required"], true, "{checked}");
    assert_eq!(
        (&line["current"], &line["resulting"]),
        (&json!(0), &json!(-1_000))
    );
    // Unflagged, the write refuses at the same line.
    let (_, status, write) = world.confirmed_batch(&body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{write}");
    assert_eq!(
        write["error"]["code"], "negative_balance_unconfirmed",
        "{write}"
    );

    assert_eq!(written(&world.api.pool).await, before);
}

/// AC-24a (D5, Ferrolho D-2) with a real member who has `movement:create`
/// but not `stock_balance:read`: field checks answer as for anyone, every
/// balance outcome is a 200 with `balance_checked: false` and nothing else;
/// the write still decides the balance, and its refusal hides the numbers.
#[sqlx::test]
async fn qa_s2_ac24a_a_member_without_stock_balance_read_previews_fields_but_no_balance(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let company = world.company.clone();
    let a = world
        .producer("Parceiro A", "(14) 98888-7001", "529.982.247-25")
        .await;
    let ana = person(
        &api,
        "Ana",
        "ana@example.com",
        "(14) 98888-7101",
        "123.456.789-09",
    )
    .await;
    let owner = Person {
        id: Uuid::nil(),
        token: world.token.clone(),
    };
    let (status, body) = add_member(
        &api,
        &owner,
        &company,
        "ana@example.com",
        "restricted",
        &[
            "movement:create",
            "movement:read",
            "partner:read",
            "product:read",
            "harvest:read",
        ],
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let as_ana = |path: &'static str, movements: Vec<Value>| {
        let (api, token, company) = (&api, ana.token.clone(), company.clone());
        async move {
            let (status, _, answer) = api
                .call(
                    "POST",
                    path,
                    Some(&token),
                    Some(&company),
                    Some(json!({ "movements": movements })),
                )
                .await;
            (status, answer)
        }
    };
    let decrease = |owner: Option<&str>, quantity: i64| json!({ "kind": "adjustment", "direction": "decrease", "reason": "Contagem", "lines": [{ "product_id": world.soy, "owner_id": owner, "harvest_id": world.harvest, "quantity": quantity }] });
    let before = written(&api.pool).await;

    for movements in [
        vec![decrease(Some(&a), 1_000)],
        vec![decrease(None, 1_000)],
        vec![decrease(Some(&a), 1_000), decrease(None, 1_000)],
    ] {
        let (status, checked) = as_ana(QA_PREVIEW, movements).await;
        assert_eq!(status, StatusCode::OK, "{checked}");
        assert_eq!(
            checked["data"],
            json!({ "balance_checked": false, "balances": [], "negative_balances": [] }),
            "{checked}"
        );
    }

    let mut long = decrease(Some(&a), 1_000);
    long["reason"] = json!("x".repeat(LONG_REASON));
    let (status, refused) = as_ana(QA_PREVIEW, vec![decrease(Some(&a), 1), long]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["field"], "reason", "{refused}");
    assert_eq!(refused["error"]["index"], 1, "{refused}");

    let (status, refused) = as_ana(QA_BATCH, vec![decrease(Some(&a), 1_000)]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "negative_balance_unconfirmed");
    assert_eq!(refused["error"]["balance"]["owner_id"], a.as_str());
    assert_eq!(
        refused["error"]["balance"]["current"],
        Value::Null,
        "{refused}"
    );
    assert_eq!(
        refused["error"]["balance"]["resulting"],
        Value::Null,
        "{refused}"
    );
    assert_eq!(written(&api.pool).await, before);

    let mut flagged = decrease(Some(&a), 1_000);
    flagged["confirm_negative_balance"] = json!(true);
    let (status, out) = as_ana(QA_BATCH, vec![flagged]).await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    assert_eq!(
        out["negative_balances"][0]["quantity"],
        Value::Null,
        "{out}"
    );
}

/// D4: each lock wait is bounded by `lock_timeout` (3 s by default), not
/// only by the 10 s deadline; a held reference row (the product, read
/// `FOR SHARE` by the batch) is contention too. Nothing is written.
#[sqlx::test]
async fn qa_s2_a_held_balance_or_product_lock_gives_409_after_the_lock_timeout(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .producer("Parceiro A", "(14) 98888-7001", "529.982.247-25")
        .await;
    let increase = json!({ "kind": "adjustment", "direction": "increase", "reason": "Saldo", "lines": [{ "product_id": world.soy, "owner_id": a, "harvest_id": world.harvest, "quantity": 5_000 }] });
    let (status, out) = world.call("POST", "/movements", Some(increase)).await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    let decrease = json!({ "kind": "adjustment", "direction": "decrease", "reason": "Contagem", "lines": [{ "product_id": world.soy, "owner_id": a, "harvest_id": world.harvest, "quantity": 1_000 }] });
    let before = written(&api.pool).await;

    for held in [
        "SELECT 1 FROM inventory.stock_balances WHERE owner_id = $1::uuid FOR UPDATE",
        "SELECT 1 FROM inventory.products WHERE id = $2::uuid FOR UPDATE",
    ] {
        let mut holder = api.pool.begin().await.unwrap();
        sqlx::query(held)
            .bind(&a)
            .bind(&world.soy)
            .fetch_all(&mut *holder)
            .await
            .unwrap();
        for path in [QA_PREVIEW, QA_BATCH] {
            let started = Instant::now();
            let (status, refused) = world
                .call(
                    "POST",
                    path,
                    Some(json!({ "movements": [decrease.clone()] })),
                )
                .await;
            let elapsed = started.elapsed();
            assert_eq!(status, StatusCode::CONFLICT, "{held} {path} {refused}");
            assert_eq!(refused["error"]["code"], "contention", "{refused}");
            assert!(
                elapsed >= Duration::from_millis(2_500) && elapsed < Duration::from_secs(6),
                "{held} {path}: {elapsed:?} is not the 3 s lock_timeout"
            );
        }
        holder.rollback().await.unwrap();
        assert_eq!(written(&api.pool).await, before, "{held}");
    }

    // The single route keeps no lock_timeout, and the batch works once free.
    let (status, out) = world
        .call("POST", QA_BATCH, Some(json!({ "movements": [decrease] })))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
}

/// D4: the request deadline. With a lock_timeout longer than the deadline,
/// a held lock ends the request at the deadline with 409 `contention`; the
/// dropped transaction never commits, and the pool keeps serving.
#[sqlx::test]
async fn qa_s2_the_deadline_answers_409_and_the_dropped_transaction_writes_nothing(pool: PgPool) {
    let mut config = config(Environment::Production);
    config.inventory_batch = inventory::BatchLimits {
        lock_timeout: Duration::from_secs(6),
        deadline: Duration::from_secs(1),
    };
    let api = Running::start_with(pool, config).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .producer("Parceiro A", "(14) 98888-7001", "529.982.247-25")
        .await;
    let increase = json!({ "kind": "adjustment", "direction": "increase", "reason": "Saldo", "lines": [{ "product_id": world.soy, "owner_id": a, "harvest_id": world.harvest, "quantity": 5_000 }] });
    let (status, out) = world.call("POST", "/movements", Some(increase)).await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    let decrease = json!({ "kind": "adjustment", "direction": "decrease", "reason": "Contagem", "lines": [{ "product_id": world.soy, "owner_id": a, "harvest_id": world.harvest, "quantity": 1_000 }] });
    let before = written(&api.pool).await;

    let mut holder = api.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM inventory.stock_balances WHERE owner_id = $1::uuid FOR UPDATE")
        .bind(&a)
        .fetch_all(&mut *holder)
        .await
        .unwrap();
    for path in [QA_PREVIEW, QA_BATCH] {
        let started = Instant::now();
        let (status, refused) = world
            .call(
                "POST",
                path,
                Some(json!({ "movements": [decrease.clone()] })),
            )
            .await;
        let elapsed = started.elapsed();
        assert_eq!(status, StatusCode::CONFLICT, "{path} {refused}");
        assert_eq!(refused["error"]["code"], "contention", "{refused}");
        assert!(
            elapsed >= Duration::from_millis(900) && elapsed < Duration::from_secs(5),
            "{path}: {elapsed:?} ended by the 6 s lock_timeout, not the 1 s deadline"
        );
    }
    // Release while the abandoned statements may still be waiting: whatever
    // they do next, they must not commit.
    holder.rollback().await.unwrap();
    tokio::time::sleep(Duration::from_secs(7)).await;
    assert_eq!(written(&api.pool).await, before);
    let waiting: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_stat_activity
         WHERE datname = current_database() AND state = 'idle in transaction'",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(waiting, 0, "an abandoned batch transaction is still open");

    let (status, out) = world
        .call("POST", QA_BATCH, Some(json!({ "movements": [decrease] })))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    assert_eq!(written(&api.pool).await.0, before.0 + 1);
}

/// ADR 0031 D4: "`error.index` for every code" on the batch routes, also for
/// a batch of one movement (field and balance refusals alike).
#[sqlx::test]
async fn qa_s2_a_one_item_batch_refusal_carries_its_index(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let mut long = json!({ "kind": "adjustment", "direction": "decrease", "reason": "Contagem", "lines": [{ "product_id": world.soy, "owner_id": null, "harvest_id": world.harvest, "quantity": 1_000 }] });
    long["reason"] = json!("x".repeat(LONG_REASON));
    let partner = world
        .producer("Parceiro A", "(14) 98888-7001", "529.982.247-25")
        .await;
    let loss = json!({ "kind": "loss", "reason": "Quebra", "lines": [{ "product_id": world.soy, "owner_id": partner, "harvest_id": world.harvest, "quantity": 1_000 }] });

    for path in [QA_PREVIEW, QA_BATCH] {
        for (movement, code) in [(&long, "invalid"), (&loss, "insufficient_stock")] {
            let (status, refused) = world
                .call("POST", path, Some(json!({ "movements": [movement] })))
                .await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
            assert_eq!(refused["error"]["code"], code, "{refused}");
            assert_eq!(refused["error"]["index"], 0, "{path} {code}: {refused}");
        }
    }
}

/// ADR 0031 D5.1 (AC-22): `balances` lists every line that takes from a
/// balance (a decrease, a transfer origin; not an increase or a transfer
/// destination), ordered by `(index, line)` although the write applies them
/// in balance-key order, with `current` counting the earlier lines of the
/// batch on the same balance (also an increase). `negative_balances` stays
/// the subset below zero. Nothing is written.
#[sqlx::test]
async fn qa_s2_d51_the_preview_lists_every_taking_line_in_item_order(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .producer("Parceiro A", "(14) 98888-7001", "529.982.247-25")
        .await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;
    assert!(
        a < b,
        "the batch below must list b before a, against key order"
    );
    let line = |owner: Option<&str>, quantity: i64| json!({ "product_id": world.soy, "owner_id": owner, "harvest_id": world.harvest, "quantity": quantity });
    let adjust = |owner: Option<&str>, direction: &str, quantity: i64| json!({ "kind": "adjustment", "direction": direction, "reason": "Contagem", "lines": [line(owner, quantity)] });
    for (owner, quantity) in [(&a, 5_000), (&b, 3_000)] {
        let (status, out) = world
            .call(
                "POST",
                "/movements",
                Some(adjust(Some(owner), "increase", quantity)),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{out}");
    }
    let before = written(&api.pool).await;
    let movements = json!([
        adjust(Some(&b), "decrease", 1_000),
        adjust(Some(&a), "increase", 2_000),
        { "kind": "transfer", "transfer_purpose": "correction", "reason": "Acerto", "confirm_negative_balance": true, "lines": [line(Some(&a), 4_000), line(None, 4_000)] },
        adjust(Some(&a), "decrease", 4_000),
        adjust(None, "decrease", 1_000),
    ]);

    let (status, checked) = world
        .call("POST", QA_PREVIEW, Some(json!({ "movements": movements })))
        .await;

    assert_eq!(status, StatusCode::OK, "{checked}");
    let taken = |index: usize, owner: Option<&str>, current: i64, resulting: i64| json!({ "index": index, "line": 0, "product_id": world.soy, "owner_id": owner, "harvest_id": world.harvest, "unit": "kilogram", "current": current, "resulting": resulting, "below_zero": resulting < 0 });
    assert_eq!(
        checked["data"],
        json!({
            "balance_checked": true,
            "balances": [
                taken(0, Some(&b), 3_000, 2_000),
                taken(2, Some(&a), 7_000, 3_000),
                taken(3, Some(&a), 3_000, -1_000),
                taken(4, None, 4_000, 3_000),
            ],
            "negative_balances": [{ "index": 3, "line": 0, "product_id": world.soy, "owner_id": a, "harvest_id": world.harvest, "unit": "kilogram", "current": 3_000, "resulting": -1_000, "confirmation_required": true }],
        }),
        "{checked}"
    );
    assert_eq!(written(&api.pool).await, before);
}
