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
        self.refuse(&ticket).await;
        ticket
    }

    /// A load of the company's own grain to a buyer, weighed at the scale.
    async fn own_load(&self, external_id: &str, gross: i64, buyer: &str) -> String {
        let (status, _, ticket) = self
            .api
            .call(
                "POST",
                "/tickets",
                Some(&self.bearer),
                None,
                Some(scale_ticket(
                    &self.scale,
                    external_id,
                    "outbound",
                    gross,
                    ("0", "Próprio"),
                    Some(("20", "Comprador")),
                )),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{ticket}");
        let ticket = &ticket["data"];
        if ticket["stock_status"] == "awaiting_links" {
            for (path, alias, link) in [
                (
                    "product-aliases",
                    &ticket["product"]["alias_id"],
                    json!({ "product_id": self.soy }),
                ),
                (
                    "participant-aliases",
                    &ticket["participants"][0]["alias_id"],
                    json!({ "own_stock": true }),
                ),
                (
                    "participant-aliases",
                    &ticket["participants"][1]["alias_id"],
                    json!({ "partner_id": buyer }),
                ),
            ] {
                let path = format!("/{path}/{}", alias.as_str().unwrap());
                let (status, answer) = self.call("PATCH", &path, Some(link)).await;
                assert_eq!(status, StatusCode::OK, "{answer}");
            }
        }
        ticket["id"].as_str().unwrap().to_string()
    }

    async fn refuse(&self, ticket: &str) {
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
        .bind(ticket)
        .execute(&self.api.pool)
        .await
        .unwrap();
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
async fn qa_partner_exits_and_the_company_grain_go_negative_only_confirmed(pool: PgPool) {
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

    // The company's own grain asks for the confirmation as a partner's does (EST-10).
    let own = world
        .refused(
            world.exit(None, 1_000_000, None),
            "negative_balance_unconfirmed",
        )
        .await;
    assert_eq!(
        own["error"]["message"],
        "O estoque da companhia não tem essa quantidade nesse saldo. Se lançar assim, ele fica negativo.",
        "{own}"
    );
    let mut sale = world.transfer("sale", None, Some(&joao), 1_000_000);
    sale["confirm_negative_balance"] = json!(false);
    world.refused(sale, "negative_balance_unconfirmed").await;
    // Non-grain from the company's own stock still refuses, even confirmed
    // (ADR 0013 Amendment 1, AC-4b); a partner's non-grain product goes
    // negative: `qa_a_partners_non_grain_product_goes_negative_*`.
    let diesel = world
        .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
        .await;
    let own_diesel = world
        .refused(
            json!({ "kind": "exit", "confirm_negative_balance": true, "lines": [{ "product_id": diesel, "quantity": 1_000 }] }),
            "insufficient_stock",
        )
        .await;
    assert_eq!(
        own_diesel["error"]["message"], "Saldo insuficiente no estoque da companhia.",
        "{own_diesel}"
    );
    // A loss refuses even confirmed; an adjustment decrease and a Correction
    // beyond a positive balance ask for the confirmation (#82, ADR 0031).
    world
        .refused(
            json!({ "kind": "loss", "reason": "Quebra", "confirm_negative_balance": true, "lines": [world.line(Some(&joao), 50_000_000)] }),
            "insufficient_stock",
        )
        .await;
    world
        .refused(
            json!({ "kind": "adjustment", "direction": "decrease", "reason": "Inventário", "lines": [world.line(Some(&joao), 50_000_000)] }),
            "negative_balance_unconfirmed",
        )
        .await;
    world
        .refused(
            {
                let mut correction =
                    world.transfer("correction", Some(&joao), Some(&maria), 50_000_000);
                correction["confirm_negative_balance"] = json!(false);
                correction
            },
            "negative_balance_unconfirmed",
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
    // a loss keeps refusing; an adjustment and a Correction ask for the
    // confirmation (#82, ADR 0031).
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
            json!({ "kind": "adjustment", "direction": "decrease", "reason": "Inventário", "lines": [world.line(Some(&joao), 1)] }),
            "negative_balance_unconfirmed",
        )
        .await;
    world
        .refused(
            {
                let mut correction = world.transfer("correction", Some(&joao), Some(&maria), 1);
                correction["confirm_negative_balance"] = json!(false);
                correction
            },
            "negative_balance_unconfirmed",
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

    // Confirmed, the company's grain goes below zero and shows in the list.
    let (status, own) = world
        .call(
            "POST",
            "/movements",
            Some(world.exit(None, 1_000_000, Some(true))),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{own}");
    assert_eq!(own["negative_balances"][0]["owner_id"], Value::Null);
    assert_eq!(world.balance_of(None).await, -1_000_000);
    assert_eq!(world.total("/stock-balances?negative=true").await, 1);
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
async fn a_ticket_tells_whose_balance_it_left_negative_after_its_code_goes_to_another(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let maria = world
        .producer("Maria", "(14) 98888-7778", "111.444.777-35")
        .await;
    let out = world
        .ticket("9331", "outbound", 25_000, ("15", "João", &joao))
        .await;
    world.to_stock().await;
    let path = format!("/tickets/{out}");
    let posted = world.get(&path).await;
    let alias = posted["data"]["participants"][0]["alias_id"].as_str();

    let (status, linked) = world
        .call(
            "PATCH",
            &format!("/participant-aliases/{}", alias.unwrap()),
            Some(json!({ "partner_id": maria })),
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{linked}");
    let ticket = world.get(&path).await;
    let producer = &ticket["data"]["participants"][0];
    assert_eq!(producer["partner_id"], maria.as_str());
    let fact = &ticket["data"]["stock_negative_balance"];
    assert_eq!(*fact, posted["data"]["stock_negative_balance"]);
    assert_eq!(
        fact["of"],
        json!({
            "product_id": world.soy,
            "product_name": "Soja",
            "product_category": "grain",
            "own_stock": false,
            "partner_id": joao,
            "partner_name": "João",
        })
    );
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
    for confirm in [false, true] {
        let (status, refused) = world
            .with_key(
                &buyer,
                "POST",
                "/purchases",
                Some(world.purchase_of(&joao, 1_000_000, confirm)),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(refused["error"]["code"], "purchase_above_balance");
        assert_eq!(
            refused["error"]["message"],
            "O produtor não tem essa quantidade nesta safra. Confira o saldo dele com quem cuida do estoque."
        );
    }
    api.dispatcher.deliver_pending().await;
    assert_eq!(world.balance_of(Some(&joao)).await, -10_000_000);
    assert_eq!(world.balance_of(Some(&maria)).await, -5_000_000);
    assert_eq!(world.total("/stock-balances?negative=true").await, 2);
}

#[sqlx::test]
async fn qa_a_purchase_takes_at_most_what_the_producer_has(pool: PgPool) {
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

    // Exactly the balance is accepted.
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
        for confirm in [false, true] {
            let (status, refused) = world
                .call(
                    "POST",
                    "/purchases",
                    Some(world.purchase_of(producer, 2_000_000, confirm)),
                )
                .await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
            assert_eq!(refused["error"]["code"], "purchase_above_balance");
            assert_eq!(
                refused["error"]["message"],
                "O produtor tem 0,00 sc (0 kg) nesta safra. A compra não pode passar disso."
            );
        }
    }
    api.dispatcher.deliver_pending().await;
    assert_eq!(world.balance_of(Some(&joao)).await, 0);
    assert_eq!(world.balance_of(Some(&ana)).await, 0);
    assert_eq!(world.balance_of(None).await, 10_000_000);
    let (_, list) = world.call("GET", "/purchases", None).await;
    assert_eq!(list["meta"]["total"], 1, "{list}");
    assert_ne!(list["data"][0]["status"], "canceled", "{list}");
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

/// "Cobrir com entrada" leaves the load refused and no job posts it: a person does, and it enters
/// below zero, as the ones weighed after the closing.
#[sqlx::test]
async fn qa_the_companys_loads_enter_a_closed_harvest_below_zero_and_the_notice_shows_it(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let buyer = world
        .created(
            "/partners",
            json!({ "name": "Maria", "phone": "(14) 98888-7778", "document": "111.444.777-35", "types": ["customer"] }),
        )
        .await;
    let left = world.own_load("9351", 25_000, &buyer).await;
    api.dispatcher.deliver_pending().await;
    sqlx::query(
        "UPDATE weighing.ticket_stock
         SET stock_status = 'rejected', stock_rejection = 'insufficient_stock'",
    )
    .execute(&api.pool)
    .await
    .unwrap();
    let (status, closing) = world
        .call(
            "POST",
            "/harvest-closings",
            Some(json!({
                "harvest_id": world.harvest,
                "products": [{
                    "product_id": world.soy,
                    "beyond_stock": "missing_entry",
                    "beyond_stock_quantity": 10_000_000
                }]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{closing}");
    let run_jobs = async || {
        weighing::repost_due_tickets(
            api.pool.clone(),
            closed_months(&api.pool),
            note_supplies(&api.pool),
            None,
        )
        .await
        .unwrap();
        world.to_stock().await;
    };

    run_jobs().await;
    let waiting = world.get(&format!("/tickets/{left}")).await;
    let before = world.balance_of(None).await;
    let (status, reposted) = world
        .call("POST", &format!("/tickets/{left}/repost"), Some(json!({})))
        .await;
    run_jobs().await;
    let entered = world.balance_of(None).await;
    let after = world.own_load("9352", 20_000, &buyer).await;
    run_jobs().await;

    assert_eq!(
        waiting["data"]["stock_rejection"], "insufficient_stock",
        "{waiting}"
    );
    assert_eq!(before, 0);
    assert_eq!(status, StatusCode::OK, "{reposted}");
    assert_eq!(entered, -10_000_000);
    for ticket in [&left, &after] {
        let answer = world.get(&format!("/tickets/{ticket}")).await;
        assert_eq!(answer["data"]["stock_status"], "posted", "{answer}");
        assert!(
            answer["data"]["stock_negative_balance"].is_object(),
            "{answer}"
        );
    }
    let notice = world
        .get("/stock-balances?negative=true&exclude_closed_harvests=true&exclude_dismissed=true")
        .await;
    assert_eq!(notice["meta"]["total"], 1, "{notice}");
    assert_eq!(notice["data"][0]["owner_id"], Value::Null, "{notice}");
    assert_eq!(notice["data"][0]["harvest_id"], world.harvest.as_str());
    assert_eq!(notice["data"][0]["quantity"], -15_000_000, "{notice}");
}

/// Which grains, days and company the closing asks the scale about.
#[sqlx::test]
async fn qa_the_closing_counts_only_its_harvests_manual_tickets_waiting_for_approval(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let (status, _, second) = api
        .call(
            "POST",
            "/companies",
            Some(&world.token),
            None,
            Some(json!({ "name": "Cerealista Dois", "document": SECOND_COMPANY_DOCUMENT, "kind": "grain_merchant" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{second}");
    let company = second["data"]["id"].as_str().unwrap();
    let other = NegativeStockWorld::in_company(&api, &world.token, company).await;
    let now = chrono::Utc::now();
    let day = |ago: i64| {
        let brasilia = now.with_timezone(&chrono_tz::America::Sao_Paulo);
        (brasilia.date_naive() - chrono::TimeDelta::days(ago)).to_string()
    };
    let corn = world
        .created("/products", json!({ "name": "Milho", "category": "grain", "subcategory": "corn", "unit": "kilogram" }))
        .await;
    let previous = world
        .created("/harvests", json!({ "name": "Soja anterior", "crop": "soybean", "starts_on": day(200), "ends_on": day(31) }))
        .await;
    let chosen = Some(&world.harvest);
    let mut tickets = Vec::new();
    for (at, product, harvest, days_ago) in [
        (&world, &world.soy, chosen, 40),
        (&world, &world.soy, None, 5),
        (&world, &world.soy, Some(&previous), 5),
        (&world, &world.soy, None, 40),
        (&world, &corn, None, 5),
        (&other, &other.soy, None, 5),
        (&other, &other.soy, Some(&other.harvest), 5),
        (&world, &world.soy, None, 5),
    ] {
        tickets.push(
            at.created(
                "/manual-tickets",
                json!({
                    "direction": "inbound",
                    "product_id": product,
                    "own_stock": true,
                    "gross_weight_kg": 45_000,
                    "tare_weight_kg": 15_000,
                    "second_weighing_at": (now - chrono::TimeDelta::days(days_ago)).to_rfc3339(),
                    "harvest_id": harvest,
                    "tractor_plate": "ABC1D23",
                    "reason": "paper_ticket"
                }),
            )
            .await,
        );
    }
    sqlx::query(
        "UPDATE weighing.ticket_stock SET harvest_id = $1::uuid WHERE ticket_id = $2::uuid",
    )
    .bind(&world.harvest)
    .bind(&tickets[6])
    .execute(&api.pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE weighing.ticket_stock SET without_harvest = true WHERE ticket_id = $1::uuid",
    )
    .bind(&tickets[7])
    .execute(&api.pool)
    .await
    .unwrap();

    let preview = world
        .get(&format!(
            "/harvest-closings/preview?harvest_id={}",
            world.harvest
        ))
        .await;

    assert_eq!(preview["data"]["tickets_awaiting_approval"], 2, "{preview}");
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
    assert_ne!(cross["error"]["code"], "purchase_above_balance", "{cross}");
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
    let reposted = weighing::repost_due_tickets(
        api.pool.clone(),
        closed_months(&api.pool),
        note_supplies(&api.pool),
        None,
    )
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

    // Eight purchases of 3 t at once: the 10 t are enough for three.
    let purchases = join_all((0..8).map(|_| {
        world.call(
            "POST",
            "/purchases",
            Some(world.purchase_of(&joao, 3_000_000, true)),
        )
    }))
    .await;
    let (saved, refused): (Vec<_>, Vec<_>) = purchases
        .iter()
        .partition(|(status, _)| *status == StatusCode::CREATED);
    assert_eq!(saved.len(), 3, "{purchases:?}");
    for (_, answer) in refused {
        let code = answer["error"]["code"].as_str().unwrap();
        assert!(
            ["purchase_above_balance", "conflict"].contains(&code),
            "{answer}"
        );
    }
    join_all((0..4).map(|_| api.dispatcher.deliver_pending())).await;
    api.dispatcher.deliver_pending().await;
    assert_eq!(world.balance_of(Some(&joao)).await, 1_000_000);
    assert_eq!(world.balance_of(None).await, 9_000_000);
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
    assert_eq!(world.balance_of(Some(&joao)).await, -4_000_000);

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
    weighing::request_ticket_stock(
        api.pool.clone(),
        closed_months(&api.pool),
        note_supplies(&api.pool),
        None,
    )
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
    assert_eq!(world.balance_of(Some(&joao)).await, -10_000_000);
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
        weighing::repost_due_tickets(
            api.pool.clone(),
            closed_months(&api.pool),
            note_supplies(&api.pool),
            None
        ),
        weighing::repost_due_tickets(
            api.pool.clone(),
            closed_months(&api.pool),
            note_supplies(&api.pool),
            None
        )
    );
    let (one, two) = (one.unwrap(), two.unwrap());
    join_all((0..3).map(|_| api.dispatcher.deliver_pending())).await;
    api.dispatcher.deliver_pending().await;
    let again = weighing::repost_due_tickets(
        api.pool.clone(),
        closed_months(&api.pool),
        note_supplies(&api.pool),
        None,
    )
    .await
    .unwrap();
    weighing::request_ticket_stock(
        api.pool.clone(),
        closed_months(&api.pool),
        note_supplies(&api.pool),
        None,
    )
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
    const COMPANY_DOWN: &str = include_str!(
        "../../../../crates/inventory/migrations/20270220100000_allow_negative_company_grain.down.sql"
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
    run(&api.pool, COMPANY_DOWN).await.unwrap();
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

// ADR 0013 Amendment 1 (2026-11-15): a partner's balance of ANY product may go
// below zero (AC-4, AC-4a); the company's own stock and loss, adjustment,
// Correction, Sale and reversals keep refusing (AC-4b); a negative row carries
// value 0 and an entry into a negative keeps only the cost of the part above
// zero (AC-4c, Amendment 1 A2), never a `stock_balances_quantity_check` error.

/// The raw row `(quantity, value)` of a product's balance (no harvest), read
/// straight from the table so the CHECK-relevant `value` is visible.
async fn raw_balance(api: &Running, product: &str, owner: Option<&str>) -> (i64, i64) {
    sqlx::query_as(
        "SELECT quantity, value FROM inventory.stock_balances
         WHERE product_id = $1 AND owner_id IS NOT DISTINCT FROM $2 AND harvest_id IS NULL",
    )
    .bind(product.parse::<Uuid>().unwrap())
    .bind(owner.map(|owner| owner.parse::<Uuid>().unwrap()))
    .fetch_optional(&api.pool)
    .await
    .unwrap()
    .unwrap_or((0, 0))
}

fn non_grain(product: &str, owner: Option<&str>, quantity: i64, cost: Option<i64>) -> Value {
    let mut line = json!({ "product_id": product, "owner_id": owner, "quantity": quantity });
    if let Some(cost) = cost {
        line["cost"] = json!(cost);
    }
    line
}

impl NegativeStockWorld<'_> {
    async fn posted(&self, body: Value) -> Value {
        let (status, answer) = self.call("POST", "/movements", Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        answer
    }

    async fn reversed(&self, movement: &Value) -> (StatusCode, Value) {
        self.call(
            "POST",
            &format!(
                "/movements/{}/reverse",
                movement["data"]["id"].as_str().unwrap()
            ),
            None,
        )
        .await
    }

    /// A scale ticket of another product (scale code `product_code`), its
    /// producer and product aliases linked to `partner` and `product`.
    async fn ticket_of(
        &self,
        external_id: &str,
        direction: &str,
        gross: i64,
        producer: (&str, &str, &str),
        product: (&str, &str),
    ) -> String {
        let mut body = scale_ticket(
            &self.scale,
            external_id,
            direction,
            gross,
            (producer.0, producer.1),
            None,
        );
        body["product"] =
            json!({ "external_id": product.0, "name": format!("PRODUTO {}", product.0) });
        let (status, _, ticket) = self
            .api
            .call("POST", "/tickets", Some(&self.bearer), None, Some(body))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{ticket}");
        for (path, link) in [
            (
                format!(
                    "/participant-aliases/{}",
                    ticket["data"]["participants"][0]["alias_id"]
                        .as_str()
                        .unwrap()
                ),
                json!({ "partner_id": producer.2 }),
            ),
            (
                format!(
                    "/product-aliases/{}",
                    ticket["data"]["product"]["alias_id"].as_str().unwrap()
                ),
                json!({ "product_id": product.1 }),
            ),
        ] {
            let (status, answer) = self.call("PATCH", &path, Some(link)).await;
            assert!(
                status == StatusCode::OK || status == StatusCode::UNPROCESSABLE_ENTITY,
                "{path} {answer}"
            );
        }
        ticket["data"]["id"].as_str().unwrap().to_string()
    }
}

#[sqlx::test]
async fn qa_a_partners_non_grain_product_goes_negative_by_hand_and_comes_back_with_only_the_cost_above_zero(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let maria = world
        .producer("Maria", "(14) 98888-7778", "111.444.777-35")
        .await;
    let diesel = world
        .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
        .await;
    let exit = |owner: Option<&str>, quantity: i64, confirm: Option<bool>| {
        let mut body =
            json!({ "kind": "exit", "lines": [non_grain(&diesel, owner, quantity, None)] });
        if let Some(confirm) = confirm {
            body["confirm_negative_balance"] = json!(confirm);
        }
        body
    };
    let entry = |owner: Option<&str>, quantity: i64, cost: i64| json!({ "kind": "entry", "lines": [non_grain(&diesel, owner, quantity, Some(cost))] });

    // 10 L of João's diesel worth R$ 500,00.
    world.posted(entry(Some(&joao), 10_000, 50_000)).await;
    assert_eq!(
        raw_balance(&api, &diesel, Some(&joao)).await,
        (10_000, 50_000)
    );

    // AC-4a: beyond the balance, unconfirmed (absent or false) refuses with the
    // non-grain text and writes nothing.
    for confirm in [None, Some(false)] {
        let unconfirmed = world
            .refused(
                exit(Some(&joao), 16_000, confirm),
                "negative_balance_unconfirmed",
            )
            .await;
        assert_eq!(
            unconfirmed["error"]["message"],
            "O produtor não tem essa quantidade deste produto no estoque. Se lançar assim, o saldo dele fica negativo.",
            "{unconfirmed}"
        );
    }
    assert_eq!(
        raw_balance(&api, &diesel, Some(&joao)).await,
        (10_000, 50_000)
    );

    // The CHECK trap (A2): a valued row crossing zero takes all its value as
    // the exit's cost and is left at value 0 — no 500.
    let crossing = world.posted(exit(Some(&joao), 16_000, Some(true))).await;
    assert_eq!(crossing["data"]["lines"][0]["cost"], -50_000, "{crossing}");
    assert_eq!(
        crossing["negative_balances"],
        json!([{ "product_id": diesel, "owner_id": joao, "harvest_id": null, "quantity": -6_000 }]),
        "{crossing}"
    );
    assert_eq!(raw_balance(&api, &diesel, Some(&joao)).await, (-6_000, 0));
    let further = world.posted(exit(Some(&joao), 1_000, Some(true))).await;
    assert_eq!(further["data"]["lines"][0]["cost"], 0, "{further}");
    assert_eq!(raw_balance(&api, &diesel, Some(&joao)).await, (-7_000, 0));

    // The list shows it negative with no average cost and value 0 (AC-18).
    let negatives = world.get("/stock-balances?negative=true").await;
    assert_eq!(negatives["meta"]["total"], 1, "{negatives}");
    let row = &negatives["data"][0];
    assert_eq!(row["product_id"], diesel.as_str(), "{row}");
    assert_eq!(row["quantity"], -7_000, "{row}");
    assert_eq!(row["negative"], true, "{row}");
    assert_eq!(row["value"], 0, "{row}");
    assert!(row["average_cost"].is_null(), "{row}");

    // AC-4b on the negative partner row and on the company's own diesel; an
    // unconfirmed decrease or Correction asks for the confirmation (#82).
    for body in [
        json!({ "kind": "loss", "reason": "Quebra", "confirm_negative_balance": true, "lines": [non_grain(&diesel, Some(&joao), 1, None)] }),
        json!({ "kind": "transfer", "transfer_purpose": "sale", "confirm_negative_balance": true, "lines": [non_grain(&diesel, None, 1, None), non_grain(&diesel, Some(&maria), 1, None)] }),
        exit(None, 1, Some(true)),
    ] {
        world.refused(body, "insufficient_stock").await;
    }
    for body in [
        json!({ "kind": "adjustment", "direction": "decrease", "reason": "Inventário", "lines": [non_grain(&diesel, Some(&joao), 1, None)] }),
        json!({ "kind": "transfer", "transfer_purpose": "correction", "lines": [non_grain(&diesel, Some(&joao), 1, None), non_grain(&diesel, Some(&maria), 1, None)] }),
    ] {
        world.refused(body, "negative_balance_unconfirmed").await;
    }
    assert_eq!(raw_balance(&api, &diesel, Some(&joao)).await, (-7_000, 0));
    assert_eq!(raw_balance(&api, &diesel, Some(&maria)).await, (0, 0));
    assert_eq!(raw_balance(&api, &diesel, None).await, (0, 0));

    // ADR 0032 D1: a hand exit is now reversible. Reversing the exit taken at
    // cost 0 below zero puts its 1 L back at its known cost (0): still
    // negative → value 0, and the CHECK holds. A manual entry stays not
    // reversible. Entries into the negative: still negative → value 0;
    // crossing zero → only the part above zero, at the entry's cost per unit
    // (A2.2, unchanged by delta 1).
    let (status, reversed) = world.reversed(&further).await;
    assert_eq!(status, StatusCode::OK, "{reversed}");
    let reversal = world
        .get(&format!(
            "/movements/{}",
            reversed["data"]["reversed_by_id"].as_str().unwrap()
        ))
        .await;
    assert_eq!(reversal["data"]["kind"], "reversal", "{reversal}");
    assert_eq!(
        reversal["data"]["lines"][0]["quantity"], 1_000,
        "{reversal}"
    );
    assert_eq!(reversal["data"]["lines"][0]["cost"], 0, "{reversal}");
    assert_eq!(raw_balance(&api, &diesel, Some(&joao)).await, (-6_000, 0));
    let (status, again) = world.reversed(&further).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{again}");
    assert_eq!(again["error"]["code"], "movement_not_reversible", "{again}");
    let small = world.posted(entry(Some(&joao), 1_000, 10_000)).await;
    assert_eq!(raw_balance(&api, &diesel, Some(&joao)).await, (-5_000, 0));
    let (status, refused) = world.reversed(&small).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(
        refused["error"]["code"], "movement_not_reversible",
        "{refused}"
    );
    world.posted(entry(Some(&joao), 10_000, 20_000)).await;
    assert_eq!(
        raw_balance(&api, &diesel, Some(&joao)).await,
        (5_000, 10_000)
    );
    let back_to_list = world.get("/stock-balances?negative=true").await;
    assert_eq!(back_to_list["meta"]["total"], 0, "{back_to_list}");
    no_negative_row_has_value(&api).await;

    // The company's own stock is untouched by the partner's flows.
    world.posted(entry(None, 2_000, 8_000)).await;
    world.posted(exit(None, 500, None)).await;
    assert_eq!(raw_balance(&api, &diesel, None).await, (1_500, 6_000));

    // The purchase origin of a non-grain product cannot be reached through the
    // API: finance buys grain only, so nothing goes negative that way.
    let mut diesel_purchase = world.purchase_of(&maria, 1_000, true);
    diesel_purchase["product_id"] = json!(diesel);
    let (status, refused) = world
        .call("POST", "/purchases", Some(diesel_purchase))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "product_not_grain", "{refused}");
    assert_eq!(raw_balance(&api, &diesel, Some(&maria)).await, (0, 0));
}

#[sqlx::test]
async fn qa_a_partners_non_grain_ticket_beyond_a_valued_balance_posts_negative(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let firewood = world
        .created("/products", json!({ "name": "Lenha", "category": "fuel", "subcategory": "firewood", "unit": "kilogram" }))
        .await;
    // 4 t of João's firewood worth R$ 800,00.
    world
        .posted(json!({ "kind": "entry", "lines": [non_grain(&firewood, Some(&joao), 4_000_000, Some(80_000))] }))
        .await;

    // 10 t net leave on an outbound ticket: posted, 6 t below zero, value 0.
    let out = world
        .ticket_of(
            "9501",
            "outbound",
            25_000,
            ("15", "João", &joao),
            ("77", &firewood),
        )
        .await;
    world.to_stock().await;
    let ticket = world.get(&format!("/tickets/{out}")).await;
    assert_eq!(ticket["data"]["stock_status"], "posted", "{ticket}");
    assert!(ticket["data"]["stock_rejection"].is_null(), "{ticket}");
    let fact = &ticket["data"]["stock_negative_balance"];
    assert!(fact["harvest_id"].is_null(), "{fact}");
    assert_eq!(kg(&fact["quantity_kg"]), -6_000.0, "{fact}");
    assert_eq!(
        raw_balance(&api, &firewood, Some(&joao)).await,
        (-6_000_000, 0)
    );
    let costs: i64 = sqlx::query_scalar(
        "SELECT l.cost FROM inventory.movement_lines l
         JOIN inventory.movements m ON m.id = l.movement_id WHERE m.origin_id = $1",
    )
    .bind(out.parse::<Uuid>().unwrap())
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(costs, -80_000);
    let flagged = world.get("/tickets?negative_balance=true").await;
    assert_eq!(flagged["meta"]["total"], 1, "{flagged}");

    // A2 delta 1: reverting the ticket is a Reversal crossing zero; it gives
    // back the whole R$ 800,00 the exit took (c5b3f6d1 left 4/10 of it).
    let (status, reverting) = world
        .call(
            "POST",
            &format!("/tickets/{out}/revert"),
            Some(json!({ "reason": "Peso errado" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reverting}");
    api.dispatcher.deliver_pending().await;
    let reverted = world.get(&format!("/tickets/{out}")).await;
    assert_eq!(reverted["data"]["stock_status"], "reverted", "{reverted}");
    assert_eq!(
        raw_balance(&api, &firewood, Some(&joao)).await,
        (4_000_000, 80_000)
    );
    no_negative_row_has_value(&api).await;

    // Out again, then a later outbound pushes further down; reverting the first
    // stays below zero → value 0; reverting the second crosses zero again and
    // gives back what it took (0): the R$ 800,00 that the first exit took was
    // given back while still below zero, the accepted residual of the ruling.
    let again = world
        .ticket_of(
            "9504",
            "outbound",
            25_000,
            ("15", "João", &joao),
            ("77", &firewood),
        )
        .await;
    world.to_stock().await;
    let further = world
        .ticket_of(
            "9505",
            "outbound",
            25_000,
            ("15", "João", &joao),
            ("77", &firewood),
        )
        .await;
    world.to_stock().await;
    assert_eq!(
        raw_balance(&api, &firewood, Some(&joao)).await,
        (-16_000_000, 0)
    );
    for ticket in [&again, &further] {
        let (status, reverting) = world
            .call(
                "POST",
                &format!("/tickets/{ticket}/revert"),
                Some(json!({ "reason": "Peso errado" })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{reverting}");
        api.dispatcher.deliver_pending().await;
        no_negative_row_has_value(&api).await;
        if ticket == &again {
            assert_eq!(
                raw_balance(&api, &firewood, Some(&joao)).await,
                (-6_000_000, 0)
            );
        }
    }
    assert_eq!(
        raw_balance(&api, &firewood, Some(&joao)).await,
        (4_000_000, 0)
    );

    // An inbound ticket adds quantity with no cost (never above the CHECK).
    world
        .ticket_of(
            "9502",
            "inbound",
            23_000,
            ("15", "João", &joao),
            ("77", &firewood),
        )
        .await;
    world.to_stock().await;
    assert_eq!(
        raw_balance(&api, &firewood, Some(&joao)).await,
        (12_000_000, 0)
    );

    // The company's own firewood still refuses a ticket beyond its balance.
    let own = world
        .producer("Fazenda", "(14) 98888-7700", "390.533.447-05")
        .await;
    let own_out = world
        .ticket_of(
            "9503",
            "outbound",
            16_000,
            ("99", "Fazenda", &own),
            ("77", &firewood),
        )
        .await;
    sqlx::query(
        "UPDATE weighing.participant_aliases SET own_stock = true, partner_id = NULL
         WHERE id = (SELECT alias_id FROM weighing.ticket_participants WHERE ticket_id = $1)",
    )
    .bind(own_out.parse::<Uuid>().unwrap())
    .execute(&api.pool)
    .await
    .unwrap();
    world.to_stock().await;
    let own_ticket = world.get(&format!("/tickets/{own_out}")).await;
    assert_eq!(
        own_ticket["data"]["stock_status"], "rejected",
        "{own_ticket}"
    );
    assert_eq!(
        own_ticket["data"]["stock_rejection"], "insufficient_stock",
        "{own_ticket}"
    );
}

#[sqlx::test]
async fn qa_the_any_product_rollout_reposts_a_stale_non_grain_refusal_once_and_its_migration_is_idempotent(
    pool: PgPool,
) {
    const S1B_UP: &str = include_str!(
        "../../../../crates/weighing/migrations/20261115120000_flag_refused_tickets_for_repost.up.sql"
    );
    const S1B_DOWN: &str = include_str!(
        "../../../../crates/weighing/migrations/20261115120000_flag_refused_tickets_for_repost.down.sql"
    );
    async fn run(pool: &PgPool, sql: &'static str) {
        let mut tx = pool.begin().await.unwrap();
        sqlx::raw_sql(sql).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
    }
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let firewood = world
        .created("/products", json!({ "name": "Lenha", "category": "fuel", "subcategory": "firewood", "unit": "kilogram" }))
        .await;
    // A firewood exit refused under the old rule; the 11-04 rollout already
    // spent its one re-send (flag cleared), so only the new migration helps.
    let stale = world
        .ticket_of(
            "9601",
            "outbound",
            25_000,
            ("15", "João", &joao),
            ("77", &firewood),
        )
        .await;
    let inbound = world
        .ticket_of(
            "9602",
            "inbound",
            20_000,
            ("15", "João", &joao),
            ("77", &firewood),
        )
        .await;
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = 'rejected',
           stock_rejection = 'insufficient_stock', repost_due = false
         WHERE ticket_id = ANY($1)",
    )
    .bind(vec![
        stale.parse::<Uuid>().unwrap(),
        inbound.parse::<Uuid>().unwrap(),
    ])
    .execute(&api.pool)
    .await
    .unwrap();
    // An outbound producer ticket refused for another reason is not flagged.
    let other = world
        .ticket_of(
            "9603",
            "outbound",
            21_000,
            ("15", "João", &joao),
            ("77", &firewood),
        )
        .await;
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = 'rejected',
           stock_rejection = 'harvest_required', repost_due = false
         WHERE ticket_id = $1",
    )
    .bind(other.parse::<Uuid>().unwrap())
    .execute(&api.pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM outbox.events WHERE event_type = 'TicketStockRequested'")
        .execute(&api.pool)
        .await
        .unwrap();
    let flags = || async {
        sqlx::query_as::<_, (Uuid, bool)>(
            "SELECT ticket_id, repost_due FROM weighing.ticket_stock ORDER BY ticket_id",
        )
        .fetch_all(&api.pool)
        .await
        .unwrap()
    };
    let before = flags().await;

    // Up flags the producer's outbound refusal only, not the inbound one.
    run(&api.pool, S1B_UP).await;
    let flagged = flags().await;
    let flagged_ids: Vec<String> = flagged
        .iter()
        .filter(|(_, due)| *due)
        .map(|(id, _)| id.to_string())
        .collect();
    assert_eq!(flagged_ids, vec![stale.clone()], "{flagged:?}");
    // Up twice is harmless; down is a no-op.
    run(&api.pool, S1B_UP).await;
    assert_eq!(flags().await, flagged);
    run(&api.pool, S1B_DOWN).await;
    assert_eq!(flags().await, flagged);
    assert_ne!(before, flagged);

    // The job re-sends it exactly once and it posts below zero.
    let first = weighing::repost_due_tickets(
        api.pool.clone(),
        closed_months(&api.pool),
        note_supplies(&api.pool),
        None,
    )
    .await
    .unwrap();
    api.dispatcher.deliver_pending().await;
    let second = weighing::repost_due_tickets(
        api.pool.clone(),
        closed_months(&api.pool),
        note_supplies(&api.pool),
        None,
    )
    .await
    .unwrap();
    api.dispatcher.deliver_pending().await;
    assert_eq!((first, second), (1, 0));
    let ticket = world.get(&format!("/tickets/{stale}")).await;
    assert_eq!(ticket["data"]["stock_status"], "posted", "{ticket}");
    assert!(ticket["data"]["stock_rejection"].is_null(), "{ticket}");
    assert_eq!(
        kg(&ticket["data"]["stock_negative_balance"]["quantity_kg"]),
        -10_000.0,
        "{ticket}"
    );
    assert_eq!(movements_of(&api, &stale).await, 1);
    assert_eq!(
        raw_balance(&api, &firewood, Some(&joao)).await,
        (-10_000_000, 0)
    );
    // Up again after the repost flags nothing new.
    run(&api.pool, S1B_UP).await;
    assert!(flags().await.iter().all(|(_, due)| !due));
}

/// No row breaks the A2 invariant: a negative row carries value 0 and no value
/// is negative (what `stock_balances_quantity_check` and the value CHECK hold).
async fn no_negative_row_has_value(api: &Running) {
    let broken: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM inventory.stock_balances
         WHERE (quantity < 0 AND value <> 0) OR value < 0",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(broken, 0);
}

// A2 delta 1 on grain (grain carries no cost, so value stays 0): the reversal of
// a purchase and of a ticket that took a producer below zero crosses zero back
// with the right quantity and never trips a CHECK.
#[sqlx::test]
async fn qa_grain_reversals_crossing_zero_restore_the_quantity_and_keep_value_zero(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    world
        .ticket("9701", "inbound", 25_000, ("15", "João", &joao))
        .await;
    world.to_stock().await;
    assert_eq!(world.balance_of(Some(&joao)).await, 10_000_000);

    // A purchase of 8 t, then a ticket of 5 t, leave João at −3 t.
    let (status, bought) = world
        .call(
            "POST",
            "/purchases",
            Some(world.purchase_of(&joao, 8_000_000, false)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{bought}");
    api.dispatcher.deliver_pending().await;
    world
        .ticket("9703", "outbound", 20_000, ("15", "João", &joao))
        .await;
    world.to_stock().await;
    assert_eq!(world.balance_of(Some(&joao)).await, -3_000_000);
    assert_eq!(world.balance_of(None).await, 8_000_000);
    let purchase: Uuid = sqlx::query_scalar(
        "SELECT id FROM inventory.movements WHERE origin = 'purchase' AND kind = 'transfer'",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();

    // An outbound ticket takes him further down; reverting it stays below zero.
    let out = world
        .ticket("9702", "outbound", 25_000, ("15", "João", &joao))
        .await;
    world.to_stock().await;
    assert_eq!(world.balance_of(Some(&joao)).await, -13_000_000);
    let (status, reverting) = world
        .call(
            "POST",
            &format!("/tickets/{out}/revert"),
            Some(json!({ "reason": "Peso errado" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reverting}");
    api.dispatcher.deliver_pending().await;
    let reverted = world.get(&format!("/tickets/{out}")).await;
    assert_eq!(reverted["data"]["stock_status"], "reverted", "{reverted}");
    assert_eq!(world.balance_of(Some(&joao)).await, -3_000_000);
    no_negative_row_has_value(&api).await;

    // Reversing the purchase crosses zero: João back at 5 t, company at 0.
    let (status, back) = world
        .call(
            "POST",
            &format!("/movements/{purchase}/reverse"),
            Some(json!({ "reason": "Compra em dobro" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{back}");
    assert_eq!(world.balance_of(Some(&joao)).await, 5_000_000);
    assert_eq!(world.balance_of(None).await, 0);
    let values: Vec<i64> =
        sqlx::query_scalar("SELECT value FROM inventory.stock_balances WHERE product_id = $1")
            .bind(world.soy.parse::<Uuid>().unwrap())
            .fetch_all(&api.pool)
            .await
            .unwrap();
    assert!(values.iter().all(|value| *value == 0), "{values:?}");
    no_negative_row_has_value(&api).await;
}

#[sqlx::test]
async fn each_refused_load_is_posted_or_refused_again_as_its_line_promised(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let joao = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    let today = chrono::Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive();
    let older = world
        .created("/harvests", json!({ "name": "Soja anterior", "crop": "soybean", "starts_on": (today - chrono::TimeDelta::days(400)).to_string(), "ends_on": (today - chrono::TimeDelta::days(31)).to_string() }))
        .await;
    let residue = world
        .created(
            "/products",
            json!({ "name": "Quirera", "category": "other", "unit": "kilogram" }),
        )
        .await;
    let urea = world
        .created(
            "/products",
            json!({ "name": "Ureia", "category": "fertilizer", "subcategory": "urea", "unit": "kilogram" }),
        )
        .await;
    for line in [
        json!({ "product_id": world.soy, "owner_id": joao, "harvest_id": older, "quantity": 3_000_000 }),
        json!({ "product_id": world.soy, "owner_id": joao, "harvest_id": world.harvest, "quantity": 2_000_000 }),
        json!({ "product_id": world.soy, "harvest_id": world.harvest, "quantity": 9_000_000 }),
        json!({ "product_id": residue, "quantity": 12_000_000, "cost": 1_200 }),
        json!({ "product_id": urea, "quantity": 30_000_000, "cost": 9_000 }),
    ] {
        world
            .posted(json!({ "kind": "entry", "lines": [line] }))
            .await;
    }
    let beyond = world
        .refused_before_the_rule("9701", 25_000, ("15", "João", &joao))
        .await;
    let mut own = Vec::new();
    for (external_id, code, product) in [
        ("9702", "3", &world.soy),
        ("9703", "9", &residue),
        ("9704", "10", &urea),
    ] {
        let ticket = world
            .ticket_of(
                external_id,
                "outbound",
                25_000,
                ("1", "Companhia", &joao),
                (code, product),
            )
            .await;
        own.push(ticket);
    }
    sqlx::query(
        "UPDATE weighing.participant_aliases SET partner_id = NULL, own_stock = true
         WHERE external_id = '1'",
    )
    .execute(&api.pool)
    .await
    .unwrap();
    for ticket in &own {
        world.refuse(ticket).await;
    }

    let listed = world.get("/tickets/refused").await;
    let line = |ticket: &str| {
        let lines = listed["data"].as_array().unwrap();
        lines
            .iter()
            .find(|line| line["ticket"]["id"] == ticket)
            .unwrap()
    };
    let places = |ticket: &str| {
        let harvests = line(ticket)["balance_harvests"].as_array().unwrap();
        harvests
            .iter()
            .map(|harvest| harvest["harvest_name"].clone())
            .collect::<Vec<_>>()
    };
    let every_harvest = [Value::Null, json!("Soja anterior"), json!("Soja atual")];
    assert_eq!(listed["meta"]["total"], 4, "{listed}");
    assert_eq!(places(&beyond), every_harvest);
    assert_eq!(places(&own[0]), every_harvest);
    assert!(places(&own[1]).is_empty());
    assert_eq!(
        line(&own[0])["can_repost"],
        inventory::grain_ticket_may_go_negative(None)
    );
    assert_eq!(line(&own[2])["can_repost"], true);

    for (ticket, product, owner) in [
        (&beyond, &world.soy, Some(&joao)),
        (&own[0], &world.soy, None),
        (&own[1], &residue, None),
        (&own[2], &urea, None),
    ] {
        let promised = line(ticket);
        let (status, answer) = world
            .call(
                "POST",
                &format!("/tickets/{ticket}/repost"),
                Some(json!({})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        api.dispatcher.deliver_pending().await;
        let sent = world.get(&format!("/tickets/{ticket}")).await;
        let posted = sent["data"]["stock_status"] == "posted";
        let left: i64 = sqlx::query_scalar(
            "SELECT sum(quantity)::bigint FROM inventory.stock_balances
             WHERE product_id = $1 AND owner_id IS NOT DISTINCT FROM $2",
        )
        .bind(product.parse::<Uuid>().unwrap())
        .bind(owner.map(|owner| owner.parse::<Uuid>().unwrap()))
        .fetch_one(&api.pool)
        .await
        .unwrap();

        assert_eq!(promised["can_repost"], posted, "{promised} {sent}");
        assert_eq!(
            promised["repost_blocker"], sent["data"]["stock_rejection"],
            "{promised} {sent}"
        );
        let expected = if posted {
            &promised["balance_after_kg"]
        } else {
            &promised["balance_kg"]
        };
        assert_eq!(kg(expected) * 1_000.0, left as f64, "{promised} {sent}");
    }
}
