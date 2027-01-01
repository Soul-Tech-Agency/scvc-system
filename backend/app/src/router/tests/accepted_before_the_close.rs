use std::time::Duration;

use chrono::{DateTime, Datelike, Days, NaiveDate, TimeZone, Utc};
use shared_kernel::period_lock::hold_periods;

use super::*;

fn today() -> NaiveDate {
    Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive()
}

fn this_month() -> NaiveDate {
    today().with_day(1).unwrap()
}

/// The last day of the month before this one: the latest month a person can close.
fn last_day() -> NaiveDate {
    this_month() - Days::new(1)
}

fn last_month() -> NaiveDate {
    last_day().with_day(1).unwrap()
}

fn noon_of(date: NaiveDate) -> DateTime<Utc> {
    chrono_tz::America::Sao_Paulo
        .from_local_datetime(&date.and_hms_opt(12, 0, 0).unwrap())
        .unwrap()
        .with_timezone(&Utc)
}

const CLOSE_MONTH: &str = "INSERT INTO finance.month_closes
   (id, company_id, month, closed_by, closed_at, close_cause)
 VALUES (gen_random_uuid(), $1, $2, gen_random_uuid(), now(), 'manual')";

struct World {
    api: Running,
    token: String,
    company: String,
    account: String,
    corn: String,
    diesel: String,
    harvest: String,
    producer: String,
    supplier: String,
    fuel: String,
}

impl World {
    async fn new(pool: PgPool) -> Self {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let mut world = Self {
            api,
            token,
            company,
            account: String::new(),
            corn: String::new(),
            diesel: String::new(),
            harvest: String::new(),
            producer: String::new(),
            supplier: String::new(),
            fuel: String::new(),
        };
        world.account = world
            .created(
                "/accounts",
                json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": last_month() }),
            )
            .await;
        world
            .ok(
                "PATCH",
                &format!("/accounts/{}/close-settings", world.account),
                json!({ "statement_mode": "without_statement", "first_close_month": month_of(last_month()), "version": 0 }),
            )
            .await;
        world.corn = world
            .created(
                "/products",
                json!({ "name": "Milho", "category": "grain", "subcategory": "corn", "unit": "kilogram" }),
            )
            .await;
        world.diesel = world
            .created(
                "/products",
                json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }),
            )
            .await;
        world.harvest = world
            .created(
                "/harvests",
                json!({ "name": "Milho atual", "crop": "corn", "starts_on": last_month() - Days::new(30), "ends_on": today() + Days::new(200) }),
            )
            .await;
        world.producer = world
            .created(
                "/partners",
                json!({ "name": "João", "phone": "(14) 98888-7777", "document": "529.982.247-25", "types": ["producer"] }),
            )
            .await;
        world.supplier = world
            .created(
                "/partners",
                json!({ "name": "Posto", "phone": "(14) 98888-7778", "document": "111.444.777-35", "types": ["supplier"] }),
            )
            .await;
        world.fuel = world.get("/categories?per_page=100").await["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|category| category["name"] == "Combustível")
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        world.api.dispatcher.deliver_pending().await;
        world
    }

    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let (status, _, answer) = self
            .api
            .call(method, path, Some(&self.token), Some(&self.company), body)
            .await;
        (status, answer)
    }

    async fn ok(&self, method: &str, path: &str, body: Value) -> Value {
        let (status, answer) = self.call(method, path, Some(body)).await;
        assert!(status.is_success(), "{method} {path} {status} {answer}");
        answer
    }

    async fn created(&self, path: &str, body: Value) -> String {
        self.ok("POST", path, body).await["data"]["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    async fn get(&self, path: &str) -> Value {
        let (status, answer) = self.call("GET", path, None).await;
        assert_eq!(status, StatusCode::OK, "{path} {answer}");
        answer
    }

    fn company_id(&self) -> Uuid {
        self.company.parse().unwrap()
    }

    /// Of the 6 t the producer has, put in his balance with no movement.
    async fn purchase(&self) -> Value {
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2::uuid, $3::uuid, $4::uuid, 6000000, 0)",
        )
        .bind(self.company_id())
        .bind(&self.corn)
        .bind(&self.producer)
        .bind(&self.harvest)
        .execute(&self.api.pool)
        .await
        .unwrap();
        json!({
            "producer_id": self.producer, "product_id": self.corn, "harvest_id": self.harvest,
            "quantity": 6_000_000, "purchased_on": last_day(),
        })
    }

    fn input_purchase(&self) -> Value {
        json!({
            "supplier_id": self.supplier, "purchased_on": last_day(), "category_id": self.fuel,
            "items": [{ "product_id": self.diesel, "quantity": 2_000_000, "cost": 1_200_000 }],
            "installments": [{ "due_on": today() + Days::new(30), "amount": 1_200_000 }],
        })
    }

    fn harvest_closing(&self) -> Value {
        json!({
            "harvest_id": self.harvest,
            "products": [{ "product_id": self.corn, "beyond_stock": "technical_surplus", "beyond_stock_quantity": 9_000_000, "surplus_price_per_sack": 12_000 }],
        })
    }

    /// A ticket of 10 t of the company's own grain refused by the stock, which holds 1 t, before
    /// that grain could go below zero (EST-10): the sobra of its harvest.
    async fn refused_exit(&self) -> String {
        self.created(
            "/movements",
            json!({ "kind": "entry", "lines": [{ "product_id": self.corn, "harvest_id": self.harvest, "quantity": 1_000_000 }] }),
        )
        .await;
        let me = self.get("/me").await["data"]["id"].clone();
        let scale = self
            .created(
                "/scales",
                json!({ "name": "Balança", "responsible_user_id": me }),
            )
            .await;
        let key = self
            .ok(
                "POST",
                "/integration-keys",
                json!({ "name": "Automação", "permissions": ["ticket:create"] }),
            )
            .await;
        let bearer = format!("Bearer {}", key["key"].as_str().unwrap());
        let mut body = scale_ticket(
            &scale,
            "1",
            "outbound",
            25_000,
            ("0", "Próprio"),
            Some(("20", "Comprador")),
        );
        body["first_weighing_at"] = json!(noon_of(last_day()));
        body["second_weighing_at"] = json!(noon_of(last_day()));
        let (status, _, ticket) = self
            .api
            .call("POST", "/tickets", Some(&bearer), None, Some(body))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{ticket}");
        let ticket = &ticket["data"];
        let buyer = self
            .created(
                "/partners",
                json!({ "name": "Comprador", "phone": "(14) 98888-7779", "document": "390.533.447-05", "types": ["customer"] }),
            )
            .await;
        for (path, alias, link) in [
            (
                "product-aliases",
                &ticket["product"]["alias_id"],
                json!({ "product_id": self.corn }),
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
            self.ok(
                "PATCH",
                &format!("/{path}/{}", alias.as_str().unwrap()),
                link,
            )
            .await;
        }
        self.api.dispatcher.deliver_pending().await;
        let id = ticket["id"].as_str().unwrap().to_string();
        sqlx::query(
            "UPDATE weighing.ticket_stock
             SET stock_status = 'rejected', stock_rejection = 'insufficient_stock'
             WHERE ticket_id = $1::uuid",
        )
        .bind(&id)
        .execute(&self.api.pool)
        .await
        .unwrap();
        assert_eq!(
            self.stock_of(&id).await,
            ("rejected".to_string(), json!("insufficient_stock"))
        );
        id
    }

    async fn stock_of(&self, ticket: &str) -> (String, Value) {
        let ticket = self.get(&format!("/tickets/{ticket}")).await["data"].clone();
        (
            ticket["stock_status"].as_str().unwrap().to_string(),
            ticket["stock_rejection"].clone(),
        )
    }

    async fn run_jobs(&self) {
        let pool = &self.api.pool;
        self.api.dispatcher.deliver_pending().await;
        weighing::request_ticket_stock(
            pool.clone(),
            closed_months(pool),
            note_supplies(pool),
            None,
        )
        .await
        .unwrap();
        self.api.dispatcher.deliver_pending().await;
        weighing::repost_due_tickets(pool.clone(), closed_months(pool), note_supplies(pool), None)
            .await
            .unwrap();
        self.api.dispatcher.deliver_pending().await;
    }

    async fn close_last_month(&self) {
        self.ok(
            "POST",
            &format!("/accounts/{}/period-closes", self.account),
            json!({ "month": month_of(last_month()), "counted_balance_cents": 0 }),
        )
        .await;
        let month = self
            .get(&format!("/period-closes/months/{}", month_of(last_month())))
            .await;
        assert_eq!(month["data"]["state"], "closed", "{month}");
    }

    async fn queued(&self, event_type: &str) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM outbox.events WHERE event_type = $1")
            .bind(event_type)
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }

    /// Delivers what is queued, then the event of this type once more.
    async fn deliver_twice(&self, event_type: &str) {
        assert_eq!(self.queued(event_type).await, 1);
        sqlx::query(
            "CREATE TABLE public.kept AS SELECT * FROM outbox.events WHERE event_type = $1",
        )
        .bind(event_type)
        .execute(&self.api.pool)
        .await
        .unwrap();
        self.api.dispatcher.deliver_pending().await;
        assert_eq!(self.queued(event_type).await, 0);
        let first = self.stock().await;
        sqlx::query("INSERT INTO outbox.events SELECT * FROM public.kept")
            .execute(&self.api.pool)
            .await
            .unwrap();
        self.api.dispatcher.deliver_pending().await;
        assert_eq!(self.queued(event_type).await, 0);
        assert_eq!(self.stock().await, first);
        let failed: i64 =
            sqlx::query_scalar("SELECT count(*) FROM outbox.events WHERE last_error IS NOT NULL")
                .fetch_one(&self.api.pool)
                .await
                .unwrap();
        assert_eq!(failed, 0);
    }

    /// The origin and month of each movement, with the quantity of its last line.
    async fn stock(&self) -> Vec<(String, NaiveDate, i64)> {
        sqlx::query_as(
            "SELECT m.origin,
                    date_trunc('month', m.occurred_at AT TIME ZONE 'America/Sao_Paulo')::date,
                    (SELECT l.quantity FROM inventory.movement_lines l
                     WHERE l.movement_id = m.id ORDER BY l.quantity DESC LIMIT 1)
             FROM inventory.movements m ORDER BY m.created_at, m.id",
        )
        .fetch_all(&self.api.pool)
        .await
        .unwrap()
    }

    /// Sends the write while a close of `month` holds its key and commits: the read before the
    /// lock still sees the month open.
    async fn refused_under_the_key(&self, month: NaiveDate, path: &str, body: Value) {
        let mut closer = self.api.pool.begin().await.unwrap();
        hold_periods(&mut closer, &[(self.company_id(), month)])
            .await
            .unwrap();
        sqlx::query(CLOSE_MONTH)
            .bind(self.company_id())
            .bind(month)
            .execute(&mut *closer)
            .await
            .unwrap();
        let close = async {
            for _ in 0..3_000 {
                let waiting: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM pg_stat_activity
                     WHERE datname = current_database() AND wait_event_type = 'Lock'",
                )
                .fetch_one(&self.api.pool)
                .await
                .unwrap();
                if waiting > 0 {
                    closer.commit().await.unwrap();
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("the write did not wait for the month's key");
        };

        let ((status, refused), ()) = tokio::join!(self.call("POST", path, Some(body)), close);

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(refused["error"]["code"], "period_closed", "{refused}");
    }

    async fn rows(&self, table: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }
}

fn month_of(date: NaiveDate) -> String {
    date.format("%Y-%m").to_string()
}

#[sqlx::test]
async fn a_grain_purchase_registered_before_the_close_enters_the_stock_once_after_it(pool: PgPool) {
    let world = World::new(pool).await;
    let purchase = world.created("/purchases", world.purchase().await).await;
    world.close_last_month().await;

    world.deliver_twice("PurchaseRegistered").await;

    assert_eq!(
        world.stock().await,
        [("purchase".to_string(), last_month(), 6_000_000)]
    );
    let kept = world.get(&format!("/purchases/{purchase}")).await;
    assert!(kept["data"]["stock_movement_id"].is_string(), "{kept}");
}

#[sqlx::test]
async fn an_input_purchase_registered_before_the_close_enters_the_stock_once_after_it(
    pool: PgPool,
) {
    let world = World::new(pool).await;
    let purchase = world
        .created("/input-purchases", world.input_purchase())
        .await;
    world.close_last_month().await;

    world.deliver_twice("InputPurchaseRegistered").await;

    assert_eq!(
        world.stock().await,
        [("input_purchase".to_string(), last_month(), 2_000_000)]
    );
    let kept = world.get(&format!("/input-purchases/{purchase}")).await;
    assert_eq!(kept["data"]["status"], "registered", "{kept}");
}

#[sqlx::test]
async fn a_paid_grain_purchase_enters_the_stock_once_and_keeps_its_payment(pool: PgPool) {
    let world = World::new(pool).await;
    world
        .created(
            "/board-prices",
            json!({ "product_id": world.corn, "effective_at": noon_of(last_month()), "price_per_sack": 10_000 }),
        )
        .await;
    let mut body = world.purchase().await;
    body["spot_price"] = json!({});
    body["installments"] = json!([{ "due_on": today() + Days::new(30), "amount": 1_000_000 }]);
    let purchase = world.created("/purchases", body).await;
    let title: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.titles WHERE origin = 'purchase' AND origin_id = $1",
    )
    .bind(purchase.parse::<Uuid>().unwrap())
    .fetch_one(&world.api.pool)
    .await
    .unwrap();
    world
        .ok(
            "POST",
            "/settlements",
            json!({ "title_id": title, "version": 0, "installment_number": 1, "account_id": world.account, "amount": 400_000, "settled_on": today() }),
        )
        .await;
    world.close_last_month().await;
    let money = async || {
        let mut purchase = world.get(&format!("/purchases/{purchase}")).await["data"].clone();
        purchase
            .as_object_mut()
            .unwrap()
            .remove("stock_movement_id");
        let title = world.get(&format!("/titles/{title}")).await["data"].clone();
        let transactions: Vec<(Uuid, i64, bool)> = sqlx::query_as(
            "SELECT id, amount, deleted_at IS NULL FROM finance.transactions ORDER BY id",
        )
        .fetch_all(&world.api.pool)
        .await
        .unwrap();
        (purchase, title, transactions)
    };
    let before = money().await;
    assert_eq!(before.2.len(), 1);

    world.deliver_twice("PurchaseRegistered").await;

    assert_eq!(money().await, before);
    assert_eq!(
        world.stock().await,
        [("purchase".to_string(), last_month(), 6_000_000)]
    );
}

#[sqlx::test]
async fn a_harvest_closed_in_the_last_minute_of_its_month_records_its_surplus_once_after_it(
    pool: PgPool,
) {
    let world = World::new(pool).await;
    let ticket = world.refused_exit().await;
    let closing = world
        .created("/harvest-closings", world.harvest_closing())
        .await;
    let last_minute = noon_of(last_day()) + Duration::from_secs(11 * 3600 + 59 * 60);
    sqlx::query(
        "UPDATE outbox.events
         SET payload = jsonb_set(payload, '{payload,occurred_at}', to_jsonb($1::text))
         WHERE event_type = 'HarvestClosed'",
    )
    .bind(last_minute.to_rfc3339())
    .execute(&world.api.pool)
    .await
    .unwrap();
    world.close_last_month().await;
    let before = world.stock().await;

    world.deliver_twice("HarvestClosed").await;

    let after = world.stock().await;
    assert_eq!(
        after[before.len()..],
        [("harvest_closing".to_string(), last_month(), 9_000_000)]
    );
    let kept = world.get(&format!("/harvest-closings/{closing}")).await;
    assert_eq!(
        kept["data"]["products"][0]["surplus_status"], "recorded",
        "{kept}"
    );
    world.run_jobs().await;
    assert_eq!(
        world.stock_of(&ticket).await,
        ("rejected".to_string(), json!("period_closed"))
    );
    assert_eq!(
        world.get("/scale-reviews/summary").await["data"]["months_closed"],
        1
    );

    world
        .ok(
            "POST",
            &format!("/period-closes/months/{}/reopen", month_of(last_month())),
            json!({ "reason": "Ticket da sobra técnica." }),
        )
        .await;
    world.run_jobs().await;

    assert_eq!(
        world.stock_of(&ticket).await,
        ("posted".to_string(), Value::Null)
    );
    assert_eq!(world.stock().await.len(), after.len() + 1);
}

#[sqlx::test]
async fn a_grain_purchase_is_refused_under_the_key_of_a_month_being_closed(pool: PgPool) {
    let world = World::new(pool).await;

    world
        .refused_under_the_key(last_month(), "/purchases", world.purchase().await)
        .await;

    assert_eq!(world.queued("PurchaseRegistered").await, 0);
    assert_eq!(world.rows("finance.purchases").await, 0);
}

#[sqlx::test]
async fn an_input_purchase_is_refused_under_the_key_of_a_month_being_closed(pool: PgPool) {
    let world = World::new(pool).await;

    world
        .refused_under_the_key(last_month(), "/input-purchases", world.input_purchase())
        .await;

    assert_eq!(world.queued("InputPurchaseRegistered").await, 0);
    assert_eq!(world.rows("finance.input_purchases").await, 0);
    assert_eq!(world.rows("finance.titles").await, 0);
}

#[sqlx::test]
async fn a_harvest_closing_is_refused_under_the_key_of_the_month_of_its_ticket(pool: PgPool) {
    let world = World::new(pool).await;
    world.refused_exit().await;

    world
        .refused_under_the_key(last_month(), "/harvest-closings", world.harvest_closing())
        .await;

    assert_eq!(world.queued("HarvestClosed").await, 0);
    assert_eq!(world.rows("finance.harvest_closings").await, 0);
}

#[sqlx::test]
async fn a_harvest_closing_is_dated_now_and_no_request_chooses_its_date(pool: PgPool) {
    let world = World::new(pool).await;
    world.refused_exit().await;
    for field in ["closed_at", "closed_on", "occurred_at"] {
        let mut body = world.harvest_closing();
        body[field] = json!(noon_of(last_day()));
        let (status, refused) = world.call("POST", "/harvest-closings", Some(body)).await;
        assert!(status.is_client_error(), "{field} {status} {refused}");
    }
    assert_eq!(world.rows("finance.harvest_closings").await, 0);
    let before = Utc::now();

    world
        .created("/harvest-closings", world.harvest_closing())
        .await;

    let occurred_at: String = sqlx::query_scalar(
        "SELECT payload #>> '{payload,occurred_at}' FROM outbox.events
         WHERE event_type = 'HarvestClosed'",
    )
    .fetch_one(&world.api.pool)
    .await
    .unwrap();
    let occurred_at: DateTime<Utc> = occurred_at.parse().unwrap();
    assert!((before..=Utc::now()).contains(&occurred_at));
}
