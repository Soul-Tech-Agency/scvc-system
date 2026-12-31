//! QA [Backend] H4 (ADR 0013 A1 note H4): `POST /purchases` of grain beyond
//! the producer's balance, through the HTTP router on a real database. Without
//! `confirm_negative_balance` it answers 422 `negative_balance_unconfirmed` and
//! writes nothing; with it the purchase is created, the producer's balance goes
//! negative and the answer carries `negative_balances`. The same holds for a
//! purchase priced by a purchase contract. The flag does not widen the
//! company's own stock or any non-purchase flow.

use super::*;

/// Rows a refused purchase must not leave behind, in this company.
async fn written(world: &NegativeStockWorld<'_>) -> [i64; 5] {
    let company = world.company.parse::<Uuid>().unwrap();
    let mut counts = [0; 5];
    for (slot, sql) in [
        "SELECT count(*) FROM finance.purchases WHERE company_id = $1",
        "SELECT count(*) FROM finance.titles WHERE company_id = $1",
        "SELECT count(*) FROM audit.change_records WHERE company_id = $1 AND action = 'finance.purchase.register'",
        "SELECT count(*) FROM outbox.events WHERE event_type = 'PurchaseRegistered' AND payload->>'company_id' = $1::text",
        "SELECT count(*) FROM inventory.movements WHERE company_id = $1",
    ]
    .into_iter()
    .enumerate()
    {
        counts[slot] = sqlx::query_scalar(sql)
            .bind(company)
            .fetch_one(&world.api.pool)
            .await
            .unwrap();
    }
    counts
}

fn purchase(world: &NegativeStockWorld<'_>, producer: &str, quantity: i64, confirm: bool) -> Value {
    json!({
        "producer_id": producer,
        "product_id": world.soy,
        "quantity": quantity,
        "purchased_on": chrono::Utc::now().with_timezone(&chrono_tz::America::Sao_Paulo).date_naive().to_string(),
        "harvest_id": world.harvest,
        "confirm_negative_balance": confirm
    })
}

fn company_exit(world: &NegativeStockWorld<'_>, quantity: i64, confirm: Option<bool>) -> Value {
    let mut body = json!({ "kind": "exit", "lines": [{
        "product_id": world.soy, "owner_id": null, "harvest_id": world.harvest, "quantity": quantity,
    }] });
    if let Some(confirm) = confirm {
        body["confirm_negative_balance"] = json!(confirm);
    }
    body
}

async fn refused_movement(world: &NegativeStockWorld<'_>, body: Value, code: &str) {
    let (status, answer) = world.call("POST", "/movements", Some(body)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer["error"]["code"], code, "{answer}");
}

fn with_contract(mut body: Value, contract: &str) -> Value {
    body["contract"] = json!({ "contract_id": contract });
    body
}

#[sqlx::test]
async fn qa_h4_a_purchase_beyond_the_balance_needs_the_flag_and_then_goes_negative(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    // 25 000 kg gross gives João 10 000 kg (166,67 sc) in the harvest.
    world
        .ticket("9401", "inbound", 25_000, ("15", "João", &joao))
        .await;
    world.to_stock().await;
    assert_eq!(world.balance_of(Some(&joao)).await, 10_000_000);
    let company_before = world.balance_of(None).await;

    // (a) 15 000 kg > 10 000 kg, no flag (absent): 422, nothing written.
    let before = written(&world).await;
    let mut absent = purchase(&world, &joao, 15_000_000, false);
    absent
        .as_object_mut()
        .unwrap()
        .remove("confirm_negative_balance");
    for body in [absent, purchase(&world, &joao, 15_000_000, false)] {
        let (status, refused) = world.call("POST", "/purchases", Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(
            refused["error"]["code"], "negative_balance_unconfirmed",
            "{refused}"
        );
    }
    // Read before delivering: a pending outbox event would show here.
    assert_eq!(
        written(&world).await,
        before,
        "a refused purchase wrote rows"
    );
    api.dispatcher.deliver_pending().await;
    assert_eq!(
        written(&world).await,
        before,
        "a refused purchase wrote rows"
    );
    assert_eq!(world.balance_of(Some(&joao)).await, 10_000_000);
    assert_eq!(world.balance_of(None).await, company_before);

    // (b) The same purchase confirmed: 201, the answer names the balance.
    let (status, bought) = world
        .call(
            "POST",
            "/purchases",
            Some(purchase(&world, &joao, 15_000_000, true)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{bought}");
    assert_eq!(
        bought["negative_balances"],
        json!([{
            "product_id": world.soy, "owner_id": joao,
            "harvest_id": world.harvest, "quantity": -5_000_000,
        }]),
        "{bought}"
    );
    api.dispatcher.deliver_pending().await;
    assert_eq!(world.balance_of(Some(&joao)).await, -5_000_000);
    // The purchase moves the grain into the company's stock: up, never down.
    assert_eq!(world.balance_of(None).await, company_before + 15_000_000);
    let after = written(&world).await;
    assert_eq!(after[0], before[0] + 1, "purchases");
    assert_eq!(after[2], before[2] + 1, "audit records");
    let audited: Value = sqlx::query_scalar(
        "SELECT after->'negative_balances' FROM audit.change_records
          WHERE entity_id = $1 AND action = 'finance.purchase.register'",
    )
    .bind(
        bought["data"]["id"]
            .as_str()
            .unwrap()
            .parse::<Uuid>()
            .unwrap(),
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(audited[0]["quantity"], -5_000_000, "{audited}");
}

#[sqlx::test]
async fn qa_h4_a_contract_purchase_beyond_the_balance_follows_the_same_rule(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    world
        .ticket("9411", "inbound", 25_000, ("15", "João", &joao))
        .await;
    world.to_stock().await;
    assert_eq!(world.balance_of(Some(&joao)).await, 10_000_000);
    let today = chrono::Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive();
    let contract = world
        .created(
            "/contracts",
            json!({
                "kind": "purchase", "partner_id": joao, "product_id": world.soy,
                "harvest_id": world.harvest, "quantity": 30_000_000,
                "delivery_from": (today - chrono::TimeDelta::days(10)).to_string(),
                "delivery_until": (today + chrono::TimeDelta::days(60)).to_string(),
                "pricing": "fixed", "price_per_sack": 12_000, "payment_modality": "on_delivery",
            }),
        )
        .await;
    let delivered = || async {
        world.get(&format!("/contracts/{contract}")).await["data"]["delivered"].clone()
    };
    let delivered_before = delivered().await;

    // (a) Without the flag: 422 and nothing written, the contract untouched.
    let before = written(&world).await;
    let (status, refused) = world
        .call(
            "POST",
            "/purchases",
            Some(with_contract(
                purchase(&world, &joao, 12_000_000, false),
                &contract,
            )),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(
        refused["error"]["code"], "negative_balance_unconfirmed",
        "{refused}"
    );
    // Read before delivering: a pending outbox event would show here.
    assert_eq!(
        written(&world).await,
        before,
        "a refused purchase wrote rows"
    );
    api.dispatcher.deliver_pending().await;
    assert_eq!(
        written(&world).await,
        before,
        "a refused purchase wrote rows"
    );
    assert_eq!(delivered().await, delivered_before);
    assert_eq!(world.balance_of(Some(&joao)).await, 10_000_000);

    // (b) With the flag: 201, priced by the contract, balance negative.
    let (status, bought) = world
        .call(
            "POST",
            "/purchases",
            Some(with_contract(
                purchase(&world, &joao, 12_000_000, true),
                &contract,
            )),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{bought}");
    assert_eq!(bought["data"]["contract_id"], contract.as_str(), "{bought}");
    assert_eq!(
        bought["negative_balances"],
        json!([{
            "product_id": world.soy, "owner_id": joao,
            "harvest_id": world.harvest, "quantity": -2_000_000,
        }]),
        "{bought}"
    );
    api.dispatcher.deliver_pending().await;
    assert_eq!(world.balance_of(Some(&joao)).await, -2_000_000);
    assert_eq!(delivered().await, json!(12_000_000));
    assert_eq!(written(&world).await[0], before[0] + 1);
}

#[sqlx::test]
async fn qa_h4_the_purchase_flag_does_not_widen_company_stock_or_other_flows(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    world
        .ticket("9421", "inbound", 25_000, ("15", "João", &joao))
        .await;
    world.to_stock().await;
    // A confirmed negative purchase of 15 000 kg: João -5 000 kg, company +15 000 kg.
    let (status, bought) = world
        .call(
            "POST",
            "/purchases",
            Some(purchase(&world, &joao, 15_000_000, true)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{bought}");
    api.dispatcher.deliver_pending().await;
    let company = world.balance_of(None).await;
    assert!(company >= 15_000_000, "company stock {company}");

    // The company's own stock still refuses going below zero, confirmed or not.
    for confirm in [None, Some(true)] {
        refused_movement(
            &world,
            company_exit(&world, company + 1_000_000, confirm),
            "insufficient_stock",
        )
        .await;
    }
    refused_movement(
        &world,
        world.transfer("sale", None, Some(&joao), company + 1_000_000),
        "insufficient_stock",
    )
    .await;
    // A purchase body never reaches /movements: the flag there is the
    // movement's own, whose partner exit rule is unchanged (ADR 0013).
    assert_eq!(world.balance_of(None).await, company);
    assert_eq!(world.balance_of(Some(&joao)).await, -5_000_000);

    // A non-grain product is still refused by /purchases, flag or not.
    let diesel = world
        .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
        .await;
    let mut body = purchase(&world, &joao, 1_000, true);
    body["product_id"] = json!(diesel);
    body.as_object_mut().unwrap().remove("harvest_id");
    let (status, refused) = world.call("POST", "/purchases", Some(body)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "product_not_grain", "{refused}");
}
