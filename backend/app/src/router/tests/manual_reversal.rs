//! ADR 0032 S1 (manual movement reversal), black box through the HTTP router
//! with Postgres: a manual exit, loss or adjustment is reversed at its line
//! cost; the body is optional; a closing in force refuses; a reversal taking a
//! partner below zero needs the #82 confirmation; the company stock never goes
//! below zero; two reversals at once write one.

use super::*;

const INCREASE: i64 = 48_315_620;
const LEFT: i64 = 21_902_960;

impl NegativeStockWorld<'_> {
    async fn moved(&self, body: Value) -> String {
        let (status, out) = self.call("POST", "/movements", Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{out}");
        out["data"]["id"].as_str().unwrap().to_string()
    }

    async fn reverse_by_id(&self, id: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.call("POST", &format!("/movements/{id}/reverse"), body)
            .await
    }

    async fn diesel(&self) -> String {
        self.created(
            "/products",
            json!({ "name": "Score Flexi", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }),
        )
        .await
    }

    async fn own_balance_of(&self, product: &str) -> (i64, i64) {
        sqlx::query_as(
            "SELECT quantity, value FROM inventory.stock_balances
             WHERE product_id = $1::uuid AND owner_id IS NULL AND harvest_id IS NULL",
        )
        .bind(product)
        .fetch_one(&self.api.pool)
        .await
        .unwrap()
    }

    async fn reversals(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM inventory.movements WHERE origin = 'reversal'")
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }

    /// The #82 case, with invented numbers: an increase of 48.315,62 kg on a partner,
    /// whose balance then drops to 21.902,96 kg.
    async fn partner_increase(&self) -> (String, String) {
        let partner = self
            .producer("Magno Filho", "(14) 98888-7101", "529.982.247-25")
            .await;
        let increase = self
            .moved(json!({ "kind": "adjustment", "direction": "increase", "reason": "Contagem", "lines": [{ "product_id": self.soy, "owner_id": partner, "harvest_id": self.harvest, "quantity": INCREASE }] }))
            .await;
        self.moved(json!({ "kind": "exit", "lines": [{ "product_id": self.soy, "owner_id": partner, "harvest_id": self.harvest, "quantity": INCREASE - LEFT }] }))
            .await;
        assert_eq!(self.balance_of(Some(&partner)).await, LEFT);
        (partner, increase)
    }
}

#[sqlx::test]
async fn mr_d5_no_body_an_empty_body_without_content_type_and_an_empty_object_reverse_as_before(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    world
        .moved(json!({ "kind": "entry", "lines": [{ "product_id": world.soy, "harvest_id": world.harvest, "quantity": 3_000 }] }))
        .await;
    let exit = || {
        world.moved(json!({ "kind": "exit", "lines": [{ "product_id": world.soy, "harvest_id": world.harvest, "quantity": 1_000 }] }))
    };
    let (first, second, third) = (exit().await, exit().await, exit().await);

    let (status, out) = world.reverse_by_id(&first, None).await;
    assert_eq!(status, StatusCode::OK, "{out}");
    let bare = Request::builder()
        .method("POST")
        .uri(format!("/movements/{second}/reverse"))
        .header("origin", "https://app.example.com")
        .header("cookie", format!("session={}", world.token))
        .header("x-company-id", &world.company)
        .body(Body::empty())
        .unwrap();
    let response = api.router.clone().oneshot(bare).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let (status, out) = world.reverse_by_id(&third, Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK, "{out}");

    assert_eq!(world.balance_of(None).await, 3_000);
    assert_eq!(world.reversals().await, 3);
    let (status, out) = world
        .reverse_by_id(&first, Some(json!({ "motivo": "x" })))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{out}");
}

#[sqlx::test]
async fn mr_d5_an_empty_body_with_json_content_type_reverses_and_a_non_empty_body_needs_it(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    world
        .moved(json!({ "kind": "entry", "lines": [{ "product_id": world.soy, "harvest_id": world.harvest, "quantity": 2_000 }] }))
        .await;
    let exit = || {
        world.moved(json!({ "kind": "exit", "lines": [{ "product_id": world.soy, "harvest_id": world.harvest, "quantity": 1_000 }] }))
    };
    let (first, second) = (exit().await, exit().await);
    let raw = |id: &str, content_type: Option<&str>, body: &'static str| {
        let mut request = Request::builder()
            .method("POST")
            .uri(format!("/movements/{id}/reverse"))
            .header("origin", "https://app.example.com")
            .header("cookie", format!("session={}", world.token))
            .header("x-company-id", &world.company);
        if let Some(content_type) = content_type {
            request = request.header("content-type", content_type);
        }
        request.body(Body::from(body)).unwrap()
    };

    let response = api
        .router
        .clone()
        .oneshot(raw(&first, Some("application/json"), ""))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    for content_type in [None, Some("text/plain")] {
        let response = api
            .router
            .clone()
            .oneshot(raw(&second, content_type, "{}"))
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::BAD_REQUEST,
            "{content_type:?}"
        );
    }

    assert_eq!(world.reversals().await, 1);
    assert_eq!(world.balance_of(None).await, 1_000);
}

#[sqlx::test]
async fn mr_ac1_ac18_an_exit_reversed_after_a_later_purchase_comes_back_at_its_cost_and_leaves_the_harvest_cost(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let diesel = world.diesel().await;
    world
        .moved(json!({ "kind": "entry", "lines": [{ "product_id": diesel, "quantity": 10_000, "cost": 261_543 }] }))
        .await;
    let exit = world
        .moved(json!({ "kind": "exit", "used_in_harvest_id": world.harvest, "lines": [{ "product_id": diesel, "quantity": 10_000 }] }))
        .await;
    world
        .moved(json!({ "kind": "entry", "lines": [{ "product_id": diesel, "quantity": 30_000, "cost": 900_000 }] }))
        .await;
    let costs = world
        .get(&format!("/harvests/{}/costs", world.harvest))
        .await;
    assert_eq!(costs["data"]["total"], 261_543, "{costs}");

    let (status, out) = world
        .reverse_by_id(
            &exit,
            Some(json!({ "reason": "  Uso vai pelas aplicações no talhão  " })),
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{out}");
    assert_eq!(world.own_balance_of(&diesel).await, (40_000, 1_161_543));
    let costs = world
        .get(&format!("/harvests/{}/costs", world.harvest))
        .await;
    assert_eq!(costs["data"]["total"], 0, "{costs}");
    let reversal = out["data"]["reversed_by_id"].as_str().unwrap().to_string();
    let shown = world.get(&format!("/movements/{reversal}")).await;
    assert_eq!(shown["data"]["kind"], "reversal", "{shown}");
    assert_eq!(
        shown["data"]["reason"], "Uso vai pelas aplicações no talhão",
        "{shown}"
    );
    assert!(shown["data"]["used_in_harvest_id"].is_null(), "{shown}");
    assert_eq!(shown["data"]["lines"][0]["quantity"], 10_000, "{shown}");
    assert_eq!(shown["data"]["lines"][0]["cost"], 261_543, "{shown}");
}

#[sqlx::test]
async fn mr_ac5_ac6_the_increase_reversed_takes_the_partner_below_zero_only_confirmed(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let (partner, increase) = world.partner_increase().await;

    let (status, refused) = world.reverse_by_id(&increase, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "negative_balance_unconfirmed");
    assert_eq!(refused["error"]["field"], "lines.0.quantity");
    assert_eq!(
        refused["error"]["balance"],
        json!({
            "index": 0, "line": 0, "product_id": world.soy, "owner_id": partner,
            "harvest_id": world.harvest, "unit": "kilogram",
            "current": LEFT, "resulting": LEFT - INCREASE,
        })
    );
    assert_eq!(world.balance_of(Some(&partner)).await, LEFT);
    assert_eq!(world.reversals().await, 0);

    let (status, out) = world
        .reverse_by_id(
            &increase,
            Some(json!({ "reason": "Desfaz o ajuste 0196000c", "confirm_negative_balance": true })),
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{out}");
    assert_eq!(LEFT - INCREASE, -26_412_660);
    assert_eq!(world.balance_of(Some(&partner)).await, -26_412_660);
    assert_eq!(
        out["negative_balances"],
        json!([{ "product_id": world.soy, "owner_id": partner, "harvest_id": world.harvest, "quantity": -26_412_660 }]),
        "{out}"
    );
    let audited: Value = api
        .after_delivery(
            "SELECT jsonb_build_object('confirmed', after->'negative_balance_confirmed',
                      'reason', after->'reason', 'personal', to_jsonb(personal_fields))
             FROM audit.change_records WHERE action = 'inventory.movement.reverse'",
        )
        .await;
    assert_eq!(
        audited,
        json!({ "confirmed": true, "reason": "Desfaz o ajuste 0196000c", "personal": ["/reason"] })
    );
}

#[sqlx::test]
async fn mr_d6_an_integration_key_cannot_confirm_a_negative_reversal(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let (partner, increase) = world.partner_increase().await;
    let (status, key) = world
        .call(
            "POST",
            "/integration-keys",
            Some(json!({ "name": "Estornos", "permissions": ["movement:create"] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{key}");
    let bearer = format!("Bearer {}", key["key"].as_str().unwrap());

    let (status, _, out) = api
        .call(
            "POST",
            &format!("/movements/{increase}/reverse"),
            Some(&bearer),
            None,
            Some(json!({ "confirm_negative_balance": true })),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{out}");
    assert_eq!(
        out["error"]["code"], "negative_balance_unconfirmed",
        "{out}"
    );
    assert_eq!(world.balance_of(Some(&partner)).await, LEFT);
}

#[sqlx::test]
async fn mr_ac7_the_reversal_of_a_company_increase_already_used_is_refused_even_confirmed(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let diesel = world.diesel().await;
    let increase = world
        .moved(json!({ "kind": "adjustment", "direction": "increase", "reason": "Contagem", "lines": [{ "product_id": diesel, "quantity": 10_000, "cost": 3_000 }] }))
        .await;
    world
        .moved(json!({ "kind": "exit", "lines": [{ "product_id": diesel, "quantity": 6_000 }] }))
        .await;

    let (status, out) = world
        .reverse_by_id(&increase, Some(json!({ "confirm_negative_balance": true })))
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{out}");
    assert_eq!(out["error"]["code"], "insufficient_stock", "{out}");
    assert_eq!(
        out["error"]["message"], "Saldo insuficiente no estoque da companhia.",
        "{out}"
    );
    assert_eq!(out["error"]["balance"]["resulting"], -6_000, "{out}");
    assert_eq!(world.own_balance_of(&diesel).await.0, 4_000);
    assert_eq!(world.reversals().await, 0);
}

#[sqlx::test]
async fn mr_ac9_ac10_a_second_reversal_and_the_reversal_of_a_reversal_say_why(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    world
        .moved(json!({ "kind": "entry", "lines": [{ "product_id": world.soy, "harvest_id": world.harvest, "quantity": 3_000 }] }))
        .await;
    let loss = world
        .moved(json!({ "kind": "loss", "reason": "Quebra", "lines": [{ "product_id": world.soy, "harvest_id": world.harvest, "quantity": 1_000 }] }))
        .await;
    let (status, out) = world.reverse_by_id(&loss, None).await;
    assert_eq!(status, StatusCode::OK, "{out}");
    let reversal = out["data"]["reversed_by_id"].as_str().unwrap().to_string();

    for (id, reason, message) in [
        (
            loss.as_str(),
            "already_reversed",
            "Este movimento já foi estornado.",
        ),
        (
            reversal.as_str(),
            "is_reversal",
            "Um estorno não pode ser estornado.",
        ),
    ] {
        let (status, out) = world.reverse_by_id(id, None).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{out}");
        assert_eq!(
            out["error"],
            json!({ "code": "movement_not_reversible", "reason": reason, "message": message })
        );
    }
    assert_eq!(world.reversals().await, 1);
    assert_eq!(world.balance_of(None).await, 3_000);
}

async fn waiting_on_a_lock(pool: &PgPool, backends: i64) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_catalog.pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting >= backends {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{waiting} of {backends} reversals reached the write"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

#[sqlx::test]
async fn mr_ac11_two_reversals_at_once_write_one_and_the_other_is_a_conflict(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    world
        .moved(json!({ "kind": "entry", "lines": [{ "product_id": world.soy, "harvest_id": world.harvest, "quantity": 3_000 }] }))
        .await;
    let exit = world
        .moved(json!({ "kind": "exit", "lines": [{ "product_id": world.soy, "harvest_id": world.harvest, "quantity": 1_000 }] }))
        .await;

    let mut gate = api.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE inventory.movements IN SHARE MODE")
        .execute(&mut *gate)
        .await
        .unwrap();

    let ((first, a), (second, b), ()) = tokio::join!(
        world.reverse_by_id(&exit, None),
        world.reverse_by_id(&exit, None),
        async {
            waiting_on_a_lock(&api.pool, 2).await;
            gate.rollback().await.unwrap();
        }
    );

    let mut statuses = [first, second];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT], "{a} {b}");
    assert_eq!(world.reversals().await, 1);
    assert_eq!(world.balance_of(None).await, 3_000);
}

#[sqlx::test]
async fn mr_ac12_a_closing_in_force_refuses_with_the_harvest_and_a_reopened_one_lets_it_through(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    world
        .moved(json!({ "kind": "entry", "lines": [{ "product_id": world.soy, "harvest_id": world.harvest, "quantity": 3_000 }] }))
        .await;
    let exit = world
        .moved(json!({ "kind": "exit", "lines": [{ "product_id": world.soy, "harvest_id": world.harvest, "quantity": 1_000 }] }))
        .await;
    let closing = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.harvest_closings (id, company_id, harvest_id, closed_at, closed_by, partial)
         VALUES ($1, $2::uuid, $3::uuid, now(), $1, true)",
    )
    .bind(closing)
    .bind(&world.company)
    .bind(&world.harvest)
    .execute(&api.pool)
    .await
    .unwrap();

    let (status, out) = world.reverse_by_id(&exit, None).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{out}");
    assert_eq!(
        out["error"],
        json!({
            "code": "harvest_closing_in_force", "harvest_id": world.harvest,
            "message": "A safra Soja atual está fechada. Reabra o fechamento da safra antes de estornar este movimento.",
        })
    );
    assert_eq!(world.reversals().await, 0);

    sqlx::query(
        "UPDATE finance.harvest_closings
         SET reopened_at = now(), reopened_by = id, reopen_reason = 'Ajuste' WHERE id = $1",
    )
    .bind(closing)
    .execute(&api.pool)
    .await
    .unwrap();
    let (status, out) = world.reverse_by_id(&exit, None).await;
    assert_eq!(status, StatusCode::OK, "{out}");
}

#[sqlx::test]
async fn mr_ac15_the_reversal_of_a_producer_exit_cancels_its_withdrawal(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let producer = world
        .producer("Produtor", "(14) 98888-7102", "111.444.777-35")
        .await;
    world
        .moved(json!({ "kind": "entry", "lines": [{ "product_id": world.soy, "owner_id": producer, "harvest_id": world.harvest, "quantity": 3_000 }] }))
        .await;
    let exit = world
        .moved(json!({ "kind": "exit", "lines": [{ "product_id": world.soy, "owner_id": producer, "harvest_id": world.harvest, "quantity": 1_000 }] }))
        .await;
    let status_of = format!("SELECT status FROM finance.withdrawals WHERE movement_id = '{exit}'");
    assert_eq!(api.after_delivery::<String>(&status_of).await, "pending");

    let (status, out) = world.reverse_by_id(&exit, None).await;

    assert_eq!(status, StatusCode::OK, "{out}");
    assert_eq!(api.after_delivery::<String>(&status_of).await, "canceled");
    assert_eq!(world.balance_of(Some(&producer)).await, 3_000);
}

/// Finance has no sale for any of these four, so none of their reversals may stay in the outbox
/// waiting for one.
#[sqlx::test]
async fn an_undone_loss_decrease_waiver_or_offset_leaves_no_event_to_retry(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let partner = world
        .producer("P1", "(14) 98888-7777", "111.444.777-35")
        .await;
    let soy = |owner: Option<&str>, harvest: Option<&str>, quantity: i64| json!([{ "product_id": world.soy, "owner_id": owner, "harvest_id": harvest, "quantity": quantity }]);
    let (his, harvest) = (Some(partner.as_str()), Some(world.harvest.as_str()));
    for body in [
        json!({ "kind": "entry", "lines": soy(None, harvest, 3_000) }),
        json!({ "kind": "entry", "lines": soy(his, None, 1_000) }),
        json!({ "kind": "exit", "confirm_negative_balance": true, "lines": soy(his, harvest, 1_000) }),
    ] {
        world.moved(body).await;
    }

    for body in [
        json!({ "kind": "loss", "reason": "Quebra", "lines": soy(None, harvest, 500) }),
        json!({ "kind": "adjustment", "direction": "decrease", "reason": "Contagem", "lines": soy(None, harvest, 500) }),
    ] {
        let id = world.moved(body).await;
        let (status, out) = world.reverse_by_id(&id, None).await;
        assert_eq!(status, StatusCode::OK, "{out}");
    }
    let waive = json!({
        "owner_id": partner, "product_id": world.soy, "harvest_id": world.harvest,
        "quantity": 400, "expected_open_quantity": 1_000, "reason": "Acerto falado com o produtor"
    });
    let (status, waived) = world.call("POST", "/grain-debts/waive", Some(waive)).await;
    assert_eq!(status, StatusCode::CREATED, "{waived}");
    let undo = format!(
        "/grain-debts/waivers/{}/reverse",
        waived["data"]["action_id"].as_str().unwrap()
    );
    let why = json!({ "reason": "Acerto falado de novo" });
    let (status, out) = world.call("POST", &undo, Some(why)).await;
    assert_eq!(status, StatusCode::OK, "{out}");
    let offset = json!({
        "owner_id": partner, "product_id": world.soy, "harvest_id": world.harvest,
        "from_harvest_id": null, "quantity": 400, "expected_open_quantity": 1_000
    });
    let (status, offset) = world
        .call("POST", "/grain-debts/offset", Some(offset))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{offset}");
    let (status, out) = world
        .reverse_by_id(offset["data"]["movement_id"].as_str().unwrap(), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{out}");
    assert_eq!(world.reversals().await, 4);

    api.dispatcher.deliver_pending().await;

    let left: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT event_type, last_error FROM outbox.events
         WHERE attempts > 0 OR event_type = 'MovementRegistered'",
    )
    .fetch_all(&api.pool)
    .await
    .unwrap();
    assert!(left.is_empty(), "{left:?}");
}
