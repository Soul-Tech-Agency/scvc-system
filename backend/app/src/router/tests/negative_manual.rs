//! Wave 0 (tests first) of #82, negative manual movements: a `Correction`
//! transfer and a decrease adjustment may take a partner below zero with
//! `confirm_negative_balance`; without it the refusal carries the current and
//! resulting balance; the company's own grain follows the same rule (EST-10).
//! Black box through the HTTP router with Postgres. The error payload's field
//! names (`error.balance.*`) follow ADR 0031 D3.

use super::*;

impl NegativeStockWorld<'_> {
    async fn negative_partner(
        &self,
        name: &str,
        phone: &str,
        document: &str,
        below: i64,
    ) -> String {
        let partner = self.producer(name, phone, document).await;
        let (status, out) = self
            .call(
                "POST",
                "/movements",
                Some(json!({ "kind": "exit", "confirm_negative_balance": true, "lines": [{ "product_id": self.soy, "owner_id": partner, "harvest_id": self.harvest, "quantity": below }] })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{out}");
        assert_eq!(self.balance_of(Some(&partner)).await, -below);
        partner
    }

    fn decrease(&self, owner: Option<&str>, quantity: i64, confirm: Option<bool>) -> Value {
        let mut body = json!({ "kind": "adjustment", "direction": "decrease", "reason": "Troca entre parceiros", "lines": [{ "product_id": self.soy, "owner_id": owner, "harvest_id": self.harvest, "quantity": quantity }] });
        if let Some(confirm) = confirm {
            body["confirm_negative_balance"] = json!(confirm);
        }
        body
    }

    fn correction(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        quantity: i64,
        confirm: Option<bool>,
    ) -> Value {
        let mut body = self.transfer("correction", from, to, quantity);
        body["reason"] = json!("Acerto");
        match confirm {
            Some(confirm) => body["confirm_negative_balance"] = json!(confirm),
            None => {
                body.as_object_mut()
                    .unwrap()
                    .remove("confirm_negative_balance");
            }
        }
        body
    }

    async fn refused_as(&self, body: Value, code: &str) -> Value {
        let (status, answer) = self.call("POST", "/movements", Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["code"], code, "{answer}");
        answer
    }

    async fn integration_key(&self, permissions: &[&str]) -> String {
        let (status, key) = self
            .call(
                "POST",
                "/integration-keys",
                Some(json!({ "name": format!("Chave {}", permissions.join(" ")), "permissions": permissions })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{key}");
        format!("Bearer {}", key["key"].as_str().unwrap())
    }

    async fn movement_count(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM inventory.movements")
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }
}

const BELOW: i64 = 97_418_530;
const MOVED: i64 = 48_315_620;

#[sqlx::test]
async fn ac1_a_confirmed_correction_takes_a_negative_partner_further_below_zero(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .negative_partner("Parceiro A", "(14) 98888-7001", "529.982.247-25", BELOW)
        .await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;

    let (status, out) = world
        .call(
            "POST",
            "/movements",
            Some(world.correction(Some(&a), Some(&b), MOVED, Some(true))),
        )
        .await;

    assert_eq!(status, StatusCode::CREATED, "{out}");
    assert_eq!(world.balance_of(Some(&a)).await, -(BELOW + MOVED));
    assert_eq!(world.balance_of(Some(&b)).await, MOVED);
    assert_eq!(out["negative_balances"][0]["owner_id"], a.as_str(), "{out}");
    assert_eq!(
        out["negative_balances"][0]["quantity"],
        -(BELOW + MOVED),
        "{out}"
    );
}

#[sqlx::test]
async fn ac2_a_confirmed_decrease_adjustment_takes_a_negative_partner_further_below_zero(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .negative_partner("Parceiro A", "(14) 98888-7001", "529.982.247-25", BELOW)
        .await;

    let (status, out) = world
        .call(
            "POST",
            "/movements",
            Some(world.decrease(Some(&a), MOVED, Some(true))),
        )
        .await;

    assert_eq!(status, StatusCode::CREATED, "{out}");
    assert_eq!(world.balance_of(Some(&a)).await, -(BELOW + MOVED));
    assert_eq!(
        out["negative_balances"][0]["quantity"],
        -(BELOW + MOVED),
        "{out}"
    );
}

#[sqlx::test]
async fn ac1_ac2_a_partner_with_a_positive_balance_goes_below_zero_when_confirmed(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .producer("Parceiro A", "(14) 98888-7001", "529.982.247-25")
        .await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;
    let (status, up) = world
        .call(
            "POST",
            "/movements",
            Some(json!({ "kind": "adjustment", "direction": "increase", "reason": "Saldo inicial", "lines": [{ "product_id": world.soy, "owner_id": a, "harvest_id": world.harvest, "quantity": 1_000_000 }] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{up}");

    let (status, out) = world
        .call(
            "POST",
            "/movements",
            Some(world.correction(Some(&a), Some(&b), 3_000_000, Some(true))),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    let (status, out) = world
        .call(
            "POST",
            "/movements",
            Some(world.decrease(Some(&a), 500_000, Some(true))),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{out}");

    assert_eq!(world.balance_of(Some(&a)).await, -2_500_000);
    assert_eq!(world.balance_of(Some(&b)).await, 3_000_000);
}

#[sqlx::test]
async fn ac3_without_the_flag_a_correction_or_decrease_is_refused_with_the_current_and_resulting_balance(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .negative_partner("Parceiro A", "(14) 98888-7001", "529.982.247-25", BELOW)
        .await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;
    let before = world.movement_count().await;

    for body in [
        world.correction(Some(&a), Some(&b), MOVED, None),
        world.correction(Some(&a), Some(&b), MOVED, Some(false)),
        world.decrease(Some(&a), MOVED, None),
        world.decrease(Some(&a), MOVED, Some(false)),
    ] {
        let refused = world.refused_as(body, "negative_balance_unconfirmed").await;
        let balance = &refused["error"]["balance"];
        assert_eq!(refused["error"]["field"], "lines.0.quantity", "{refused}");
        assert_eq!(balance["index"], 0, "{refused}");
        assert_eq!(balance["line"], 0, "{refused}");
        assert_eq!(balance["owner_id"], a.as_str(), "{refused}");
        assert_eq!(balance["product_id"], world.soy.as_str(), "{refused}");
        assert_eq!(balance["harvest_id"], world.harvest.as_str(), "{refused}");
        assert_eq!(balance["current"], -BELOW, "{refused}");
        assert_eq!(balance["resulting"], -(BELOW + MOVED), "{refused}");
    }

    assert_eq!(world.movement_count().await, before);
    assert_eq!(world.balance_of(Some(&a)).await, -BELOW);
    assert_eq!(world.balance_of(Some(&b)).await, 0);
}

#[sqlx::test]
async fn ac4_the_company_grain_is_corrected_or_decreased_below_zero_only_once_confirmed(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;
    let before = world.movement_count().await;

    for confirm in [None, Some(false)] {
        for body in [
            world.correction(None, Some(&b), MOVED, confirm),
            world.decrease(None, MOVED, confirm),
        ] {
            let refused = world.refused_as(body, "negative_balance_unconfirmed").await;
            assert_eq!(
                refused["error"]["message"],
                "O estoque da companhia não tem essa quantidade nesse saldo. Se lançar assim, ele fica negativo.",
                "{refused}"
            );
            let balance = &refused["error"]["balance"];
            assert_eq!(balance["owner_id"], Value::Null, "{refused}");
            assert_eq!(balance["current"], 0, "{refused}");
            assert_eq!(balance["resulting"], -MOVED, "{refused}");
        }
    }

    assert_eq!(world.movement_count().await, before);
    assert_eq!(world.balance_of(None).await, 0);
    assert_eq!(world.balance_of(Some(&b)).await, 0);

    for body in [
        world.correction(None, Some(&b), MOVED, Some(true)),
        world.decrease(None, MOVED, Some(true)),
    ] {
        let (status, out) = world.call("POST", "/movements", Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{out}");
        assert_eq!(out["negative_balances"][0]["owner_id"], Value::Null);
    }
    assert_eq!(world.balance_of(None).await, -2 * MOVED);
    assert_eq!(world.balance_of(Some(&b)).await, MOVED);
}

#[sqlx::test]
async fn ac3_a_refused_unconfirmed_line_writes_no_balance_row(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let c = world
        .producer("Parceiro C", "(14) 98888-7003", "529.982.247-25")
        .await;
    let rows = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM inventory.stock_balances")
            .fetch_one(&api.pool)
            .await
            .unwrap()
    };
    let before = rows().await;

    let refused = world
        .refused_as(
            world.decrease(Some(&c), MOVED, None),
            "negative_balance_unconfirmed",
        )
        .await;

    assert_eq!(refused["error"]["balance"]["current"], 0, "{refused}");
    assert_eq!(
        refused["error"]["balance"]["resulting"], -MOVED,
        "{refused}"
    );
    assert_eq!(rows().await, before);
}

#[sqlx::test]
async fn ac3_a_member_without_stock_balance_read_gets_the_key_but_not_the_quantities(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .negative_partner("Parceiro A", "(14) 98888-7001", "529.982.247-25", BELOW)
        .await;
    let key = world.integration_key(&["movement:create"]).await;
    let (status, _, refused) = api
        .call(
            "POST",
            "/movements",
            Some(&key),
            None,
            Some(world.decrease(Some(&a), MOVED, None)),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(
        refused["error"]["code"], "negative_balance_unconfirmed",
        "{refused}"
    );
    assert_eq!(
        refused["error"]["balance"]["owner_id"],
        a.as_str(),
        "{refused}"
    );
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
}

#[sqlx::test]
async fn l2_an_integration_key_cannot_confirm_a_correction_or_decrease_below_zero(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .negative_partner("Parceiro A", "(14) 98888-7001", "529.982.247-25", BELOW)
        .await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;
    let key = world
        .integration_key(&["movement:create", "stock_balance:read"])
        .await;

    for body in [
        world.correction(Some(&a), Some(&b), MOVED, Some(true)),
        world.decrease(Some(&a), MOVED, Some(true)),
    ] {
        let (status, _, refused) = api
            .call("POST", "/movements", Some(&key), None, Some(body))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(
            refused["error"]["code"], "negative_balance_unconfirmed",
            "{refused}"
        );
    }
    assert_eq!(world.balance_of(Some(&a)).await, -BELOW);
}

async fn without_harvest(api: &Running, product: &str, owner: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT COALESCE(sum(quantity), 0)::bigint FROM inventory.stock_balances
         WHERE product_id = $1 AND owner_id = $2 AND harvest_id IS NULL",
    )
    .bind(product.parse::<Uuid>().unwrap())
    .bind(owner.parse::<Uuid>().unwrap())
    .fetch_one(&api.pool)
    .await
    .unwrap()
}

#[sqlx::test]
async fn ac8_a_negative_harvest_balance_and_a_positive_balance_without_harvest_are_never_netted(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .negative_partner("Parceiro A", "(14) 98888-7001", "529.982.247-25", BELOW)
        .await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;
    let (status, up) = world
        .call(
            "POST",
            "/movements",
            Some(json!({ "kind": "adjustment", "direction": "increase", "reason": "Saldo sem safra", "lines": [{ "product_id": world.soy, "owner_id": a, "quantity": 2 * MOVED }] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{up}");

    let refused = world
        .refused_as(
            world.correction(Some(&a), Some(&b), MOVED, None),
            "negative_balance_unconfirmed",
        )
        .await;
    assert_eq!(
        refused["error"]["balance"]["harvest_id"],
        world.harvest.as_str(),
        "{refused}"
    );
    assert_eq!(refused["error"]["balance"]["current"], -BELOW, "{refused}");

    let (status, out) = world
        .call(
            "POST",
            "/movements",
            Some(json!({ "kind": "adjustment", "direction": "decrease", "reason": "Troca", "lines": [{ "product_id": world.soy, "owner_id": a, "quantity": MOVED }] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    assert_eq!(out["negative_balances"], json!([]), "{out}");

    assert_eq!(world.balance_of(Some(&a)).await, -BELOW);
    assert_eq!(without_harvest(&api, &world.soy, &a).await, MOVED);
}

#[sqlx::test]
async fn ac9_a_partners_product_outside_grain_goes_below_zero_on_a_confirmed_correction_or_decrease(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .producer("Parceiro A", "(14) 98888-7001", "529.982.247-25")
        .await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;
    let diesel = world
        .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
        .await;
    let decrease = |confirm: bool| json!({ "kind": "adjustment", "direction": "decrease", "reason": "Inventário", "confirm_negative_balance": confirm, "lines": [{ "product_id": diesel, "owner_id": a, "quantity": 1_000 }] });

    let refused = world
        .refused_as(decrease(false), "negative_balance_unconfirmed")
        .await;
    assert_eq!(
        refused["error"]["message"],
        "O produtor não tem essa quantidade deste produto no estoque. Se lançar assim, o saldo dele fica negativo.",
        "{refused}"
    );
    assert_eq!(refused["error"]["balance"]["unit"], "liter", "{refused}");
    assert_eq!(
        refused["error"]["balance"]["harvest_id"],
        Value::Null,
        "{refused}"
    );

    let (status, out) = world.call("POST", "/movements", Some(decrease(true))).await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    let (status, out) = world
        .call(
            "POST",
            "/movements",
            Some(json!({ "kind": "transfer", "transfer_purpose": "correction", "confirm_negative_balance": true, "lines": [
                { "product_id": diesel, "owner_id": a, "quantity": 500 },
                { "product_id": diesel, "owner_id": b, "quantity": 500 }
            ] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{out}");

    assert_eq!(without_harvest(&api, &diesel, &a).await, -1_500);
    assert_eq!(without_harvest(&api, &diesel, &b).await, 500);
}

#[sqlx::test]
async fn ac13_the_stored_audit_record_marks_a_confirmed_negative_and_ac6_not_an_ignored_flag(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .negative_partner("Parceiro A", "(14) 98888-7001", "529.982.247-25", BELOW)
        .await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;
    let (status, confirmed) = world
        .call(
            "POST",
            "/movements",
            Some(world.decrease(Some(&a), MOVED, Some(true))),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{confirmed}");
    let (status, up) = world
        .call(
            "POST",
            "/movements",
            Some(json!({ "kind": "adjustment", "direction": "increase", "reason": "Saldo", "lines": [{ "product_id": world.soy, "owner_id": b, "harvest_id": world.harvest, "quantity": MOVED }] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{up}");
    let (status, ignored) = world
        .call(
            "POST",
            "/movements",
            Some(world.decrease(Some(&b), MOVED, Some(true))),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{ignored}");
    api.dispatcher.deliver_pending().await;

    let after = |id: Value| {
        let pool = api.pool.clone();
        async move {
            sqlx::query_scalar::<_, Value>(
                "SELECT after FROM audit.change_records
                 WHERE action = 'inventory.movement.register' AND entity_id = $1",
            )
            .bind(id.as_str().unwrap().parse::<Uuid>().unwrap())
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let marked = after(confirmed["data"]["id"].clone()).await;
    assert_eq!(marked["negative_balance_confirmed"], true, "{marked}");
    assert!(marked.get("channel").is_none(), "{marked}");
    assert_eq!(
        marked["negative_balances"][0]["quantity"],
        -(BELOW + MOVED),
        "{marked}"
    );
    let unmarked = after(ignored["data"]["id"].clone()).await;
    assert!(
        unmarked.get("negative_balance_confirmed").is_none(),
        "{unmarked}"
    );
}

impl NegativeStockWorld<'_> {
    fn increase(&self, owner: Option<&str>, quantity: i64) -> Value {
        json!({ "kind": "adjustment", "direction": "increase", "reason": "Troca entre parceiros", "lines": [{ "product_id": self.soy, "owner_id": owner, "harvest_id": self.harvest, "quantity": quantity }] })
    }

    async fn batch(&self, path: &str, movements: Vec<Value>) -> (StatusCode, Value) {
        self.call("POST", path, Some(json!({ "movements": movements })))
            .await
    }

    async fn state(&self) -> (i64, i64, i64, i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM inventory.movements),
                    (SELECT count(*) FROM inventory.movement_lines),
                    (SELECT count(*) FROM inventory.stock_balances),
                    (SELECT COALESCE(sum(quantity), 0)::bigint FROM inventory.stock_balances),
                    (SELECT count(*) FROM outbox.events WHERE event_type <> 'RequestHandled')",
        )
        .fetch_one(&self.api.pool)
        .await
        .unwrap()
    }
}

const BATCH: &str = "/movements/batch";
const BATCH_PREVIEW: &str = "/movements/batch/preview";

#[sqlx::test]
async fn s2_ac14_a_batch_whose_last_item_fails_writes_nothing(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;
    let before = world.state().await;

    let (status, refused) = world
        .batch(
            BATCH,
            vec![
                world.increase(Some(&b), MOVED),
                world.decrease(None, MOVED, None),
            ],
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(
        refused["error"]["code"], "negative_balance_unconfirmed",
        "{refused}"
    );
    assert_eq!(refused["error"]["index"], 1, "{refused}");
    assert_eq!(refused["error"]["field"], "lines.0.quantity", "{refused}");
    assert_eq!(refused["error"]["balance"]["index"], 1, "{refused}");
    assert_eq!(
        refused["error"]["balance"]["owner_id"],
        Value::Null,
        "{refused}"
    );
    assert_eq!(world.state().await, before);
}

#[sqlx::test]
async fn s2_ac14_a_batch_whose_first_item_fails_writes_nothing(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .negative_partner("Parceiro A", "(14) 98888-7001", "529.982.247-25", BELOW)
        .await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;
    let before = world.state().await;

    let (status, refused) = world
        .batch(
            BATCH,
            vec![
                world.decrease(Some(&a), MOVED, None),
                world.increase(Some(&b), MOVED),
            ],
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(
        refused["error"]["code"], "negative_balance_unconfirmed",
        "{refused}"
    );
    assert_eq!(refused["error"]["index"], 0, "{refused}");
    assert_eq!(refused["error"]["balance"]["current"], -BELOW, "{refused}");
    assert_eq!(world.state().await, before);
}

#[sqlx::test]
async fn s2_ac14_a_confirmed_batch_registers_every_movement_in_item_order(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .negative_partner("Parceiro A", "(14) 98888-7001", "529.982.247-25", BELOW)
        .await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;

    let (status, out) = world
        .batch(
            BATCH,
            vec![
                world.increase(Some(&b), 1_000),
                world.correction(Some(&a), Some(&b), MOVED, Some(true)),
            ],
        )
        .await;

    assert_eq!(status, StatusCode::CREATED, "{out}");
    assert_eq!(out["data"][0]["kind"], "adjustment", "{out}");
    assert_eq!(out["data"][1]["kind"], "transfer", "{out}");
    assert_eq!(
        out["negative_balances"],
        json!([{
            "index": 1, "product_id": world.soy, "owner_id": a, "harvest_id": world.harvest,
            "quantity": -(BELOW + MOVED),
        }]),
        "{out}"
    );
    assert_eq!(world.balance_of(Some(&a)).await, -(BELOW + MOVED));
    assert_eq!(world.balance_of(Some(&b)).await, MOVED + 1_000);
}

#[sqlx::test]
async fn s2_ac22_two_decreases_of_one_partner_count_in_sequence_in_the_preview_and_the_write(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .producer("Parceiro A", "(14) 98888-7001", "529.982.247-25")
        .await;
    let (status, up) = world
        .call(
            "POST",
            "/movements",
            Some(world.increase(Some(&a), 1_000_000)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{up}");
    let unflagged = || {
        vec![
            world.decrease(Some(&a), 600_000, None),
            world.decrease(Some(&a), 600_000, None),
        ]
    };

    let (status, preview) = world.batch(BATCH_PREVIEW, unflagged()).await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(
        preview["data"],
        json!({
            "balance_checked": true,
            "balances": [
                {
                    "index": 0, "line": 0, "product_id": world.soy, "owner_id": a,
                    "harvest_id": world.harvest, "unit": "kilogram",
                    "current": 1_000_000, "resulting": 400_000, "below_zero": false,
                },
                {
                    "index": 1, "line": 0, "product_id": world.soy, "owner_id": a,
                    "harvest_id": world.harvest, "unit": "kilogram",
                    "current": 400_000, "resulting": -200_000, "below_zero": true,
                },
            ],
            "negative_balances": [{
                "index": 1, "line": 0, "product_id": world.soy, "owner_id": a,
                "harvest_id": world.harvest, "unit": "kilogram",
                "current": 400_000, "resulting": -200_000, "confirmation_required": true,
            }],
        }),
        "{preview}"
    );

    let (status, refused) = world.batch(BATCH, unflagged()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(
        refused["error"]["code"], "negative_balance_unconfirmed",
        "{refused}"
    );
    assert_eq!(refused["error"]["index"], 1, "{refused}");
    assert_eq!(refused["error"]["balance"]["current"], 400_000, "{refused}");
    assert_eq!(
        refused["error"]["balance"]["resulting"], -200_000,
        "{refused}"
    );
    assert_eq!(world.balance_of(Some(&a)).await, 1_000_000);

    let (status, out) = world
        .batch(
            BATCH,
            vec![
                world.decrease(Some(&a), 600_000, None),
                world.decrease(Some(&a), 600_000, Some(true)),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    assert_eq!(out["negative_balances"][0]["index"], 1, "{out}");
    assert_eq!(out["negative_balances"][0]["quantity"], -200_000, "{out}");
    assert_eq!(world.balance_of(Some(&a)).await, -200_000);
}

#[sqlx::test]
async fn s2_d5_the_preview_writes_nothing_not_even_a_zero_balance_row(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .negative_partner("Parceiro A", "(14) 98888-7001", "529.982.247-25", BELOW)
        .await;
    let c = world
        .producer("Parceiro C", "(14) 98888-7003", "111.444.777-35")
        .await;
    api.dispatcher.deliver_pending().await;
    let before = world.state().await;
    let audit = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM audit.change_records")
            .fetch_one(&api.pool)
            .await
            .unwrap()
    };
    let audited = audit().await;

    let (status, preview) = world
        .batch(
            BATCH_PREVIEW,
            vec![
                world.correction(Some(&a), Some(&c), MOVED, None),
                world.decrease(Some(&c), MOVED, None),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(
        preview["data"]["negative_balances"]
            .as_array()
            .unwrap()
            .len(),
        1,
        "{preview}"
    );
    api.dispatcher.deliver_pending().await;

    assert_eq!(world.state().await, before);
    assert_eq!(audit().await, audited);
}

#[sqlx::test]
async fn s2_ac21_ac23_the_preview_refuses_what_the_write_would_with_the_item_index(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;
    let mut long = world.increase(Some(&b), 1_000);
    long["reason"] = json!("a".repeat(10_001));
    let loss = json!({ "kind": "loss", "reason": "Quebra", "confirm_negative_balance": true, "lines": [{ "product_id": world.soy, "owner_id": b, "harvest_id": world.harvest, "quantity": MOVED }] });

    for path in [BATCH_PREVIEW, BATCH] {
        let (status, refused) = world
            .batch(path, vec![world.increase(Some(&b), 1_000), long.clone()])
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path} {refused}");
        assert_eq!(refused["error"]["code"], "invalid", "{refused}");
        assert_eq!(refused["error"]["field"], "reason", "{refused}");
        assert_eq!(refused["error"]["index"], 1, "{refused}");
        assert_eq!(
            refused["error"]["message"], "O motivo deve ter no máximo 10.000 caracteres.",
            "{refused}"
        );

        let (status, refused) = world.batch(path, vec![loss.clone()]).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path} {refused}");
        assert_eq!(refused["error"]["code"], "insufficient_stock", "{refused}");
        assert_eq!(
            refused["error"]["message"], "Saldo insuficiente.",
            "{refused}"
        );
        assert_eq!(refused["error"]["balance"]["current"], 0, "{refused}");
    }
    assert_eq!(world.balance_of(Some(&b)).await, 0);
}

#[sqlx::test]
async fn s2_a_batch_holds_one_to_fifty_movements(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;

    for path in [BATCH_PREVIEW, BATCH] {
        for count in [0, 51] {
            let (status, refused) = world
                .batch(path, vec![world.increase(Some(&b), 1); count])
                .await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path} {refused}");
            assert_eq!(refused["error"]["field"], "movements", "{refused}");
        }
    }
    let (status, out) = world
        .batch(BATCH, vec![world.increase(Some(&b), 1); 50])
        .await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    assert_eq!(world.balance_of(Some(&b)).await, 50);
}

#[sqlx::test]
async fn s2_l2_an_integration_key_gets_403_on_both_batch_routes(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;
    let key = world
        .integration_key(&["movement:create", "stock_balance:read"])
        .await;

    for path in [BATCH_PREVIEW, BATCH] {
        let (status, _, refused) = api
            .call(
                "POST",
                path,
                Some(&key),
                None,
                Some(json!({ "movements": [world.increase(Some(&b), 1)] })),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path} {refused}");
    }
    assert_eq!(world.balance_of(Some(&b)).await, 0);
}

#[sqlx::test]
async fn s2_a_held_balance_lock_answers_409_contention_and_writes_nothing(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .negative_partner("Parceiro A", "(14) 98888-7001", "529.982.247-25", BELOW)
        .await;
    let before = world.state().await;
    let mut holder = api.pool.begin().await.unwrap();
    sqlx::query("SELECT quantity FROM inventory.stock_balances WHERE owner_id = $1 FOR UPDATE")
        .bind(a.parse::<Uuid>().unwrap())
        .fetch_all(&mut *holder)
        .await
        .unwrap();

    for path in [BATCH_PREVIEW, BATCH] {
        let started = std::time::Instant::now();
        let (status, refused) = world
            .batch(path, vec![world.decrease(Some(&a), MOVED, Some(true))])
            .await;
        assert_eq!(status, StatusCode::CONFLICT, "{path} {refused}");
        assert_eq!(refused["error"]["code"], "contention", "{refused}");
        assert_eq!(
            refused["error"]["message"],
            "Outra operação está usando estes saldos agora. Tente de novo em instantes.",
            "{refused}"
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "{path}"
        );
    }
    holder.rollback().await.unwrap();

    assert_eq!(world.state().await, before);
}

#[sqlx::test]
async fn s2_l1_a_read_only_assistant_connection_gets_403_on_the_preview(pool: PgPool) {
    let Connected { api, access, .. } = connect_assistant(pool).await;

    let (status, refused) = mcp_send(
        &api.router,
        "POST",
        BATCH_PREVIEW,
        &access,
        None,
        &json!({ "movements": [] }),
    )
    .await;

    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
}

#[sqlx::test]
async fn s2_an_assistant_batch_needs_its_token_honours_its_flags_and_audits_its_batch(
    pool: PgPool,
) {
    let Connected {
        api,
        session,
        company,
        access,
    } = connect_assistant_with(pool, "full").await;
    let created = |path: &'static str, body: Value| {
        let api = &api;
        let session = session.clone();
        let company = company.clone();
        async move {
            let (status, _, answer) = api
                .call("POST", path, Some(&session), Some(&company), Some(body))
                .await;
            assert_eq!(status, StatusCode::CREATED, "{path} {answer}");
            answer["data"]["id"].as_str().unwrap().to_string()
        }
    };
    let soy = created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" })).await;
    let a = created("/partners", json!({ "name": "Parceiro A", "phone": "(14) 98888-7001", "document": "529.982.247-25", "types": ["producer"] })).await;
    let b = created("/partners", json!({ "name": "Parceiro B", "phone": "(14) 98888-7002", "document": "111.444.777-35", "types": ["producer"] })).await;
    let body = json!({ "movements": [
        { "kind": "adjustment", "direction": "increase", "reason": "Troca", "lines": [{ "product_id": soy, "owner_id": b, "quantity": 1_000 }] },
        { "kind": "transfer", "transfer_purpose": "correction", "confirm_negative_balance": true, "lines": [
            { "product_id": soy, "owner_id": a, "quantity": 1_000 },
            { "product_id": soy, "owner_id": b, "quantity": 1_000 }
        ] }
    ] });

    let (status, refused) = mcp_send(&api.router, "POST", BATCH, &access, None, &body).await;
    assert_ne!(status, StatusCode::CREATED, "{refused}");

    let (token, batch) = preview(&api.router, &access, &[("POST", BATCH, body.clone())]).await;
    let header = format!("{token}; item=0; batch={batch}");
    let (status, out) = mcp_send(&api.router, "POST", BATCH, &access, Some(&header), &body).await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    assert_eq!(out["negative_balances"][0]["index"], 1, "{out}");
    assert_eq!(out["negative_balances"][0]["quantity"], -1_000, "{out}");

    api.dispatcher.deliver_pending().await;
    let confirmation: Uuid = sqlx::query_scalar("SELECT id FROM auth.assistant_confirmations")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    let afters: Vec<Value> = sqlx::query_scalar(
        "SELECT after FROM audit.change_records WHERE action = 'inventory.movement.register_batch'",
    )
    .fetch_all(&api.pool)
    .await
    .unwrap();
    assert_eq!(afters.len(), 2);
    for after in &afters {
        assert_eq!(after["batch_id"], confirmation.to_string(), "{after}");
    }
    assert!(
        afters
            .iter()
            .any(|after| after["negative_balance_confirmed"] == true)
    );
}

/// ADR 0031 L-2 (Alicerce): the pre-merge number, a 50-movement preview's
/// p95 on this machine. Run on demand:
/// `cargo test -p app --bin app -- --ignored s2_measure_the_preview_of_fifty_movements --nocapture`.
#[sqlx::test]
#[ignore = "a measurement, not a check"]
async fn s2_measure_the_preview_of_fifty_movements(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let mut partners = Vec::new();
    for (index, document) in ["529.982.247-25", "111.444.777-35"].iter().enumerate() {
        partners.push(
            world
                .producer(
                    &format!("Parceiro {index}"),
                    &format!("(14) 98888-70{index:02}"),
                    document,
                )
                .await,
        );
    }
    let movements: Vec<Value> = (0..50)
        .map(|index| {
            if index % 2 == 0 {
                world.correction(Some(&partners[0]), Some(&partners[1]), 1_000, None)
            } else {
                world.decrease(Some(&partners[1]), 500, None)
            }
        })
        .collect();
    let mut took = Vec::new();
    for _ in 0..40 {
        let started = std::time::Instant::now();
        let (status, preview) = world.batch(BATCH_PREVIEW, movements.clone()).await;
        took.push(started.elapsed());
        assert_eq!(status, StatusCode::OK, "{preview}");
    }
    took.sort();
    let p95 = took[(took.len() * 95).div_ceil(100) - 1];
    println!(
        "preview of 50 movements over {} runs: p50 {:?}, p95 {:?}, max {:?}",
        took.len(),
        took[took.len() / 2],
        p95,
        took[took.len() - 1]
    );
}

#[sqlx::test]
/// AC-17 with mcp-assistant AC-14 (Calibre I-1): once the one-item batch confirmation has
/// finished, a resend answers its stored refusal and writes nothing.
async fn s2_ac17_a_refused_assistant_batch_sent_again_answers_the_same_and_never_writes(
    pool: PgPool,
) {
    let Connected {
        api,
        session,
        company,
        access,
    } = connect_assistant_with(pool, "full").await;
    let (status, _, product) = api
        .call(
            "POST",
            "/products",
            Some(&session),
            Some(&company),
            Some(json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{product}");
    let soy = product["data"]["id"].as_str().unwrap().to_string();
    let body = json!({ "movements": [
        { "kind": "adjustment", "direction": "decrease", "reason": "Inventário", "lines": [{ "product_id": soy, "quantity": 1_000 }] }
    ] });
    let (token, batch) = preview(&api.router, &access, &[("POST", BATCH, body.clone())]).await;
    let header = format!("{token}; item=0; batch={batch}");
    let movements = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM inventory.movements")
            .fetch_one(&api.pool)
            .await
            .unwrap()
    };

    let (first_status, first) =
        mcp_send(&api.router, "POST", BATCH, &access, Some(&header), &body).await;
    let (again_status, again) =
        mcp_send(&api.router, "POST", BATCH, &access, Some(&header), &body).await;

    assert_eq!(first_status, StatusCode::UNPROCESSABLE_ENTITY, "{first}");
    assert_eq!(first["error"]["code"], "insufficient_stock", "{first}");
    assert_eq!(first["error"]["index"], 0, "{first}");
    assert_eq!(again_status, StatusCode::UNPROCESSABLE_ENTITY, "{again}");
    assert_eq!(
        again,
        json!({ "error": { "code": "insufficient_stock", "message": first["error"]["message"] } })
    );
    assert_eq!(movements().await, 0);
}
