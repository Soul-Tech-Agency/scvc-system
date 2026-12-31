//! EST-12: the entry of a ticket whose grain was already bought is undone only after a person reads
//! what it does and accepts it. Black box through the router and the dispatcher, with the real
//! `weighing` and `finance` around the stock.
use super::qa_78_s1a::person;
use super::*;

const TICKET: i64 = 30_000_000;
const BOUGHT: i64 = 27_000_000;

async fn asked_to_undo(world: &NegativeStockWorld<'_>, ticket: &str) -> Value {
    let (status, answer) = world
        .call(
            "POST",
            &format!("/tickets/{ticket}/revert"),
            Some(json!({ "reason": "Peso errado" })),
        )
        .await;
    assert!(status.is_success(), "{answer}");
    world.api.dispatcher.deliver_pending().await;
    world.get(&format!("/tickets/{ticket}")).await["data"].clone()
}

async fn accept(world: &NegativeStockWorld<'_>, movement: &str, preview: &Value) {
    let (status, answer) = world
        .call(
            "POST",
            &format!("/movements/{movement}/reversal-acceptance"),
            Some(json!({ "preview_token": preview["preview_token"] })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{answer}");
}

/// The purchase as the screen reads it, its bill and what was paid of it.
async fn money(world: &NegativeStockWorld<'_>, purchase: &str) -> (Value, Vec<Value>) {
    let rows = sqlx::query_scalar(
        "SELECT to_jsonb(t) FROM finance.titles t
         UNION ALL SELECT to_jsonb(s) FROM finance.settlements s ORDER BY 1",
    )
    .fetch_all(&world.api.pool)
    .await
    .unwrap();
    (world.get(&format!("/purchases/{purchase}")).await, rows)
}

#[sqlx::test]
async fn an_entry_of_500_sacas_with_450_bought_is_undone_once_accepted_and_the_purchase_stays(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let ticket = world
        .ticket("9801", "inbound", 45_000, ("15", "João", &joao))
        .await;
    world.to_stock().await;
    assert_eq!(world.balance_of(Some(&joao)).await, TICKET);
    let today = chrono::Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive()
        .to_string();
    let purchase = world
        .created(
            "/purchases",
            json!({ "producer_id": joao, "product_id": world.soy, "quantity": BOUGHT,
                "purchased_on": today, "harvest_id": world.harvest, "spot_price": {} }),
        )
        .await;
    world.api.dispatcher.deliver_pending().await;
    let account = world
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0,
                "opening_on": "2026-01-01" }),
        )
        .await;
    let title: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.titles WHERE origin = 'purchase' AND origin_id = $1",
    )
    .bind(purchase.parse::<Uuid>().unwrap())
    .fetch_one(&api.pool)
    .await
    .unwrap();
    world
        .created(
            "/settlements",
            json!({ "title_id": title, "installment_number": 1, "account_id": account,
                "amount": 100_000, "settled_on": today }),
        )
        .await;
    let before = money(&world, &purchase).await;

    let refused = asked_to_undo(&world, &ticket).await;
    assert_eq!(refused["stock_status"], "posted", "{refused}");
    assert_eq!(refused["stock_rejection"], "insufficient_stock");
    let movement = refused["stock_movement_id"].as_str().unwrap();
    let preview = world
        .get(&format!("/movements/{movement}/reversal-preview"))
        .await["data"]
        .clone();
    assert_eq!(preview["balance_now"], TICKET - BOUGHT, "{preview}");
    assert_eq!(preview["balance_after"], -BOUGHT);
    assert_eq!(preview["uses_total"], 1);
    assert_eq!(preview["uses"][0]["kind"], "purchase");
    assert_eq!(preview["uses"][0]["purchase_id"], purchase.as_str());
    assert_eq!(preview["uses"][0]["description"], "Compra de Soja, João");
    assert_eq!(preview["blockers"], json!([]));
    assert_eq!(world.balance_of(Some(&joao)).await, TICKET - BOUGHT);

    accept(&world, movement, &preview).await;
    assert_eq!(world.balance_of(Some(&joao)).await, TICKET - BOUGHT);
    let undone = asked_to_undo(&world, &ticket).await;

    assert_eq!(undone["stock_status"], "reverted", "{undone}");
    assert_eq!(world.balance_of(Some(&joao)).await, -BOUGHT);
    assert_eq!(world.balance_of(None).await, BOUGHT);
    assert_eq!(money(&world, &purchase).await, before);
}

#[sqlx::test]
async fn the_history_hides_the_accepted_balances_from_who_may_not_read_balances(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let ticket = world
        .ticket("9802", "inbound", 45_000, ("15", "João", &joao))
        .await;
    world.to_stock().await;
    let ticket = world.get(&format!("/tickets/{ticket}")).await;
    let movement = ticket["data"]["stock_movement_id"].as_str().unwrap();
    let preview = world
        .get(&format!("/movements/{movement}/reversal-preview"))
        .await["data"]
        .clone();
    accept(&world, movement, &preview).await;
    api.dispatcher.deliver_pending().await;
    let maria = person(
        &api,
        "Maria",
        "maria@example.com",
        "(14) 97777-6666",
        "111.444.777-35",
    )
    .await;
    let member = json!({ "contact": "maria@example.com", "role": "restricted",
        "permissions": ["change_record:read"] });
    let (status, answer) = world.call("POST", "/members", Some(member)).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    let history =
        format!("/change-records?entity_id={movement}&action=inventory.movement.accept_reversal");

    let (status, _, hidden) = api
        .call(
            "GET",
            &history,
            Some(&maria.token),
            Some(&world.company),
            None,
        )
        .await;
    let shown = world.get(&history).await;

    assert_eq!(status, StatusCode::OK, "{hidden}");
    for (field, value) in [
        ("quantity", TICKET),
        ("balance_before", TICKET),
        ("balance_after", 0),
    ] {
        assert_eq!(
            hidden["data"][0]["after"][field], "[restricted]",
            "{hidden}"
        );
        assert_eq!(shown["data"][0]["after"][field], value, "{shown}");
    }
}
