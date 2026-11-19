//! Wave 0 (tests first) of #82, negative manual movements: a `Correction`
//! transfer and a decrease adjustment may take a partner below zero with
//! `confirm_negative_balance`; without it the refusal carries the current and
//! resulting balance; the company's own stock never goes negative. Black box
//! through the HTTP router with Postgres. The error payload's field names
//! (`error.balance.*`) follow ADR 0031 D3.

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

const BELOW: i64 = 139_634_940;
const MOVED: i64 = 75_926_040;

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
async fn ac4_company_stock_refuses_a_correction_or_decrease_beyond_its_balance_even_confirmed(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;
    let before = world.movement_count().await;

    for confirm in [None, Some(false), Some(true)] {
        for body in [
            world.correction(None, Some(&b), MOVED, confirm),
            world.decrease(None, MOVED, confirm),
        ] {
            let refused = world.refused_as(body, "insufficient_stock").await;
            assert_eq!(
                refused["error"]["message"], "Saldo insuficiente no estoque da companhia.",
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
