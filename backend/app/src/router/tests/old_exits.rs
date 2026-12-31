//! #175: the old exits that would leave another harvest by today's rule. Black box, with the real
//! tickets around the stock.
use super::two_at_once::{own_grain, shipped};
use super::*;

const PATH: &str = "/movements/old-exits";
const SACK: i64 = 60_000;

/// Grain of an older harvest, typed now with a day before the loads.
async fn older_grain(world: &NegativeStockWorld<'_>, owner: Option<&str>, quantity: i64) -> String {
    let days_ago = |days: i64| {
        let today = chrono::Utc::now()
            .with_timezone(&chrono_tz::America::Sao_Paulo)
            .date_naive();
        (today - chrono::TimeDelta::days(days)).to_string()
    };
    let older = world
        .created("/harvests", json!({ "name": "Soja anterior", "crop": "soybean", "starts_on": days_ago(400), "ends_on": days_ago(31) }))
        .await;
    world
        .created(
            "/movements",
            json!({
                "kind": "entry",
                "occurred_at": format!("{}T12:00:00-03:00", days_ago(5)),
                "lines": [{ "product_id": world.soy, "owner_id": owner, "harvest_id": older, "quantity": quantity }]
            }),
        )
        .await;
    older
}

/// A sale of 10 t of the company's own grain, which left while there was no older grain. The
/// harvest it left still has 10 t.
async fn company_load(world: &NegativeStockWorld<'_>) -> String {
    let buyer = world
        .created(
            "/partners",
            json!({ "name": "Compradora", "phone": "(14) 98888-7778", "document": "111.444.777-35", "types": ["customer"] }),
        )
        .await;
    own_grain(world).await;
    let (_, sale) = shipped(world, &buyer, "9903").await;
    older_grain(world, None, 500 * SACK).await;
    sale
}

#[sqlx::test]
async fn a_load_that_left_before_the_older_grain_was_typed_is_listed_with_the_balances(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let producer = ("15", "João", joao.as_str());
    world.ticket("9901", "inbound", 45_000, producer).await;
    world.to_stock().await;
    let ticket = world.ticket("9902", "outbound", 33_000, producer).await;
    world.to_stock().await;
    let nothing = world.get(PATH).await;
    let older = older_grain(&world, Some(&joao), 200 * SACK).await;

    let list = world.get(PATH).await;

    assert_eq!(nothing["data"]["change_count"], 0, "{nothing}");
    assert_eq!(list["data"]["kept_count"], 0, "{list}");
    assert_eq!(list["data"]["change_count"], 1, "{list}");
    let load = &list["data"]["changes"][0];
    assert_eq!(load["ticket_id"], ticket.as_str(), "{list}");
    assert_eq!(load["ticket_code"], "TK-9902");
    assert_eq!(load["owner_name"], "João");
    assert_eq!(
        load["would_leave"],
        json!([
            { "harvest_id": older, "harvest_name": "Soja anterior", "quantity": 200 * SACK },
            { "harvest_id": world.harvest, "harvest_name": "Soja atual", "quantity": 100 * SACK },
        ])
    );
    let balances: Vec<_> = list["data"]["balances"]
        .as_array()
        .unwrap()
        .iter()
        .map(|balance| {
            let sacks = |field: &str| balance[field].as_i64().unwrap() / SACK;
            (&balance["harvest_name"], sacks("before"), sacks("after"))
        })
        .collect();
    assert_eq!(
        balances,
        [
            (&json!("Soja anterior"), 200, 0),
            (&json!("Soja atual"), 200, 400)
        ]
    );
    assert_eq!(world.balance_of(Some(&joao)).await, 200 * SACK);
}

#[sqlx::test]
async fn a_load_of_the_company_takes_its_sale_and_its_result_along(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let sale = company_load(&world).await;
    let purchases = world.get("/purchases").await;
    let purchase = purchases["data"][0]["id"].as_str().unwrap();
    for (path, price) in [
        (
            format!("/purchases/{purchase}"),
            json!({ "spot_price": {} }),
        ),
        (
            format!("/sales/{sale}"),
            json!({ "price_per_sack": 14_000 }),
        ),
    ] {
        let (status, answer) = world.call("PATCH", &path, Some(price)).await;
        assert_eq!(status, StatusCode::OK, "{path} {answer}");
    }
    let position = world.position().await;
    let (sold, result) = (&position["sold"], &position["gross_result"]);
    assert!(sold.is_i64() && result.is_i64(), "{position}");

    let list = world.get(PATH).await;

    assert_eq!(list["data"]["change_count"], 1, "{list}");
    let figures: Vec<Value> = list["data"]["balances"]
        .as_array()
        .unwrap()
        .iter()
        .map(|balance| {
            json!([
                balance["harvest_name"],
                balance["sold_before"],
                balance["sold_after"],
                balance["gross_result_before"],
                balance["gross_result_after"],
            ])
        })
        .collect();
    assert_eq!(
        figures,
        [
            json!(["Soja anterior", 0, sold, null, null]),
            json!(["Soja atual", sold, 0, result, null]),
        ]
    );
}

#[sqlx::test]
async fn the_closing_that_holds_a_load_shows_what_it_keeps(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    company_load(&world).await;
    world
        .created("/harvest-closings", json!({ "harvest_id": world.harvest }))
        .await;

    let list = world.get(PATH).await;

    assert_eq!(list["data"]["change_count"], 0, "{list}");
    assert_eq!(
        list["data"]["kept"][0]["reason"], "closed_harvest",
        "{list}"
    );
    assert_eq!(
        list["data"]["closings"],
        json!([{
            "harvest_id": world.harvest,
            "harvest_name": "Soja atual",
            "product_id": world.soy,
            "product_name": "Soja",
            "before": 10_000_000,
            "after": 20_000_000,
        }])
    );
}

#[sqlx::test]
async fn a_key_the_assistant_and_a_farm_are_refused(pool: PgPool) {
    let Connected {
        api,
        session,
        company,
        access,
    } = connect_assistant_with(pool, "full").await;
    let key = integration_key(&api, &session, &company, &["movement:read"]).await;
    let (status, _, farm) = api
        .call(
            "POST",
            "/companies",
            Some(&session),
            None,
            Some(json!({ "name": "Fazenda Exemplo", "document": "11.444.777/0001-61", "kind": "farm" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{farm}");
    let farm = farm["data"]["id"].as_str().unwrap();

    let (by_owner, _, _) = api
        .call("GET", PATH, Some(&session), Some(&company), None)
        .await;
    let (by_key, _, answer) = api.call("GET", PATH, Some(&key), None, None).await;
    let (by_assistant, _) = mcp_get(&api.router, PATH, &access, Some(MCP_SECRET)).await;
    let (in_a_farm, _, _) = api
        .call("GET", PATH, Some(&session), Some(farm), None)
        .await;

    assert_eq!(by_owner, StatusCode::OK);
    assert_eq!(by_key, StatusCode::FORBIDDEN, "{answer}");
    assert_eq!(answer["error"]["code"], "forbidden");
    assert_eq!(by_assistant, StatusCode::FORBIDDEN);
    assert_eq!(in_a_farm, StatusCode::NOT_FOUND);
}
