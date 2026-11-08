//! QA [Backend] + QA [Integration & E2E], ADR 0013 (negative producer
//! balance), slices A + B + C together. Black box through the HTTP router with
//! the real dispatcher and Postgres; SQL only to read state or to stage a
//! ticket refused before the rule.

use futures_util::future::join_all;

use super::*;

const SECOND_COMPANY_DOCUMENT: &str = "11.444.777/0001-61";

impl<'a> NegativeStockWorld<'a> {
    /// The same world as `NegativeStockWorld::new`, in a company the signed-up
    /// user already owns (for a two-company case).
    async fn in_company(api: &'a Running, token: &str, company: &str) -> Self {
        let today = chrono::Utc::now()
            .with_timezone(&chrono_tz::America::Sao_Paulo)
            .date_naive();
        let (_, _, me) = api.call("GET", "/me", Some(token), None, None).await;
        let mut world = Self {
            api,
            token: token.to_string(),
            company: company.to_string(),
            bearer: String::new(),
            scale: String::new(),
            soy: String::new(),
            harvest: String::new(),
            product_linked: std::cell::Cell::new(false),
        };
        world.soy = world
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        world.harvest = world
            .created("/harvests", json!({ "name": "Soja atual", "crop": "soybean", "starts_on": (today - chrono::TimeDelta::days(30)).to_string(), "ends_on": (today + chrono::TimeDelta::days(200)).to_string() }))
            .await;
        world.scale = world
            .created(
                "/scales",
                json!({ "name": "Balança", "responsible_user_id": me["data"]["id"] }),
            )
            .await;
        world
            .created(
                "/board-prices",
                json!({ "product_id": world.soy, "price_per_sack": 13000 }),
            )
            .await;
        world.bearer = world.key(&["ticket:create"]).await;
        world
    }

    async fn key(&self, permissions: &[&str]) -> String {
        let (status, key) = self
            .call(
                "POST",
                "/integration-keys",
                Some(json!({ "name": format!("QA {}", permissions.join(" ")), "permissions": permissions })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{key}");
        format!("Bearer {}", key["key"].as_str().unwrap())
    }

    async fn with_key(
        &self,
        key: &str,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let (status, _, answer) = self.api.call(method, path, Some(key), None, body).await;
        (status, answer)
    }

    fn line(&self, owner: Option<&str>, quantity: i64) -> Value {
        json!({ "product_id": self.soy, "owner_id": owner, "harvest_id": self.harvest, "quantity": quantity })
    }

    fn exit(&self, owner: Option<&str>, quantity: i64, confirm: Option<bool>) -> Value {
        let mut body = json!({ "kind": "exit", "lines": [self.line(owner, quantity)] });
        if let Some(confirm) = confirm {
            body["confirm_negative_balance"] = json!(confirm);
        }
        body
    }

    fn purchase_of(&self, producer: &str, quantity: i64, confirm: bool) -> Value {
        json!({
            "producer_id": producer,
            "product_id": self.soy,
            "quantity": quantity,
            "purchased_on": chrono::Utc::now().with_timezone(&chrono_tz::America::Sao_Paulo).date_naive().to_string(),
            "harvest_id": self.harvest,
            "confirm_negative_balance": confirm
        })
    }

    async fn refused(&self, body: Value, code: &str) -> Value {
        let (status, answer) = self.call("POST", "/movements", Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["code"], code, "{answer}");
        answer
    }

    async fn total(&self, path: &str) -> i64 {
        self.get(path).await["meta"]["total"].as_i64().unwrap()
    }

    /// Stages a producer ticket as the migration finds it at deploy time:
    /// refused for lack of balance before the rule, flagged `repost_due`.
    async fn refused_before_the_rule(
        &self,
        external_id: &str,
        gross: i64,
        producer: (&str, &str, &str),
    ) -> String {
        let ticket = self.ticket(external_id, "outbound", gross, producer).await;
        sqlx::query(
            "UPDATE weighing.ticket_stock SET stock_status = 'rejected',
               stock_rejection = 'insufficient_stock', repost_due = true
             WHERE ticket_id = $1",
        )
        .bind(ticket.parse::<Uuid>().unwrap())
        .execute(&self.api.pool)
        .await
        .unwrap();
        // A ticket refused before the rule had its request consumed long ago:
        // drop the one this staging left in the outbox, if any.
        sqlx::query(
            "DELETE FROM outbox.events WHERE event_type = 'TicketStockRequested'
               AND payload::text LIKE '%' || $1 || '%'",
        )
        .bind(&ticket)
        .execute(&self.api.pool)
        .await
        .unwrap();
        ticket
    }
}

async fn movements_of(api: &Running, origin: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM inventory.movements WHERE origin_id = $1")
        .bind(origin.parse::<Uuid>().unwrap())
        .fetch_one(&api.pool)
        .await
        .unwrap()
}

fn kg(value: &Value) -> f64 {
    value.as_str().unwrap().parse::<f64>().unwrap()
}

#[sqlx::test]
async fn qa_only_partner_grain_exits_go_negative_everything_else_keeps_refusing(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let maria = world
        .producer("Maria", "(14) 98888-7778", "111.444.777-35")
        .await;
    world
        .ticket("9301", "inbound", 55_000, ("15", "João", &joao))
        .await;
    world.to_stock().await;
    assert_eq!(world.balance_of(Some(&joao)).await, 40_000_000);

    // The company's own stock never goes negative, even confirmed.
    let own = world
        .refused(
            world.exit(None, 1_000_000, Some(true)),
            "insufficient_stock",
        )
        .await;
    assert_eq!(
        own["error"]["message"], "Saldo insuficiente no estoque da companhia.",
        "{own}"
    );
    world
        .refused(
            world.transfer("sale", None, Some(&joao), 1_000_000),
            "insufficient_stock",
        )
        .await;
    // Non-grain, from a partner or from the company.
    let diesel = world
        .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
        .await;
    for owner in [Some(joao.as_str()), None] {
        world
            .refused(
                json!({ "kind": "exit", "confirm_negative_balance": true, "lines": [{ "product_id": diesel, "owner_id": owner, "quantity": 1_000 }] }),
                "insufficient_stock",
            )
            .await;
    }
    // Loss, adjustment decrease and a Correction beyond a positive balance.
    world
        .refused(
            json!({ "kind": "loss", "reason": "Quebra", "confirm_negative_balance": true, "lines": [world.line(Some(&joao), 50_000_000)] }),
            "insufficient_stock",
        )
        .await;
    world
        .refused(
            json!({ "kind": "adjustment", "direction": "decrease", "reason": "Inventário", "confirm_negative_balance": true, "lines": [world.line(Some(&joao), 50_000_000)] }),
            "insufficient_stock",
        )
        .await;
    world
        .refused(
            world.transfer("correction", Some(&joao), Some(&maria), 50_000_000),
            "insufficient_stock",
        )
        .await;
    assert_eq!(world.balance_of(Some(&joao)).await, 40_000_000);
    assert_eq!(world.balance_of(Some(&maria)).await, 0);
    assert_eq!(world.balance_of(None).await, 0);

    // An exit of exactly the balance needs no confirmation and leaves 0.
    let (status, exact) = world
        .call(
            "POST",
            "/movements",
            Some(world.exit(Some(&joao), 40_000_000, None)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{exact}");
    assert_eq!(exact["negative_balances"], json!([]), "{exact}");
    assert_eq!(world.balance_of(Some(&joao)).await, 0);

    // A manual exit beyond: unconfirmed (absent or false) refuses and writes nothing.
    for confirm in [None, Some(false)] {
        world
            .refused(
                world.exit(Some(&joao), 10_000_000, confirm),
                "negative_balance_unconfirmed",
            )
            .await;
    }
    assert_eq!(world.balance_of(Some(&joao)).await, 0);
    let (status, out) = world
        .call(
            "POST",
            "/movements",
            Some(world.exit(Some(&joao), 10_000_000, Some(true))),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    assert_eq!(
        out["negative_balances"].as_array().unwrap().len(),
        1,
        "{out}"
    );
    assert_eq!(out["negative_balances"][0]["owner_id"], joao.as_str());
    assert_eq!(
        out["negative_balances"][0]["product_id"],
        world.soy.as_str()
    );
    assert_eq!(
        out["negative_balances"][0]["harvest_id"],
        world.harvest.as_str()
    );
    assert_eq!(out["negative_balances"][0]["quantity"], -10_000_000);
    assert_eq!(world.balance_of(Some(&joao)).await, -10_000_000);

    // From a negative producer: a further exit still needs the confirmation;
    // loss, adjustment and Correction keep refusing.
    world
        .refused(
            world.exit(Some(&joao), 1, None),
            "negative_balance_unconfirmed",
        )
        .await;
    world
        .refused(
            json!({ "kind": "loss", "reason": "Quebra", "confirm_negative_balance": true, "lines": [world.line(Some(&joao), 1)] }),
            "insufficient_stock",
        )
        .await;
    world
        .refused(
            json!({ "kind": "adjustment", "direction": "decrease", "reason": "Inventário", "confirm_negative_balance": true, "lines": [world.line(Some(&joao), 1)] }),
            "insufficient_stock",
        )
        .await;
    world
        .refused(
            world.transfer("correction", Some(&joao), Some(&maria), 1),
            "insufficient_stock",
        )
        .await;
    // A hand purchase-transfer can't be forged through /movements.
    let (status, forged) = world
        .call(
            "POST",
            "/movements",
            Some(world.transfer("purchase", Some(&joao), None, 1)),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{forged}");
    assert_eq!(forged["error"]["field"], "transfer_purpose", "{forged}");
    assert_eq!(world.balance_of(Some(&joao)).await, -10_000_000);

    // Increases still work on a negative balance: an adjustment up brings him back.
    let (status, up) = world
        .call(
            "POST",
            "/movements",
            Some(json!({ "kind": "adjustment", "direction": "increase", "reason": "Acerto", "lines": [world.line(Some(&joao), 10_000_000)] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{up}");
    assert_eq!(world.balance_of(Some(&joao)).await, 0);
    assert_eq!(world.total("/stock-balances?negative=true").await, 0);
}

#[sqlx::test]
async fn qa_a_sale_cover_of_a_negative_producer_cannot_be_reversed_back_below_zero(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let maria = world
        .producer("Maria", "(14) 98888-7778", "111.444.777-35")
        .await;
    world
        .ticket("9311", "inbound", 35_000, ("16", "Maria", &maria))
        .await;
    world
        .ticket("9312", "outbound", 25_000, ("15", "João", &joao))
        .await;
    world.to_stock().await;
    assert_eq!(world.balance_of(Some(&joao)).await, -10_000_000);
    // Company stock gets grain from a confirmed purchase of Maria's grain.
    let (status, bought) = world
        .call(
            "POST",
            "/purchases",
            Some(world.purchase_of(&maria, 10_000_000, false)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{bought}");
    assert_eq!(bought["negative_balances"], json!([]));
    api.dispatcher.deliver_pending().await;
    assert_eq!(world.balance_of(None).await, 10_000_000);
    let (status, sale) = world
        .call(
            "POST",
            "/movements",
            Some(world.transfer("sale", None, Some(&joao), 10_000_000)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{sale}");
    assert_eq!(world.balance_of(Some(&joao)).await, 0);
    // Reversing the cover would take João below zero again: a reversal never may.
    let (status, reversed) = world
        .call(
            "POST",
            &format!(
                "/movements/{}/reverse",
                sale["data"]["id"].as_str().unwrap()
            ),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{reversed}");
    assert_eq!(
        reversed["error"]["code"], "insufficient_stock",
        "{reversed}"
    );
    assert_eq!(world.balance_of(Some(&joao)).await, 0);
    assert_eq!(world.balance_of(None).await, 0);
}

#[sqlx::test]
async fn qa_negative_filters_and_quantities_follow_stock_balance_read(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let maria = world
        .producer("Maria", "(14) 98888-7778", "111.444.777-35")
        .await;
    world
        .ticket("9321", "inbound", 35_000, ("16", "Maria", &maria))
        .await;
    let joao_out = world
        .ticket("9322", "outbound", 25_000, ("15", "João", &joao))
        .await;
    world.to_stock().await;

    // Default list shows negatives (hides only zero); `negative` per item.
    let all = world.get("/stock-balances").await;
    let rows = all["data"].as_array().unwrap();
    let joao_row = rows
        .iter()
        .find(|row| row["owner_id"] == joao.as_str())
        .unwrap_or_else(|| panic!("{all}"));
    assert_eq!(joao_row["quantity"], -10_000_000);
    assert_eq!(joao_row["negative"], true);
    assert!(joao_row["average_cost"].is_null(), "{joao_row}");
    let maria_row = rows
        .iter()
        .find(|row| row["owner_id"] == maria.as_str())
        .unwrap();
    assert_eq!(maria_row["negative"], false);
    assert_eq!(world.total("/stock-balances?negative=true").await, 1);
    assert_eq!(
        world
            .total("/stock-balances?negative=true&per_page=1")
            .await,
        1
    );
    assert_eq!(
        world
            .total("/stock-balances?negative=true&company_stock=true")
            .await,
        0
    );
    assert_eq!(
        world
            .total(&format!("/stock-balances?negative=true&owner_id={maria}"))
            .await,
        0
    );
    assert_eq!(
        world
            .total(&format!(
                "/stock-balances?negative=true&owner_id={joao}&product_id={}&harvest_id={}",
                world.soy, world.harvest
            ))
            .await,
        1
    );
    assert_eq!(
        world
            .total("/stock-balances?negative=true&without_harvest=true")
            .await,
        0
    );
    assert_eq!(world.total("/tickets?negative_balance=true").await, 1);
    assert_eq!(world.total("/tickets?negative_balance=false").await, 1);

    // Ticket: the fact without the figure for a reader without stock_balance:read.
    let reader = world.key(&["ticket:read"]).await;
    let (status, ticket) = world
        .with_key(&reader, "GET", &format!("/tickets/{joao_out}"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{ticket}");
    assert_eq!(
        ticket["data"]["stock_negative_balance"]["harvest_id"],
        world.harvest.as_str()
    );
    assert!(
        ticket["data"]["stock_negative_balance"]["quantity_kg"].is_null(),
        "{ticket}"
    );
    let (_, listed) = world
        .with_key(&reader, "GET", "/tickets?negative_balance=true", None)
        .await;
    assert_eq!(listed["meta"]["total"], 1, "{listed}");
    assert!(
        listed["data"][0]["stock_negative_balance"]["quantity_kg"].is_null(),
        "{listed}"
    );
    let (status, _) = world
        .with_key(&reader, "GET", "/stock-balances?negative=true", None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let balance_reader = world.key(&["ticket:read", "stock_balance:read"]).await;
    let (_, ticket) = world
        .with_key(
            &balance_reader,
            "GET",
            &format!("/tickets/{joao_out}"),
            None,
        )
        .await;
    assert_eq!(
        kg(&ticket["data"]["stock_negative_balance"]["quantity_kg"]),
        -10_000.0
    );
    let (_, listed) = world
        .with_key(
            &balance_reader,
            "GET",
            "/tickets?negative_balance=true",
            None,
        )
        .await;
    assert_eq!(
        kg(&listed["data"][0]["stock_negative_balance"]["quantity_kg"]),
        -10_000.0
    );
    let (status, negatives) = world
        .with_key(
            &balance_reader,
            "GET",
            "/stock-balances?negative=true",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(negatives["data"][0]["quantity"], -10_000_000);

    // Harvest position: owners and totals only with stock_balance:read.
    let path = format!(
        "/finance/reports/harvest-position?harvest_id={}",
        world.harvest
    );
    let report = world.key(&["finance_report:read"]).await;
    let (status, position) = world.with_key(&report, "GET", &path, None).await;
    assert_eq!(status, StatusCode::OK, "{position}");
    let product = &position["data"]["products"][0];
    for field in [
        "owners",
        "owing_total",
        "house_total",
        "third_party_total",
        "silo_total",
    ] {
        assert!(product[field].is_null(), "{field} {position}");
    }
    let report_and_balances = world
        .key(&["finance_report:read", "stock_balance:read"])
        .await;
    let (_, position) = world
        .with_key(&report_and_balances, "GET", &path, None)
        .await;
    let product = &position["data"]["products"][0];
    assert_eq!(product["owing_total"], -10_000_000, "{position}");
    assert_eq!(product["third_party_total"], 20_000_000, "{position}");
    assert_eq!(product["silo_total"], 10_000_000, "{position}");
    assert_eq!(
        position["data"]["totals"]["owing_total"], -10_000_000,
        "{position}"
    );

    // Hand flows: the warning without the figure.
    let mover = world.key(&["movement:create"]).await;
    let (status, out) = world
        .with_key(
            &mover,
            "POST",
            "/movements",
            Some(world.exit(Some(&maria), 25_000_000, Some(true))),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    assert_eq!(out["negative_balances"][0]["owner_id"], maria.as_str());
    assert!(out["negative_balances"][0]["quantity"].is_null(), "{out}");
    let buyer = world.key(&["purchase:create"]).await;
    let (status, refused) = world
        .with_key(
            &buyer,
            "POST",
            "/purchases",
            Some(world.purchase_of(&joao, 1_000_000, false)),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "negative_balance_unconfirmed");
    let (status, bought) = world
        .with_key(
            &buyer,
            "POST",
            "/purchases",
            Some(world.purchase_of(&joao, 1_000_000, true)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{bought}");
    assert_eq!(bought["negative_balances"][0]["owner_id"], joao.as_str());
    assert!(
        bought["negative_balances"][0]["quantity"].is_null(),
        "{bought}"
    );
    api.dispatcher.deliver_pending().await;
    assert_eq!(world.balance_of(Some(&joao)).await, -11_000_000);
    assert_eq!(world.balance_of(Some(&maria)).await, -5_000_000);
    assert_eq!(world.total("/stock-balances?negative=true").await, 2);
}

#[sqlx::test]
async fn qa_a_purchase_needs_the_confirmation_only_when_it_would_leave_the_producer_below_zero(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let ana = world
        .producer("Ana", "(14) 98888-7779", "714.602.380-01")
        .await;
    world
        .ticket("9331", "inbound", 25_000, ("15", "João", &joao))
        .await;
    world.to_stock().await;

    // Exactly the balance: no confirmation, no negative.
    let (status, exact) = world
        .call(
            "POST",
            "/purchases",
            Some(world.purchase_of(&joao, 10_000_000, false)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{exact}");
    assert_eq!(exact["negative_balances"], json!([]));
    api.dispatcher.deliver_pending().await;
    assert_eq!(world.balance_of(Some(&joao)).await, 0);
    // Zero balance, and a producer with no balance row at all.
    for producer in [&joao, &ana] {
        let (status, refused) = world
            .call(
                "POST",
                "/purchases",
                Some(world.purchase_of(producer, 2_000_000, false)),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(refused["error"]["code"], "negative_balance_unconfirmed");
        let (status, bought) = world
            .call(
                "POST",
                "/purchases",
                Some(world.purchase_of(producer, 2_000_000, true)),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{bought}");
        assert_eq!(
            bought["negative_balances"][0]["quantity"], -2_000_000,
            "{bought}"
        );
    }
    api.dispatcher.deliver_pending().await;
    assert_eq!(world.balance_of(Some(&joao)).await, -2_000_000);
    assert_eq!(world.balance_of(Some(&ana)).await, -2_000_000);
    assert_eq!(world.balance_of(None).await, 14_000_000);
    let canceled: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.purchases WHERE status = 'canceled' OR rejection_code IS NOT NULL",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(canceled, 0);
    let (_, list) = world.call("GET", "/purchases", None).await;
    assert_eq!(list["meta"]["total"], 3, "{list}");
    for purchase in list["data"].as_array().unwrap() {
        assert_ne!(purchase["status"], "canceled", "{purchase}");
    }
}

#[sqlx::test]
async fn qa_harvest_closing_with_a_negative_owner_keeps_it_as_history(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let maria = world
        .producer("Maria", "(14) 98888-7778", "111.444.777-35")
        .await;
    world
        .ticket("9341", "inbound", 35_000, ("15", "João", &joao))
        .await;
    world
        .ticket("9342", "outbound", 25_000, ("16", "Maria", &maria))
        .await;
    world.to_stock().await;
    assert_eq!(world.balance_of(Some(&maria)).await, -10_000_000);

    let preview = world
        .get(&format!(
            "/harvest-closings/preview?harvest_id={}",
            world.harvest
        ))
        .await;
    let product = &preview["data"]["products"][0];
    assert_eq!(product["owing_total"], -10_000_000, "{preview}");
    assert_eq!(product["third_party_total"], 20_000_000, "{preview}");
    assert_eq!(product["silo_total"], 10_000_000, "{preview}");
    assert_eq!(product["surplus_quantity"], 0, "{preview}");

    let (status, closing) = world
        .call(
            "POST",
            "/harvest-closings",
            Some(json!({ "harvest_id": world.harvest })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{closing}");
    let id = closing["data"]["id"].as_str().unwrap().to_string();
    // Resolving the debt after closing does not change the stored history.
    world
        .created(
            "/movements",
            world.transfer("correction", Some(&joao), Some(&maria), 10_000_000),
        )
        .await;
    assert_eq!(world.balance_of(Some(&maria)).await, 0);
    let kept = world.get(&format!("/harvest-closings/{id}")).await;
    let product = &kept["data"]["products"][0];
    let owners = product["owners"].as_array().unwrap();
    assert!(
        owners
            .iter()
            .any(|owner| owner["owner_id"] == maria.as_str() && owner["quantity"] == -10_000_000),
        "{kept}"
    );
    assert_eq!(product["owing_total"], -10_000_000, "{kept}");
    assert_eq!(product["third_party_total"], 20_000_000, "{kept}");
    assert_eq!(product["silo_total"], 10_000_000, "{kept}");
    assert_eq!(product["surplus_quantity"], 0, "{kept}");
    assert_eq!(kept["data"]["totals"]["owing_total"], -10_000_000, "{kept}");
    assert_eq!(world.position().await["owing_total"], 0);
}

#[sqlx::test]
async fn qa_two_companies_never_see_each_others_negatives_and_the_rollout_keeps_each_ticket_in_its_company(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let a = NegativeStockWorld::new(&api).await;
    let (status, _, second) = api
        .call(
            "POST",
            "/companies",
            Some(&a.token),
            None,
            Some(json!({ "name": "Cerealista Dois", "document": SECOND_COMPANY_DOCUMENT, "kind": "grain_merchant" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{second}");
    let b = NegativeStockWorld::in_company(&api, &a.token, second["data"]["id"].as_str().unwrap())
        .await;
    let joao_a = a
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let joao_b = b
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;

    let a_out = a
        .ticket("9351", "outbound", 25_000, ("15", "João", &joao_a))
        .await;
    a.to_stock().await;
    assert_eq!(a.balance_of(Some(&joao_a)).await, -10_000_000);

    // B sees nothing of A's negative.
    assert_eq!(b.total("/stock-balances?negative=true").await, 0);
    assert_eq!(b.total("/stock-balances").await, 0);
    assert_eq!(
        b.total(&format!(
            "/stock-balances?owner_id={joao_a}&include_zero=true"
        ))
        .await,
        0
    );
    assert_eq!(b.total("/tickets?negative_balance=true").await, 0);
    let position = b
        .get(&format!(
            "/finance/reports/harvest-position?harvest_id={}",
            b.harvest
        ))
        .await;
    for product in position["data"]["products"].as_array().unwrap() {
        assert!(
            product["owing_total"] == 0 || product["owing_total"].is_null(),
            "{position}"
        );
    }
    assert!(!position.to_string().contains(&joao_a), "{position}");
    let (status, _) = b.call("GET", &format!("/tickets/{a_out}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // B can't take A's producer or product negative.
    let (status, cross) = b
        .call(
            "POST",
            "/purchases",
            Some(b.purchase_of(&joao_a, 1_000_000, true)),
        )
        .await;
    assert!(
        status == StatusCode::NOT_FOUND || status == StatusCode::UNPROCESSABLE_ENTITY,
        "{status} {cross}"
    );
    assert_ne!(
        cross["error"]["code"], "negative_balance_unconfirmed",
        "{cross}"
    );
    let mut foreign = a.purchase_of(&joao_b, 1_000_000, true);
    foreign["product_id"] = json!(b.soy);
    foreign["harvest_id"] = json!(b.harvest);
    let (status, cross) = a.call("POST", "/purchases", Some(foreign)).await;
    assert!(
        status == StatusCode::NOT_FOUND || status == StatusCode::UNPROCESSABLE_ENTITY,
        "{status} {cross}"
    );
    let (status, cross) = b
        .call(
            "POST",
            "/movements",
            Some(b.exit(Some(&joao_a), 1_000_000, Some(true))),
        )
        .await;
    assert!(
        status == StatusCode::NOT_FOUND || status == StatusCode::UNPROCESSABLE_ENTITY,
        "{status} {cross}"
    );
    let mut foreign_exit = a.exit(Some(&joao_a), 1_000_000, Some(true));
    foreign_exit["lines"][0]["product_id"] = json!(b.soy);
    foreign_exit["lines"][0]["harvest_id"] = Value::Null;
    let (status, cross) = a.call("POST", "/movements", Some(foreign_exit)).await;
    assert!(
        status == StatusCode::NOT_FOUND || status == StatusCode::UNPROCESSABLE_ENTITY,
        "{status} {cross}"
    );
    let rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM inventory.stock_balances WHERE quantity < 0")
            .fetch_one(&api.pool)
            .await
            .unwrap();
    assert_eq!(rows, 1);

    // Rollout across both companies: each ticket reposted once, in its own company.
    let a_old = a
        .refused_before_the_rule("9352", 20_000, ("15", "João", &joao_a))
        .await;
    let b_old = b
        .refused_before_the_rule("9353", 30_000, ("15", "João", &joao_b))
        .await;
    let reposted = weighing::repost_due_tickets(api.pool.clone(), None)
        .await
        .unwrap();
    api.dispatcher.deliver_pending().await;
    assert_eq!(reposted, 2);
    assert_eq!(a.balance_of(Some(&joao_a)).await, -15_000_000);
    assert_eq!(b.balance_of(Some(&joao_b)).await, -15_000_000);
    let negatives = b.get("/stock-balances?negative=true").await;
    assert_eq!(negatives["meta"]["total"], 1, "{negatives}");
    assert_eq!(negatives["data"][0]["owner_id"], joao_b.as_str());
    assert_eq!(b.total("/tickets?negative_balance=true").await, 1);
    assert_eq!(a.total("/tickets?negative_balance=true").await, 2);
    let (status, _) = a.call("GET", &format!("/tickets/{b_old}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let wrong_company: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM inventory.movements m JOIN weighing.tickets t ON t.id = m.origin_id
         WHERE m.company_id <> t.company_id",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(wrong_company, 0);
    assert_eq!(
        (
            movements_of(&api, &a_old).await,
            movements_of(&api, &b_old).await
        ),
        (1, 1)
    );
}

#[sqlx::test]
async fn qa_parallel_purchases_exits_and_tickets_on_one_producer_add_up(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    world
        .ticket("9361", "inbound", 25_000, ("15", "João", &joao))
        .await;
    world.to_stock().await;
    assert_eq!(world.balance_of(Some(&joao)).await, 10_000_000);

    // Eight confirmed purchases at once.
    let purchases = join_all((0..8).map(|_| {
        world.call(
            "POST",
            "/purchases",
            Some(world.purchase_of(&joao, 3_000_000, true)),
        )
    }))
    .await;
    for (status, answer) in &purchases {
        assert_eq!(*status, StatusCode::CREATED, "{answer}");
    }
    join_all((0..4).map(|_| api.dispatcher.deliver_pending())).await;
    api.dispatcher.deliver_pending().await;
    assert_eq!(world.balance_of(Some(&joao)).await, -14_000_000);
    assert_eq!(world.balance_of(None).await, 24_000_000);
    let canceled: i64 =
        sqlx::query_scalar("SELECT count(*) FROM finance.purchases WHERE status = 'canceled'")
            .fetch_one(&api.pool)
            .await
            .unwrap();
    assert_eq!(canceled, 0);

    // Five confirmed manual exits at once.
    let exits = join_all((0..5).map(|_| {
        world.call(
            "POST",
            "/movements",
            Some(world.exit(Some(&joao), 1_000_000, Some(true))),
        )
    }))
    .await;
    for (status, answer) in &exits {
        assert_eq!(*status, StatusCode::CREATED, "{answer}");
    }
    assert_eq!(world.balance_of(Some(&joao)).await, -19_000_000);

    // Six outbound tickets delivered by parallel dispatchers.
    let mut tickets = Vec::new();
    for index in 0..6 {
        tickets.push(
            world
                .ticket(
                    &format!("937{index}"),
                    "outbound",
                    16_000,
                    ("15", "João", &joao),
                )
                .await,
        );
    }
    weighing::request_ticket_stock(api.pool.clone(), None)
        .await
        .unwrap();
    join_all((0..4).map(|_| api.dispatcher.deliver_pending())).await;
    api.dispatcher.deliver_pending().await;
    for ticket in &tickets {
        let answer = world.get(&format!("/tickets/{ticket}")).await;
        assert_eq!(answer["data"]["stock_status"], "posted", "{answer}");
        assert!(
            answer["data"]["stock_negative_balance"].is_object(),
            "{answer}"
        );
        assert_eq!(movements_of(&api, ticket).await, 1);
    }
    assert_eq!(world.balance_of(Some(&joao)).await, -25_000_000);
    let rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM inventory.stock_balances WHERE owner_id = $1")
            .bind(joao.parse::<Uuid>().unwrap())
            .fetch_one(&api.pool)
            .await
            .unwrap();
    assert_eq!(rows, 1);
}

#[sqlx::test]
async fn qa_the_rollout_reposts_each_ticket_exactly_once_even_with_two_runs_at_once(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let maria = world
        .producer("Maria", "(14) 98888-7778", "111.444.777-35")
        .await;
    let (status, closing) = world
        .call(
            "POST",
            "/harvest-closings",
            Some(json!({ "harvest_id": world.harvest })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{closing}");
    let first = world
        .refused_before_the_rule("9381", 20_000, ("15", "João", &joao))
        .await;
    let second = world
        .refused_before_the_rule("9382", 21_000, ("15", "João", &joao))
        .await;
    let third = world
        .refused_before_the_rule("9383", 22_000, ("16", "Maria", &maria))
        .await;
    // A user reposts one by hand before the job: it is not sent twice.
    let (status, answer) = world
        .call("POST", &format!("/tickets/{third}/repost"), Some(json!({})))
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");

    let (one, two) = tokio::join!(
        weighing::repost_due_tickets(api.pool.clone(), None),
        weighing::repost_due_tickets(api.pool.clone(), None)
    );
    let (one, two) = (one.unwrap(), two.unwrap());
    join_all((0..3).map(|_| api.dispatcher.deliver_pending())).await;
    api.dispatcher.deliver_pending().await;
    let again = weighing::repost_due_tickets(api.pool.clone(), None)
        .await
        .unwrap();
    weighing::request_ticket_stock(api.pool.clone(), None)
        .await
        .unwrap();
    api.dispatcher.deliver_pending().await;

    assert_eq!(one + two, 2, "{one} {two}");
    assert_eq!(again, 0);
    for ticket in [&first, &second, &third] {
        assert_eq!(movements_of(&api, ticket).await, 1, "{ticket}");
        let answer = world.get(&format!("/tickets/{ticket}")).await;
        assert_eq!(answer["data"]["stock_status"], "posted", "{answer}");
    }
    assert_eq!(world.balance_of(Some(&joao)).await, -11_000_000);
    assert_eq!(world.balance_of(Some(&maria)).await, -7_000_000);
    let flagged: i64 =
        sqlx::query_scalar("SELECT count(*) FROM weighing.ticket_stock WHERE repost_due")
            .fetch_one(&api.pool)
            .await
            .unwrap();
    assert_eq!(flagged, 0);
    let rollout_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit.change_records WHERE action = 'weighing.ticket.repost'
           AND after->>'cause' = 'negative_balance_rollout'",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(rollout_audits, 2);
    let kept = world
        .get(&format!(
            "/harvest-closings/{}",
            closing["data"]["id"].as_str().unwrap()
        ))
        .await;
    assert_eq!(kept["data"]["status"], "closed");
}

#[sqlx::test]
async fn qa_the_migrations_go_down_only_without_negatives_and_up_again(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    world
        .ticket("9391", "outbound", 25_000, ("15", "João", &joao))
        .await;
    world.to_stock().await;
    let flagged = world
        .refused_before_the_rule("9392", 20_000, ("15", "João", &joao))
        .await;
    assert_eq!(world.balance_of(Some(&joao)).await, -10_000_000);

    const INVENTORY_UP: &str = include_str!(
        "../../../../crates/inventory/migrations/20261104100000_allow_negative_partner_grain.up.sql"
    );
    const INVENTORY_DOWN: &str = include_str!(
        "../../../../crates/inventory/migrations/20261104100000_allow_negative_partner_grain.down.sql"
    );
    const WEIGHING_UP: &str = include_str!(
        "../../../../crates/weighing/migrations/20261104120000_add_ticket_negative_balance.up.sql"
    );
    const WEIGHING_DOWN: &str = include_str!(
        "../../../../crates/weighing/migrations/20261104120000_add_ticket_negative_balance.down.sql"
    );
    async fn run(pool: &PgPool, sql: &'static str) -> Result<(), sqlx::Error> {
        let mut tx = pool.begin().await?;
        sqlx::raw_sql(sql).execute(&mut *tx).await?;
        tx.commit().await
    }
    let check = || async {
        sqlx::query_scalar::<_, String>(
            "SELECT pg_get_constraintdef(oid) FROM pg_constraint
             WHERE conrelid = 'inventory.stock_balances'::regclass AND conname = 'stock_balances_quantity_check'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap()
    };
    let weak = check().await;
    assert!(weak.contains("owner_id IS NOT NULL"), "{weak}");

    // Running every migrator again is a no-op.
    inventory::migrate(&api.pool).await.unwrap();
    weighing::migrate(&api.pool).await.unwrap();
    finance::migrate(&api.pool).await.unwrap();

    // Down with a negative balance refuses and changes nothing.
    let refused = run(&api.pool, INVENTORY_DOWN).await.unwrap_err();
    assert!(
        refused.to_string().contains("negative balances"),
        "{refused}"
    );
    assert_eq!(check().await, weak);
    assert_eq!(world.balance_of(Some(&joao)).await, -10_000_000);

    // Once resolved, down restores the strict CHECK, and up widens it again.
    world
        .created(
            "/movements",
            json!({ "kind": "adjustment", "direction": "increase", "reason": "Acerto", "lines": [world.line(Some(&joao), 10_000_000)] }),
        )
        .await;
    run(&api.pool, INVENTORY_DOWN).await.unwrap();
    assert_eq!(check().await, "CHECK ((quantity >= 0))");
    run(&api.pool, INVENTORY_UP).await.unwrap();
    assert_eq!(check().await, weak);
    run(&api.pool, INVENTORY_UP).await.unwrap();
    assert_eq!(check().await, weak);

    // Weighing down drops the per-ticket fact and pending flags (documented
    // as roll-forward only); up adds them back empty and re-flags only what
    // is still refused for lack of balance.
    let due: i64 =
        sqlx::query_scalar("SELECT count(*) FROM weighing.ticket_stock WHERE repost_due")
            .fetch_one(&api.pool)
            .await
            .unwrap();
    assert_eq!(due, 1);
    run(&api.pool, WEIGHING_DOWN).await.unwrap();
    run(&api.pool, WEIGHING_UP).await.unwrap();
    let (due, facts): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE repost_due), count(*) FILTER (WHERE negative_balance_grams IS NOT NULL)
         FROM weighing.ticket_stock",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!((due, facts), (1, 0));
    let flagged_again: bool =
        sqlx::query_scalar("SELECT repost_due FROM weighing.ticket_stock WHERE ticket_id = $1")
            .bind(flagged.parse::<Uuid>().unwrap())
            .fetch_one(&api.pool)
            .await
            .unwrap();
    assert!(flagged_again);
}
