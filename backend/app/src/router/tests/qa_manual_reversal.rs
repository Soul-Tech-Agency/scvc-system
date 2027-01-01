//! QA [Backend], manual movement reversal S1 (ADR 0032, spec AC-1..AC-19),
//! black box through the HTTP router with Postgres. SQL only reads state or
//! seeds a finance closing row (finance has no closing route usable here
//! without a full harvest settlement).
//!
//! Beyond Bigorna's `manual_reversal::mr_*`: AC-19 (a field application after
//! the reversal costs the planting and the harvest once), AC-2/AC-3/AC-4 for
//! a loss with a harvest of use, a decrease adjustment and grain lines kept
//! in their harvest, AC-13 origins refused with nothing written (audit and
//! outbox included), AC-12 on the harvest of use with a full closing, AC-8's
//! limit, AC-16 isolation and permission, AC-5 for a member without
//! `stock_balance:read`.

use super::qa_78_s1a::{Person, add_member, person};
use super::*;

const NOT_REVERSIBLE: &str = "Este movimento não pode ser estornado.";

/// Movements, lines, balance rows, balance quantity and value sums,
/// inventory audit records, outbox rows other than `RequestHandled`, after
/// the pending outbox is delivered (audit records are written on delivery).
async fn qa_written(api: &Running) -> (i64, i64, i64, i64, i64, i64, i64) {
    api.dispatcher.deliver_pending().await;
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM inventory.movements),
                (SELECT count(*) FROM inventory.movement_lines),
                (SELECT count(*) FROM inventory.stock_balances),
                (SELECT COALESCE(sum(quantity), 0)::bigint FROM inventory.stock_balances),
                (SELECT COALESCE(sum(value), 0)::bigint FROM inventory.stock_balances),
                (SELECT count(*) FROM audit.change_records WHERE action LIKE 'inventory.movement.%'),
                (SELECT count(*) FROM outbox.events WHERE event_type <> 'RequestHandled')",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap()
}

/// The (quantity, value) of a balance row, `(0, 0)` when there is none.
async fn qa_balance(
    pool: &PgPool,
    product: &str,
    owner: Option<&str>,
    harvest: Option<&str>,
) -> (i64, i64) {
    sqlx::query_as(
        "SELECT COALESCE(sum(quantity), 0)::bigint, COALESCE(sum(value), 0)::bigint
         FROM inventory.stock_balances
         WHERE product_id = $1::uuid AND owner_id IS NOT DISTINCT FROM $2::uuid
           AND harvest_id IS NOT DISTINCT FROM $3::uuid",
    )
    .bind(product)
    .bind(owner)
    .bind(harvest)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A finance closing row for a harvest (full or partial), as in force.
async fn qa_close(pool: &PgPool, company: &str, harvest: &str, partial: bool) {
    let closing = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.harvest_closings (id, company_id, harvest_id, closed_at, closed_by, partial)
         VALUES ($1, $2::uuid, $3::uuid, now(), $1, $4)",
    )
    .bind(closing)
    .bind(company)
    .bind(harvest)
    .bind(partial)
    .execute(pool)
    .await
    .unwrap();
}

/// One request as the logged-in owner in a given company.
async fn qa_call(
    api: &Running,
    token: &str,
    company: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let (status, _, answer) = api
        .call(method, path, Some(token), Some(company), body)
        .await;
    (status, answer)
}

async fn qa_created(api: &Running, token: &str, company: &str, path: &str, body: Value) -> Value {
    let (status, answer) = qa_call(api, token, company, "POST", path, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{path} {answer}");
    answer
}

fn qa_id(answer: &Value) -> String {
    answer["data"]["id"].as_str().unwrap().to_string()
}

fn qa_today() -> chrono::NaiveDate {
    chrono::Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive()
}

/// The Score Flexi item of a harvest's costs, `(quantity, cost)`, `(0, 0)`
/// when it has none.
fn qa_cost_of(costs: &Value, product: &str) -> (i64, i64) {
    costs["data"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["product_id"] == product)
        .map_or((0, 0), |item| {
            (
                item["quantity"].as_i64().unwrap(),
                item["cost"].as_i64().unwrap(),
            )
        })
}

/// AC-19 (the user's test 4), with AC-1 on a farm: the exit of 10 L of Score
/// Flexi used in harvest X is reversed; a field application of 10 L on a
/// planting of X then takes the stock, costs the planting, and X's cost for
/// Score Flexi counts it once. The application's own exit stays not
/// reversible by hand (AC-13, origin `field_application`).
#[sqlx::test]
async fn qa_mr_ac19_a_field_application_after_the_reversal_costs_the_planting_and_the_harvest_once(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let (status, _, farm) = api
        .call(
            "POST",
            "/companies",
            Some(&token),
            None,
            Some(json!({ "name": "Fazenda Santa Rita", "document": "11.444.777/0001-61", "kind": "farm" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{farm}");
    let farm = qa_id(&farm);
    let today = qa_today();
    let post = |path: &'static str, body: Value| {
        let (api, token, farm) = (&api, token.clone(), farm.clone());
        async move { qa_created(api, &token, &farm, path, body).await }
    };
    let get = |path: String| {
        let (api, token, farm) = (&api, token.clone(), farm.clone());
        async move {
            let (status, answer) = qa_call(api, &token, &farm, "GET", &path, None).await;
            assert_eq!(status, StatusCode::OK, "{path} {answer}");
            answer
        }
    };
    let diesel = qa_id(&post("/products", json!({ "name": "Score Flexi", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" })).await);
    let harvest = qa_id(&post("/harvests", json!({ "name": "Soja 2026/27", "crop": "soybean", "starts_on": (today - chrono::TimeDelta::days(30)).to_string(), "ends_on": (today + chrono::TimeDelta::days(200)).to_string() })).await);
    let property = qa_id(&post("/properties", json!({ "name": "Sítio Boa Vista" })).await);
    let field = qa_id(
        &post(
            "/fields",
            json!({ "property_id": property, "name": "Talhão A", "area_m2": 242_000 }),
        )
        .await,
    );
    let planting = qa_id(
        &post(
            "/plantings",
            json!({ "field_id": field, "harvest_id": harvest }),
        )
        .await,
    );

    post("/movements", json!({ "kind": "entry", "lines": [{ "product_id": diesel, "quantity": 10_000, "cost": 261_543 }] })).await;
    let exit = qa_id(&post("/movements", json!({ "kind": "exit", "used_in_harvest_id": harvest, "lines": [{ "product_id": diesel, "quantity": 10_000 }] })).await);
    let costs = get(format!("/harvests/{harvest}/costs")).await;
    assert_eq!(qa_cost_of(&costs, &diesel), (10_000, 261_543), "{costs}");

    let (status, reversed) = qa_call(
        &api,
        &token,
        &farm,
        "POST",
        &format!("/movements/{exit}/reverse"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reversed}");
    assert_eq!(
        qa_balance(&api.pool, &diesel, None, None).await,
        (10_000, 261_543)
    );
    let costs = get(format!("/harvests/{harvest}/costs")).await;
    assert_eq!(qa_cost_of(&costs, &diesel), (0, 0), "{costs}");
    assert_eq!(costs["data"]["total"], 0, "{costs}");

    let application = post(
        "/field-applications",
        json!({ "planting_id": planting, "started_on": today.to_string(), "items": [{ "product_id": diesel, "dose_per_area": 10_000, "dose_area_unit": "alqueire_paulista", "quantity": 10_000 }] }),
    )
    .await;
    api.dispatcher.deliver_pending().await;
    api.dispatcher.deliver_pending().await;
    let application = get(format!("/field-applications/{}", qa_id(&application))).await;
    assert_eq!(
        application["data"]["stock_status"], "posted",
        "{application}"
    );
    assert_eq!(
        application["data"]["items"][0]["cost"], 261_543,
        "{application}"
    );

    assert_eq!(qa_balance(&api.pool, &diesel, None, None).await, (0, 0));
    let planted = get(format!("/plantings/{planting}/costs")).await;
    assert_eq!(planted["data"]["applications_total"], 261_543, "{planted}");
    let costs = get(format!("/harvests/{harvest}/costs")).await;
    assert_eq!(qa_cost_of(&costs, &diesel), (10_000, 261_543), "{costs}");
    assert_eq!(costs["data"]["total"], 261_543, "{costs}");

    let applied = application["data"]["items"][0]["movement_id"]
        .as_str()
        .unwrap()
        .to_string();
    let before = qa_written(&api).await;
    let (status, refused) = qa_call(
        &api,
        &token,
        &farm,
        "POST",
        &format!("/movements/{applied}/reverse"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(
        refused["error"],
        json!({ "code": "movement_not_reversible", "reason": "not_reversible", "message": NOT_REVERSIBLE })
    );
    assert_eq!(qa_written(&api).await, before);
}

/// AC-2, AC-3, AC-4 (Q-7): a loss with a harvest of use, a decrease
/// adjustment and an exit of grain in harvest H are each reversed: the
/// reversal's line stays in H (or in "sem safra" for the diesel), H's balance
/// comes back, the "sem safra" grain balance never moves, the loss's cost
/// leaves the harvest of use, and no reversal carries a harvest of use.
#[sqlx::test]
async fn qa_mr_ac2_ac3_ac4_a_loss_a_decrease_and_a_grain_exit_come_back_in_their_own_harvest(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let moved = |body: Value| {
        let world = &world;
        async move { world.created("/movements", body).await }
    };
    let soy_line = |harvest: Option<&str>, quantity: i64| json!({ "product_id": world.soy, "harvest_id": harvest, "quantity": quantity });
    moved(json!({ "kind": "entry", "lines": [soy_line(Some(&world.harvest), 5_000)] })).await;
    moved(json!({ "kind": "entry", "lines": [soy_line(None, 2_000)] })).await;
    let diesel = world
        .created("/products", json!({ "name": "Score Flexi", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
        .await;
    moved(json!({ "kind": "entry", "lines": [{ "product_id": diesel, "quantity": 30_000, "cost": 900_000 }] })).await;

    let grain = [
        moved(json!({ "kind": "exit", "lines": [soy_line(Some(&world.harvest), 1_000)] })).await,
        moved(json!({ "kind": "adjustment", "direction": "decrease", "reason": "Inventário", "lines": [soy_line(Some(&world.harvest), 500)] })).await,
        moved(json!({ "kind": "loss", "reason": "Quebra", "lines": [soy_line(Some(&world.harvest), 300)] })).await,
    ];
    let loss = moved(json!({ "kind": "loss", "reason": "Vazamento", "used_in_harvest_id": world.harvest, "lines": [{ "product_id": diesel, "quantity": 3_000 }] })).await;
    assert_eq!(
        qa_balance(&api.pool, &world.soy, None, Some(&world.harvest))
            .await
            .0,
        3_200
    );
    let costs = world
        .get(&format!("/harvests/{}/costs", world.harvest))
        .await;
    assert_eq!(qa_cost_of(&costs, &diesel), (3_000, 90_000), "{costs}");

    for (id, harvest, quantity) in [
        (&grain[0], Some(world.harvest.as_str()), 1_000),
        (&grain[1], Some(world.harvest.as_str()), 500),
        (&grain[2], Some(world.harvest.as_str()), 300),
        (&loss, None, 3_000),
    ] {
        let (status, out) = world
            .call("POST", &format!("/movements/{id}/reverse"), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{out}");
        let reversal = world
            .get(&format!(
                "/movements/{}",
                out["data"]["reversed_by_id"].as_str().unwrap()
            ))
            .await;
        let line = &reversal["data"]["lines"][0];
        assert_eq!(reversal["data"]["kind"], "reversal", "{reversal}");
        assert!(
            reversal["data"]["used_in_harvest_id"].is_null(),
            "{reversal}"
        );
        assert_eq!(line["harvest_id"], json!(harvest), "{reversal}");
        assert_eq!(line["quantity"], quantity, "{reversal}");
    }

    assert_eq!(
        qa_balance(&api.pool, &world.soy, None, Some(&world.harvest))
            .await
            .0,
        5_000
    );
    assert_eq!(qa_balance(&api.pool, &world.soy, None, None).await.0, 2_000);
    assert_eq!(
        qa_balance(&api.pool, &diesel, None, None).await,
        (30_000, 900_000)
    );
    let costs = world
        .get(&format!("/harvests/{}/costs", world.harvest))
        .await;
    assert_eq!(qa_cost_of(&costs, &diesel), (0, 0), "{costs}");
}

/// AC-13 and AC-9: a manual entry, a manual Correction transfer and an
/// already reversed exit are refused with their reason, and nothing is
/// written: no movement, line, balance, audit record or event.
#[sqlx::test]
async fn qa_mr_ac9_ac13_refused_reversals_write_nothing_at_all(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .producer("Parceiro A", "(14) 98888-7001", "529.982.247-25")
        .await;
    let b = world
        .producer("Parceiro B", "(14) 98888-7002", "111.444.777-35")
        .await;
    let line = |owner: Option<&str>, quantity: i64| json!({ "product_id": world.soy, "owner_id": owner, "harvest_id": world.harvest, "quantity": quantity });
    let entry = world
        .created(
            "/movements",
            json!({ "kind": "entry", "lines": [line(Some(&a), 5_000)] }),
        )
        .await;
    let correction = world
        .created("/movements", json!({ "kind": "transfer", "transfer_purpose": "correction", "lines": [line(Some(&a), 1_000), line(Some(&b), 1_000)] }))
        .await;
    let exit = world
        .created(
            "/movements",
            json!({ "kind": "exit", "lines": [line(Some(&a), 1_000)] }),
        )
        .await;
    let (status, out) = world
        .call("POST", &format!("/movements/{exit}/reverse"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{out}");
    api.dispatcher.deliver_pending().await;
    let before = qa_written(&api).await;

    for (id, reason, message) in [
        (&entry, "not_reversible", NOT_REVERSIBLE),
        (&correction, "not_reversible", NOT_REVERSIBLE),
        (
            &exit,
            "already_reversed",
            "Este movimento já foi estornado.",
        ),
    ] {
        let (status, refused) = world
            .call(
                "POST",
                &format!("/movements/{id}/reverse"),
                Some(json!({ "reason": "Tentativa", "confirm_negative_balance": true })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(
            refused["error"],
            json!({ "code": "movement_not_reversible", "reason": reason, "message": message })
        );
    }
    api.dispatcher.deliver_pending().await;
    assert_eq!(qa_written(&api).await, before);
}

/// AC-12 on the harvest of use (not a line harvest) with a **full** closing:
/// refused naming that harvest, nothing written; a closing of another
/// harvest of the company does not block.
#[sqlx::test]
async fn qa_mr_ac12_a_full_closing_of_the_harvest_of_use_refuses_and_another_harvest_does_not(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let today = qa_today();
    let other = world
        .created("/harvests", json!({ "name": "Milho safrinha", "crop": "corn", "starts_on": (today - chrono::TimeDelta::days(10)).to_string(), "ends_on": (today + chrono::TimeDelta::days(100)).to_string() }))
        .await;
    let diesel = world
        .created("/products", json!({ "name": "Score Flexi", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
        .await;
    world
        .created("/movements", json!({ "kind": "entry", "lines": [{ "product_id": diesel, "quantity": 20_000, "cost": 600_000 }] }))
        .await;
    let used = world
        .created("/movements", json!({ "kind": "exit", "used_in_harvest_id": world.harvest, "lines": [{ "product_id": diesel, "quantity": 10_000 }] }))
        .await;
    let elsewhere = world
        .created("/movements", json!({ "kind": "exit", "used_in_harvest_id": other, "lines": [{ "product_id": diesel, "quantity": 1_000 }] }))
        .await;
    qa_close(&api.pool, &world.company, &world.harvest, false).await;
    let before = qa_written(&api).await;

    let (status, refused) = world
        .call("POST", &format!("/movements/{used}/reverse"), None)
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(
        refused["error"],
        json!({
            "code": "harvest_closing_in_force", "harvest_id": world.harvest,
            "message": "A safra Soja atual está fechada. Reabra o fechamento da safra antes de estornar este movimento.",
        })
    );
    assert_eq!(qa_written(&api).await, before);
    let (status, out) = world
        .call("POST", &format!("/movements/{elsewhere}/reverse"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{out}");
}

/// AC-8: a reason over 10,000 characters is refused with its message and
/// nothing is written; a blank reason leaves the reversal without one.
#[sqlx::test]
async fn qa_mr_ac8_a_long_reason_is_refused_and_a_blank_one_is_none(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    world
        .created("/movements", json!({ "kind": "entry", "lines": [{ "product_id": world.soy, "harvest_id": world.harvest, "quantity": 3_000 }] }))
        .await;
    let exit = world
        .created("/movements", json!({ "kind": "exit", "lines": [{ "product_id": world.soy, "harvest_id": world.harvest, "quantity": 1_000 }] }))
        .await;
    let before = qa_written(&api).await;

    let (status, refused) = world
        .call(
            "POST",
            &format!("/movements/{exit}/reverse"),
            Some(json!({ "reason": "x".repeat(10_001) })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "invalid", "{refused}");
    assert_eq!(
        refused["error"]["message"], "O motivo deve ter no máximo 10.000 caracteres.",
        "{refused}"
    );
    assert_eq!(qa_written(&api).await, before);

    let (status, out) = world
        .call(
            "POST",
            &format!("/movements/{exit}/reverse"),
            Some(json!({ "reason": "   " })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{out}");
    let reversal = world
        .get(&format!(
            "/movements/{}",
            out["data"]["reversed_by_id"].as_str().unwrap()
        ))
        .await;
    assert!(reversal["data"]["reason"].is_null(), "{reversal}");
}

/// AC-16 and AC-5: another company's movement is not found and its balance
/// untouched; a member without `movement:create` gets 403; a member with it
/// but without `stock_balance:read` is refused without the numbers, and once
/// confirmed learns only which balance went below zero.
#[sqlx::test]
async fn qa_mr_ac16_ac5_isolation_permission_and_a_member_who_does_not_see_balances(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world
        .producer("Magno Filho", "(14) 98888-7001", "529.982.247-25")
        .await;
    let line = |quantity: i64| json!({ "product_id": world.soy, "owner_id": a, "harvest_id": world.harvest, "quantity": quantity });
    let increase = world
        .created("/movements", json!({ "kind": "adjustment", "direction": "increase", "reason": "Contagem", "lines": [line(5_000)] }))
        .await;
    world
        .created(
            "/movements",
            json!({ "kind": "exit", "lines": [line(4_000)] }),
        )
        .await;
    let reverse = format!("/movements/{increase}/reverse");

    let (status, _, farm) = api
        .call(
            "POST",
            "/companies",
            Some(&world.token),
            None,
            Some(json!({ "name": "Fazenda Santa Rita", "document": "11.444.777/0001-61", "kind": "farm" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{farm}");
    let before = qa_written(&api).await;
    let (status, out) = qa_call(
        &api,
        &world.token,
        &qa_id(&farm),
        "POST",
        &reverse,
        Some(json!({ "confirm_negative_balance": true })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{out}");
    assert_eq!(qa_written(&api).await, before);

    let owner = Person {
        id: Uuid::nil(),
        token: world.token.clone(),
    };
    let reader = person(
        &api,
        "Ana",
        "ana@example.com",
        "(14) 98888-7101",
        "123.456.789-09",
    )
    .await;
    let (status, body) = add_member(
        &api,
        &owner,
        &world.company,
        "ana@example.com",
        "restricted",
        &["movement:read", "stock_balance:read"],
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, out) = qa_call(&api, &reader.token, &world.company, "POST", &reverse, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{out}");
    assert_eq!(qa_written(&api).await, before);

    let clerk = person(
        &api,
        "Bia",
        "bia@example.com",
        "(14) 98888-7102",
        "111.444.777-35",
    )
    .await;
    let (status, body) = add_member(
        &api,
        &owner,
        &world.company,
        "bia@example.com",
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
    let (status, refused) =
        qa_call(&api, &clerk.token, &world.company, "POST", &reverse, None).await;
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
    assert!(
        refused["error"]["balance"]["current"].is_null(),
        "{refused}"
    );
    assert!(
        refused["error"]["balance"]["resulting"].is_null(),
        "{refused}"
    );
    assert_eq!(qa_written(&api).await, before);

    let (status, out) = qa_call(
        &api,
        &clerk.token,
        &world.company,
        "POST",
        &reverse,
        Some(json!({ "confirm_negative_balance": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{out}");
    assert_eq!(
        out["negative_balances"],
        json!([{ "product_id": world.soy, "owner_id": a, "harvest_id": world.harvest, "quantity": null }]),
        "{out}"
    );
    assert_eq!(
        qa_balance(&api.pool, &world.soy, Some(&a), Some(&world.harvest))
            .await
            .0,
        -4_000
    );
}
