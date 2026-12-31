//! Two people at the same time on what the big release adds. A lock held by the test stops both
//! writes after their reads, so the race happens on every run.
use super::*;

const LOAD: i64 = 10_000_000;

fn day(offset: i64) -> String {
    (chrono::Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive()
        + chrono::TimeDelta::days(offset))
    .to_string()
}

async fn waiting_on_locks(pool: &PgPool, backends: i64) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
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
            "{waiting} of {backends} writes waited for the lock"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

async fn done(
    world: &NegativeStockWorld<'_>,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> Value {
    let (status, answer) = world.call(method, path, body).await;
    assert!(status.is_success(), "{method} {path} {status} {answer}");
    answer
}

async fn count(pool: &PgPool, query: &'static str) -> i64 {
    sqlx::query_scalar(query).fetch_one(pool).await.unwrap()
}

async fn received(world: &NegativeStockWorld<'_>, external_id: &str, with_moisture: bool) -> Value {
    let mut body = scale_ticket(
        &world.scale,
        external_id,
        "inbound",
        55_000,
        ("15", "João"),
        None,
    );
    if with_moisture {
        body["discounts"] = json!([{ "external_id": "2", "name": "Umidade",
            "measured_value": "18", "weight_kg": "100" }]);
    }
    let (status, _, ticket) = world
        .api
        .call("POST", "/tickets", Some(&world.bearer), None, Some(body))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{ticket}");
    ticket["data"].clone()
}

#[sqlx::test]
async fn two_people_marking_the_received_tickets_at_once_write_once(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let ticket = received(&world, "9801", true).await;
    let alias: Uuid = ticket["discounts"][0]["alias_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let path = format!("/discount-aliases/{alias}");
    let body = json!({
        "moisture": true,
        "received_tickets": 1,
        "received_with_two_moistures": 0,
    });
    let mut gate = api.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM weighing.discount_aliases WHERE id = $1 FOR UPDATE")
        .bind(alias)
        .execute(&mut *gate)
        .await
        .unwrap();

    let ((first, a), (second, b), ()) = tokio::join!(
        world.call("PATCH", &path, Some(body.clone())),
        world.call("PATCH", &path, Some(body.clone())),
        async {
            waiting_on_locks(&api.pool, 2).await;
            gate.commit().await.unwrap();
        }
    );

    let mut statuses = [first, second];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT], "{a} {b}");
}

#[sqlx::test]
async fn a_ticket_arriving_during_the_mark_is_counted_before_anything_is_written(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let ticket = received(&world, "9801", true).await;
    let alias: Uuid = ticket["discounts"][0]["alias_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let arriving: Uuid = received(&world, "9802", false).await["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let path = format!("/discount-aliases/{alias}");
    let mut gate = api.pool.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO weighing.ticket_discounts
           (ticket_id, alias_id, position, measured_value, weight_grams)
         VALUES ($1, $2, 0, 18, 100000)",
    )
    .bind(arriving)
    .bind(alias)
    .execute(&mut *gate)
    .await
    .unwrap();

    let ((status, answer), ()) = tokio::join!(
        world.call(
            "PATCH",
            &path,
            Some(json!({
                "moisture": true,
                "received_tickets": 1,
                "received_with_two_moistures": 0,
            }))
        ),
        async {
            waiting_on_locks(&api.pool, 1).await;
            gate.commit().await.unwrap();
        }
    );

    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert_eq!(answer["error"]["code"], "received_tickets_changed");
    let code = world.get(&path).await;
    assert_eq!(code["data"]["moisture"], false, "{code}");
}

struct Trade {
    buyer: String,
    account: String,
}

async fn trade(world: &NegativeStockWorld<'_>) -> Trade {
    let buyer = world
        .created(
            "/partners",
            json!({ "name": "Compradora", "phone": "(14) 98888-7778",
                "document": "111.444.777-35", "types": ["customer"] }),
        )
        .await;
    let account = world
        .created(
            "/accounts",
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0,
                "opening_on": day(-30) }),
        )
        .await;
    Trade { buyer, account }
}

pub(super) async fn own_grain(world: &NegativeStockWorld<'_>) {
    let producer = world
        .producer("Produtor", "(14) 98888-7777", "529.982.247-25")
        .await;
    world
        .ticket("9701", "inbound", 55_000, ("15", "Produtor", &producer))
        .await;
    world.to_stock().await;
    world
        .created(
            "/purchases",
            json!({ "producer_id": producer, "product_id": world.soy, "quantity": 2 * LOAD,
                "purchased_on": day(0), "harvest_id": world.harvest }),
        )
        .await;
    world.api.dispatcher.deliver_pending().await;
}

pub(super) async fn shipped(
    world: &NegativeStockWorld<'_>,
    buyer: &str,
    external_id: &str,
) -> (String, String) {
    let (status, _, outbound) = world
        .api
        .call(
            "POST",
            "/tickets",
            Some(&world.bearer),
            None,
            Some(scale_ticket(
                &world.scale,
                external_id,
                "outbound",
                25_000,
                ("0", "Estoque da companhia"),
                Some(("20", "Compradora")),
            )),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{outbound}");
    if outbound["data"]["stock_status"] == "awaiting_links" {
        for (participant, body) in [
            (0, json!({ "own_stock": true })),
            (1, json!({ "partner_id": buyer })),
        ] {
            let alias = outbound["data"]["participants"][participant]["alias_id"]
                .as_str()
                .unwrap();
            done(
                world,
                "PATCH",
                &format!("/participant-aliases/{alias}"),
                Some(body),
            )
            .await;
        }
    }
    world.to_stock().await;
    let ticket = outbound["data"]["id"].as_str().unwrap().to_string();
    let sales = world.get(&format!("/sales?ticket_id={ticket}")).await;
    let sale = sales["data"][0]["id"].as_str().unwrap().to_string();
    (ticket, sale)
}

#[sqlx::test]
async fn a_receipt_entered_while_the_ticket_is_being_undone_keeps_the_sale(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let trade = trade(&world).await;
    own_grain(&world).await;
    let (ticket, sale) = shipped(&world, &trade.buyer, "9702").await;
    done(
        &world,
        "PATCH",
        &format!("/sales/{sale}"),
        Some(json!({ "price_per_sack": 14_000 })),
    )
    .await;
    let title: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.titles WHERE kind = 'receivable' AND deleted_at IS NULL",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    let own = world.balance_of(None).await;
    done(
        &world,
        "POST",
        &format!("/tickets/{ticket}/revert"),
        Some(json!({ "reason": "Peso errado" })),
    )
    .await;
    let mut gate = api.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE inventory.stock_balances IN SHARE MODE")
        .execute(&mut *gate)
        .await
        .unwrap();

    tokio::join!(api.dispatcher.deliver_pending(), async {
        waiting_on_locks(&api.pool, 1).await;
        done(
            &world,
            "POST",
            "/settlements",
            Some(json!({ "title_id": title, "installment_number": 1,
                "account_id": trade.account, "amount": 100_000, "settled_on": day(0) })),
        )
        .await;
        gate.rollback().await.unwrap();
    });
    sqlx::query("UPDATE outbox.events SET next_attempt_at = now() - interval '1 second'")
        .execute(&api.pool)
        .await
        .unwrap();
    api.dispatcher.deliver_pending().await;

    let kept = world.get(&format!("/tickets/{ticket}")).await;
    assert_eq!(kept["data"]["stock_status"], "posted", "{kept}");
    assert_eq!(
        kept["data"]["stock_rejection"], "title_has_settlements",
        "{kept}"
    );
    let sale = world.get(&format!("/sales/{sale}")).await;
    assert_eq!(sale["data"]["status"], "priced", "{sale}");
    assert_eq!(world.balance_of(None).await, own);
}

async fn contract(world: &NegativeStockWorld<'_>, buyer: &str) -> String {
    world
        .created(
            "/contracts",
            json!({ "kind": "sale", "partner_id": buyer, "product_id": world.soy,
                "harvest_id": world.harvest, "quantity": LOAD, "pricing": "fixed",
                "price_per_sack": 13_000, "payment_modality": "term", "payment_term_days": 30,
                "delivery_from": day(-10), "delivery_until": day(60) }),
        )
        .await
}

#[sqlx::test]
async fn a_shortfall_is_never_both_paid_and_reopened(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let trade = trade(&world).await;
    let producer = world
        .producer("Produtor", "(14) 98888-7777", "529.982.247-25")
        .await;
    let contract = world
        .created(
            "/contracts",
            json!({ "kind": "purchase", "partner_id": producer, "product_id": world.soy,
                "harvest_id": world.harvest, "quantity": LOAD, "pricing": "fixed",
                "price_per_sack": 12_000, "payment_modality": "on_delivery",
                "delivery_from": day(-10), "delivery_until": day(60) }),
        )
        .await;
    done(
        &world,
        "POST",
        &format!("/contracts/{contract}/close"),
        Some(json!({ "charge": { "amount": 50_000, "due_on": day(10) } })),
    )
    .await;
    let title: Uuid = sqlx::query_scalar("SELECT id FROM finance.titles")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    let reopen = format!("/contracts/{contract}/reopen");
    let mut gate = api.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM finance.titles WHERE id = $1 FOR UPDATE")
        .bind(title)
        .execute(&mut *gate)
        .await
        .unwrap();

    let ((paid, a), (reopened, b), ()) = tokio::join!(
        world.call(
            "POST",
            "/settlements",
            Some(json!({ "title_id": title, "installment_number": 1,
                "account_id": trade.account, "amount": 50_000, "settled_on": day(0) }))
        ),
        world.call(
            "POST",
            &reopen,
            Some(json!({ "reason": "A entrega foi combinada de novo." }))
        ),
        async {
            waiting_on_locks(&api.pool, 2).await;
            gate.commit().await.unwrap();
        }
    );

    assert_ne!(paid.is_success(), reopened.is_success(), "{a} {b}");
    assert!([paid, reopened].contains(&StatusCode::CONFLICT), "{a} {b}");
    let payments = count(
        &api.pool,
        "SELECT count(*) FROM finance.settlements
         WHERE deleted_at IS NULL AND account_id IS NOT NULL",
    )
    .await;
    let open = count(
        &api.pool,
        "SELECT count(*) FROM finance.contracts WHERE closed_at IS NULL",
    )
    .await;
    assert_eq!(payments + open, 1, "{a} {b}");
}

async fn split_both(world: &NegativeStockWorld<'_>, one: (&str, &str), other: (&str, &str)) {
    let mut requests = Vec::new();
    for (sale, contract) in [one, other] {
        let version = world.get(&format!("/sales/{sale}")).await["data"]["version"].clone();
        requests.push((
            format!("/sales/{sale}/allocations"),
            json!({ "version": version,
                "allocations": [{ "contract_id": contract, "quantity": LOAD }] }),
        ));
    }
    let mut gate = world.api.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM finance.contracts FOR UPDATE")
        .execute(&mut *gate)
        .await
        .unwrap();
    let ((first, a), (second, b), ()) = tokio::join!(
        world.call("PUT", &requests[0].0, Some(requests[0].1.clone())),
        world.call("PUT", &requests[1].0, Some(requests[1].1.clone())),
        async {
            waiting_on_locks(&world.api.pool, 2).await;
            gate.commit().await.unwrap();
        }
    );
    let mut statuses = [first, second];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT], "{a} {b}");
}

const ALLOCATED: &str = "SELECT COALESCE(sum(quantity), 0)::bigint FROM finance.sale_allocations
     WHERE ended_at IS NULL";
const RECEIVABLES: &str = "SELECT count(*) FROM finance.titles
     WHERE kind = 'receivable' AND deleted_at IS NULL";

#[sqlx::test]
async fn one_load_split_twice_at_once_is_delivered_once(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let trade = trade(&world).await;
    own_grain(&world).await;
    let (_, sale) = shipped(&world, &trade.buyer, "9702").await;
    let first = contract(&world, &trade.buyer).await;
    let second = contract(&world, &trade.buyer).await;

    split_both(&world, (&sale, &first), (&sale, &second)).await;

    assert_eq!(count(&api.pool, ALLOCATED).await, LOAD);
    assert_eq!(count(&api.pool, RECEIVABLES).await, 1);
}

#[sqlx::test]
async fn two_loads_split_at_once_never_pass_the_contract_unconfirmed(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let trade = trade(&world).await;
    own_grain(&world).await;
    let (_, one) = shipped(&world, &trade.buyer, "9702").await;
    let (_, other) = shipped(&world, &trade.buyer, "9703").await;
    let contract = contract(&world, &trade.buyer).await;

    split_both(&world, (&one, &contract), (&other, &contract)).await;

    assert_eq!(count(&api.pool, ALLOCATED).await, LOAD);
}
