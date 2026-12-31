use axum::http::{Method, StatusCode};
use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use shared_kernel::events::{
    BalanceChange, EmployeeSalaryLaunchRequested, Event, EventEnvelope, MovementRegistered,
    PurchaseRejected,
};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, Caller};
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::title_retry_tests::{Http, owner_posts, permissions, read, user};
use crate::enterprise::value_objects::calendar::date_of;
use crate::infra::events::subscribers;

const SACK: i64 = 60_000;

/// The permission of a case only an owner may send.
const OWNER: &str = "owner";

/// The registers an integration key can't call.
const USERS_ONLY: [&str; 2] = ["/partner-contracts", "/shareholder-reference-prices"];

/// A register that can be repeated, with everything it writes.
struct Case {
    uri: &'static str,
    permission: &'static str,
    table: &'static str,
    body: Value,
    /// Another valid body.
    other: Value,
}

impl Case {
    fn clerk(&self, http: &Http) -> Actor {
        self.sender(Uuid::now_v7(), http.kit.company_id)
    }

    fn sender(&self, user_id: Uuid, company_id: Uuid) -> Actor {
        Actor::user(
            None,
            user_id,
            company_id,
            self.permission == OWNER,
            permissions(&[self.permission]),
        )
    }

    async fn post(
        &self,
        http: &Http,
        actor: &Actor,
        key: Option<Uuid>,
        body: &Value,
    ) -> (StatusCode, Value) {
        read(
            http.send(Method::POST, self.uri, actor, key, body.clone())
                .await,
        )
        .await
    }

    async fn saved(&self, http: &Http, actor: &Actor, key: Option<Uuid>) -> Value {
        let (status, answer) = self.post(http, actor, key, &self.body).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        answer
    }

    async fn repeated(&self, http: &Http, actor: &Actor, key: Uuid) -> Value {
        let (status, answer) = self.post(http, actor, Some(key), &self.body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer
    }

    async fn refused(&self, http: &Http, actor: &Actor, key: Uuid, body: &Value) -> String {
        let (status, answer) = self.post(http, actor, Some(key), body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        answer["error"]["code"].as_str().unwrap().to_string()
    }

    /// The rows of every table the register may write, but the keys: its own, titles, months of
    /// taxes withheld, settlements, transactions, brokerages, commissions, contracts'
    /// classification, categories, and the outbox.
    async fn rows(&self, http: &Http) -> Vec<i64> {
        let mut rows = Vec::new();
        for table in [
            self.table,
            "finance.titles",
            "finance.monthly_withholdings",
            "finance.settlements",
            "finance.transactions",
            "finance.brokerages",
            "finance.commissions",
            "finance.contract_quality_items",
            "finance.categories",
            "outbox.events",
        ] {
            let sql = format!("SELECT count(*) FROM {table}");
            rows.push(
                sqlx::query_scalar(AssertSqlSafe(sql))
                    .fetch_one(&http.pool)
                    .await
                    .unwrap(),
            );
        }
        rows
    }

    /// Sends two bodies with one key, both waiting at the claim.
    async fn at_once(
        &self,
        http: &Http,
        first: &Value,
        second: &Value,
    ) -> [(StatusCode, Value); 2] {
        let (actor, key) = (self.clerk(http), Some(Uuid::now_v7()));
        let held = http.hold_claims().await;
        let (first, second, ()) = tokio::join!(
            self.post(http, &actor, key, first),
            self.post(http, &actor, key, second),
            async {
                http.until_waiting(2).await;
                held.rollback().await.unwrap();
            }
        );
        let mut answers = [first, second];
        answers.sort_by_key(|(status, _)| *status);
        answers
    }

    async fn two_equal_requests_at_once_save_one_record(&self, http: &Http) {
        self.saved(http, &self.clerk(http), None).await;
        let before = self.rows(http).await;
        self.saved(http, &self.clerk(http), None).await;
        let once = self.rows(http).await;

        let [replayed, saved] = self.at_once(http, &self.body, &self.body).await;

        assert_eq!(
            (replayed.0, saved.0),
            (StatusCode::OK, StatusCode::CREATED),
            "{} {}",
            replayed.1,
            saved.1
        );
        assert!(saved.1["data"]["id"].is_string());
        assert_eq!(replayed.1["data"]["id"], saved.1["data"]["id"]);
        let added = |after: &[i64], before: &[i64]| -> Vec<i64> {
            after
                .iter()
                .zip(before)
                .map(|(after, before)| after - before)
                .collect()
        };
        assert_eq!(added(&self.rows(http).await, &once), added(&once, &before));
    }

    async fn a_key_with_another_body_is_refused(&self, http: &Http) {
        let (actor, key) = (self.clerk(http), Uuid::now_v7());
        self.saved(http, &actor, Some(key)).await;
        let before = self.rows(http).await;

        let refused = self.refused(http, &actor, key, &self.other).await;

        assert_eq!(refused, "idempotency_key_reused");
        assert_eq!(self.rows(http).await, before);
    }

    async fn a_key_with_another_body_is_refused_in_flight(&self, http: &Http) {
        let [saved, refused] = self.at_once(http, &self.body, &self.other).await;

        assert_eq!(saved.0, StatusCode::CREATED, "{}", saved.1);
        assert_eq!(refused.0, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused.1["error"]["code"], "idempotency_key_reused");
        assert_eq!(http.keys().await, 1);
    }

    async fn a_key_is_not_replayed_without_the_permission(&self, http: &Http) {
        let (actor, key) = (self.clerk(http), Uuid::now_v7());
        self.saved(http, &actor, Some(key)).await;
        let user_id = actor.user_id().unwrap();
        let barred = user(user_id, http.kit.company_id, &["account:read"]);

        let (status, answer) = self.post(http, &barred, Some(key), &self.body).await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert!(answer["data"].is_null());
    }

    async fn a_request_that_rolled_back_leaves_its_key_free(&self, http: &Http) {
        self.saved(http, &self.clerk(http), None).await;
        let (actor, key) = (self.clerk(http), Uuid::now_v7());
        let before = self.rows(http).await;
        sqlx::query("ALTER TABLE outbox.events ADD CONSTRAINT refused CHECK (false) NOT VALID")
            .execute(&http.pool)
            .await
            .unwrap();
        let (failed, answer) = self.post(http, &actor, Some(key), &self.body).await;
        assert!(!failed.is_success(), "{answer}");
        assert_eq!((self.rows(http).await, http.keys().await), (before, 0));
        sqlx::query("ALTER TABLE outbox.events DROP CONSTRAINT refused")
            .execute(&http.pool)
            .await
            .unwrap();

        self.saved(http, &actor, Some(key)).await;

        assert_eq!(http.keys().await, 1);
    }

    async fn without_the_header_equal_requests_are_two_records(&self, http: &Http) {
        let actor = self.clerk(http);

        let first = self.saved(http, &actor, None).await;
        let second = self.saved(http, &actor, None).await;

        assert_ne!(first["data"]["id"], second["data"]["id"]);
        assert_eq!(http.keys().await, 0);
    }

    async fn the_same_key_of_another_user_saves_its_own_record(&self, http: &Http) {
        let key = Uuid::now_v7();

        let first = self.saved(http, &self.clerk(http), Some(key)).await;
        let second = self.saved(http, &self.clerk(http), Some(key)).await;

        assert_ne!(first["data"]["id"], second["data"]["id"]);
        assert_eq!(http.keys().await, 2);
    }

    async fn a_key_is_replayed_after_its_month_closed(&self, http: &Http) {
        let (clerk, key) = (self.clerk(http), Uuid::now_v7());
        let saved = self.saved(http, &clerk, Some(key)).await;
        close_every_month_of_2026(http).await;

        let again = self.repeated(http, &clerk, key).await;

        assert_eq!(again["data"]["id"], saved["data"]["id"]);
        if http.count("SELECT count(*) FROM finance.accounts").await > 0 {
            let (status, answer) = self.post(http, &clerk, None, &self.body).await;
            assert!(status.is_client_error(), "{answer}");
        }
    }

    /// Saves with one key as a user and an integration key of the same id, here and in another
    /// company.
    async fn the_same_key_elsewhere_saves_its_own_record(
        &self,
        http: &Http,
        elsewhere: &Case,
        other: &Http,
    ) {
        let (key, caller) = (Some(Uuid::now_v7()), Uuid::now_v7());
        let company = http.kit.company_id;
        let integration =
            Actor::integration(None, caller, company, permissions(&[self.permission]));

        let first = self.saved(http, &self.sender(caller, company), key).await;
        let third = elsewhere
            .saved(other, &elsewhere.sender(caller, other.kit.company_id), key)
            .await;
        let (status, second) = self.post(http, &integration, key, &self.body).await;

        assert_ne!(first["data"]["id"], third["data"]["id"]);
        if USERS_ONLY.contains(&self.uri) {
            assert!(status.is_client_error(), "{second}");
            assert!(second["data"].is_null());
            assert_eq!(http.keys().await, 2);
        } else {
            assert_eq!(status, StatusCode::CREATED, "{second}");
            assert_ne!(first["data"]["id"], second["data"]["id"]);
            assert_eq!(http.keys().await, 3);
        }
    }
}

async fn close_every_month_of_2026(http: &Http) {
    for sql in [
        "INSERT INTO finance.month_closes (id, company_id, month, closed_by, closed_at, close_cause)
         SELECT gen_random_uuid(), $1, month::date, gen_random_uuid(), now(), 'manual'
         FROM generate_series('2026-01-01'::timestamp, '2026-12-01', '1 month') month",
        "INSERT INTO finance.account_period_closes
           (id, company_id, account_id, month, closed_by, closed_at, system_balance,
            compared_balance, compared_source, matched_lines)
         SELECT gen_random_uuid(), $1, a.id, month::date, gen_random_uuid(), now(), 0, 0,
                'counted', 0
         FROM finance.accounts a,
              generate_series('2026-01-01'::timestamp, '2026-12-01', '1 month') month
         WHERE a.company_id = $1",
    ] {
        sqlx::query(sql)
            .bind(http.kit.company_id)
            .execute(&http.pool)
            .await
            .unwrap();
    }
}

macro_rules! retries {
    ($register:ident: $($behaviour:ident),* $(,)?) => {
        mod $register {
            use super::*;

            $(
                #[sqlx::test(migrations = false)]
                async fn $behaviour(pool: PgPool) {
                    let http = Http::new(&pool).await;
                    super::$register(&http).await.$behaviour(&http).await;
                }
            )*

            #[sqlx::test(migrations = false)]
            async fn the_same_key_elsewhere_saves_its_own_record(pool: PgPool) {
                let (http, other) = (Http::new(&pool).await, Http::new(&pool).await);
                let case = super::$register(&http).await;
                let elsewhere = super::$register(&other).await;
                case.the_same_key_elsewhere_saves_its_own_record(&http, &elsewhere, &other)
                    .await;
            }
        }
    };
    ($register:ident) => {
        retries! {
            $register:
            two_equal_requests_at_once_save_one_record,
            a_key_with_another_body_is_refused,
            a_key_with_another_body_is_refused_in_flight,
            a_key_is_not_replayed_without_the_permission,
            a_request_that_rolled_back_leaves_its_key_free,
            without_the_header_equal_requests_are_two_records,
            the_same_key_of_another_user_saves_its_own_record,
            a_key_is_replayed_after_its_month_closed,
        }
    };
}

/// The same user, now with the read permission too.
fn reader(actor: &Actor, granted: &[&str]) -> Actor {
    user(actor.user_id().unwrap(), actor.company_id(), granted)
}

/// The record of an answer, but `created_at`: the first answer has more digits than the database
/// keeps.
fn record(answer: &Value) -> Value {
    let mut data = answer["data"].clone();
    assert!(data.as_object_mut().unwrap().remove("created_at").is_some());
    data
}

fn uri_of(uri: &str, answer: &Value) -> String {
    format!("{uri}/{}", answer["data"]["id"].as_str().unwrap())
}

async fn owner_calls(http: &Http, method: Method, uri: &str, body: Value) {
    let (status, answer) = read(http.send(method, uri, &http.kit.owner(), None, body).await).await;
    assert!(status.is_success(), "{uri} {status} {answer}");
}

async fn freight(http: &Http) -> Case {
    let body = |rate: i64| {
        json!({
            "carrier_id": http.kit.carrier, "terms": "cif", "company_pays": true,
            "payment": { "method": "fixed", "rate": rate, "due_on": "2026-04-10" }
        })
    };
    Case {
        uri: "/freights",
        permission: "freight:create",
        table: "finance.freights",
        body: body(150_000),
        other: body(160_000),
    }
}

retries!(freight);

#[sqlx::test(migrations = false)]
async fn a_replayed_freight_shows_its_payable_only_to_who_reads(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = freight(&http).await;
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;

    let hidden = case.repeated(&http, &clerk, key).await;
    let reader = reader(&clerk, &["freight:create", "freight:read"]);
    let shown = case.repeated(&http, &reader, key).await;

    assert_eq!(record(&shown), record(&saved));
    assert!(saved["data"]["title_id"].is_string());
    assert_eq!(hidden["data"]["title_id"], Value::Null);
    assert_eq!(hidden["data"]["payment"], saved["data"]["payment"]);
}

#[sqlx::test(migrations = false)]
async fn a_freight_corrected_since_is_shown_only_to_who_reads(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = freight(&http).await;
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;
    let payment = json!({ "method": "fixed", "rate": 170_000, "due_on": "2026-04-10" });
    owner_calls(
        &http,
        Method::PATCH,
        &uri_of(case.uri, &saved),
        json!({ "payment": payment }),
    )
    .await;

    let refused = case.refused(&http, &clerk, key, &case.body).await;
    let reader = reader(&clerk, &["freight:create", "freight:read"]);
    let shown = case.repeated(&http, &reader, key).await;

    assert_eq!(refused, "idempotency_key_reused");
    assert_eq!(shown["data"]["id"], saved["data"]["id"]);
    assert_eq!(shown["data"]["payment"]["value"], 170_000);
    assert_eq!(shown["data"]["title_amount"], 170_000);
}

#[sqlx::test(migrations = false)]
async fn the_key_of_a_freight_removed_since_is_refused(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = freight(&http).await;
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;
    owner_calls(&http, Method::DELETE, &uri_of(case.uri, &saved), json!({})).await;

    let refused = case.refused(&http, &clerk, key, &case.body).await;

    assert_eq!(refused, "idempotency_record_removed");
}

async fn sale_contract(http: &Http, sacks: i64) -> Value {
    owner_posts(
        http,
        &http.kit.owner(),
        "/contracts",
        json!({
            "kind": "sale", "partner_id": http.kit.buyer, "product_id": http.kit.soybean.id,
            "harvest_id": http.kit.harvest.id, "quantity": sacks * SACK,
            "delivery_from": "2026-01-01", "delivery_until": "2026-06-30",
            "pricing": "to_be_fixed", "payment_modality": "on_fixation", "payment_term_days": 10
        }),
    )
    .await["id"]
        .clone()
}

async fn fixation_of(http: &Http, contract_sacks: i64) -> Case {
    let contract = sale_contract(http, contract_sacks).await;
    let body = |price: i64| {
        json!({
            "contract_id": contract, "quantity": 100 * SACK, "price_per_sack": price,
            "fixed_on": "2026-03-12"
        })
    };
    Case {
        uri: "/fixations",
        permission: "fixation:create",
        table: "finance.fixations",
        body: body(13_000),
        other: body(13_100),
    }
}

async fn fixation(http: &Http) -> Case {
    fixation_of(http, 1_000).await
}

/// A delivery of the contract waiting for its price.
async fn delivered(http: &Http, contract: &Value, sacks: i64) -> Uuid {
    let movement_id = Uuid::now_v7();
    deliver(
        http,
        &MovementRegistered {
            origin: None,
            grain_debt_action_id: None,
            price_per_sack: None,
            due_on: None,
            residue_of_ticket_id: None,
            reverses_transfer_purpose: None,
            actor_user_id: None,
            covered_quantity: None,
            movement_id,
            company_id: http.kit.company_id,
            product_id: http.kit.soybean.id,
            category: "grain".to_string(),
            kind: MovementKind::Exit,
            transfer_purpose: None,
            counterparty_id: Some(http.kit.buyer),
            source_ticket_id: None,
            input_purchase_id: None,
            purchase_id: None,
            reverses_id: None,
            occurred_at: "2026-03-10T15:00:00Z".parse().unwrap(),
            changes: vec![BalanceChange {
                company_id: http.kit.company_id,
                product_id: http.kit.soybean.id,
                owner_id: None,
                harvest_id: Some(http.kit.harvest.id),
                delta: -sacks * SACK,
            }],
        },
    )
    .await;
    let sale: Uuid = sqlx::query_scalar("SELECT id FROM finance.sales WHERE movement_id = $1")
        .bind(movement_id)
        .fetch_one(&http.pool)
        .await
        .unwrap();
    owner_calls(
        http,
        Method::PATCH,
        &format!("/sales/{sale}"),
        json!({ "contract_id": contract }),
    )
    .await;
    sale
}

async fn version(http: &Http, sale: Uuid) -> i64 {
    sqlx::query_scalar("SELECT version FROM finance.sales WHERE id = $1")
        .bind(sale)
        .fetch_one(&http.pool)
        .await
        .unwrap()
}

async fn deliver<E: Event>(http: &Http, event: &E) {
    let kit = &http.kit;
    let subscribers = subscribers(
        http.pool.clone(),
        kit.ports.partners.clone(),
        kit.ports.products.clone(),
        kit.ports.harvests.clone(),
        kit.ports.tickets.clone(),
        kit.ports.stock.clone(),
        kit.ports.members.clone(),
        kit.ports.plantings.clone(),
        kit.ports.purchase_requests.clone(),
        kit.storage.clone(),
    );
    subscribers
        .iter()
        .find(|subscriber| subscriber.event_type() == E::TYPE)
        .unwrap()
        .handle(&EventEnvelope::new(&Caller::system(None), event))
        .await
        .unwrap();
}

retries!(fixation);

#[sqlx::test(migrations = false)]
async fn a_replayed_fixation_prices_the_waiting_sales_once(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = fixation(&http).await;
    let sale = delivered(&http, &case.body["contract_id"], 60).await;
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;
    let before = (case.rows(&http).await, version(&http, sale).await);

    let hidden = case.repeated(&http, &clerk, key).await;
    let reader = reader(&clerk, &["fixation:create", "fixation:read"]);
    let shown = case.repeated(&http, &reader, key).await;

    assert_eq!(saved["data"]["used_quantity"], 60 * SACK);
    assert_eq!(saved["data"]["receivable_amount"], 780_000);
    assert_eq!(record(&shown), record(&saved));
    assert_eq!(hidden["data"]["id"], saved["data"]["id"]);
    assert_eq!(hidden["data"]["used_quantity"], 0);
    assert_eq!(hidden["data"]["receivable_id"], Value::Null);
    assert_eq!((case.rows(&http).await, version(&http, sale).await), before);
}

#[sqlx::test(migrations = false)]
async fn two_equal_fixations_at_once_price_the_waiting_sales_once(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = fixation(&http).await;
    delivered(&http, &case.body["contract_id"], 60).await;

    let [replayed, saved] = case.at_once(&http, &case.body, &case.body).await;

    assert_eq!(
        (replayed.0, saved.0),
        (StatusCode::OK, StatusCode::CREATED),
        "{} {}",
        replayed.1,
        saved.1
    );
    assert_eq!(replayed.1["data"]["id"], saved.1["data"]["id"]);
    assert_eq!(saved.1["data"]["used_quantity"], 60 * SACK);
    assert_eq!(
        http.count("SELECT count(*) FROM finance.fixations").await,
        1
    );
    assert_eq!(
        http.count("SELECT sum(amount)::bigint FROM finance.installments")
            .await,
        780_000
    );
}

#[sqlx::test(migrations = false)]
async fn a_fixation_that_filled_its_contract_is_replayed_after_the_contract_closed(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = fixation_of(&http, 100).await;
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;
    let contract = case.body["contract_id"].as_str().unwrap();
    owner_calls(
        &http,
        Method::POST,
        &format!("/contracts/{contract}/close"),
        json!({}),
    )
    .await;

    let again = case.repeated(&http, &clerk, key).await;

    assert_eq!(again["data"]["id"], saved["data"]["id"]);
}

#[sqlx::test(migrations = false)]
async fn the_key_of_a_fixation_removed_since_is_refused(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = fixation(&http).await;
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;
    owner_calls(
        &http,
        Method::DELETE,
        &uri_of(case.uri, &saved),
        json!({ "reason": "Lançada em duplicidade." }),
    )
    .await;

    let refused = case.refused(&http, &clerk, key, &case.body).await;

    assert_eq!(refused, "idempotency_record_removed");
}

async fn cash(http: &Http) -> Value {
    owner_posts(
        http,
        &http.kit.owner(),
        "/accounts",
        json!({ "name": "Caixa", "kind": "cash", "opening_balance": 5_000_000, "opening_on": "2026-01-01" }),
    )
    .await["id"]
        .clone()
}

async fn input_purchase(http: &Http) -> Case {
    let account = cash(http).await;
    let body = |cost: i64| {
        json!({
            "supplier_id": http.kit.supplier, "invoice_number": "4521",
            "purchased_on": "2026-03-10", "category_id": http.kit.expense().id(),
            "items": [{ "product_id": http.kit.diesel.id, "quantity": 2_000_000, "cost": cost }],
            "paid_from": { "account_id": account, "settled_on": "2026-03-10" }
        })
    };
    Case {
        uri: "/input-purchases",
        permission: "input_purchase:create",
        table: "finance.input_purchases",
        body: body(1_200_000),
        other: body(1_300_000),
    }
}

retries!(input_purchase);

#[sqlx::test(migrations = false)]
async fn a_replayed_input_purchase_pays_and_stocks_once(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = input_purchase(&http).await;
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;

    let hidden = case.repeated(&http, &clerk, key).await;
    let reader = reader(&clerk, &["input_purchase:create", "input_purchase:read"]);
    let shown = case.repeated(&http, &reader, key).await;

    assert_eq!(saved["data"]["title_status"], "settled");
    assert_eq!(record(&shown), record(&saved));
    assert_eq!(hidden["data"]["title_status"], Value::Null);
    assert_eq!(hidden["data"]["items"], saved["data"]["items"]);
    assert_eq!(
        http.count("SELECT count(*) FROM finance.settlements").await,
        1
    );
    assert_eq!(
        http.count("SELECT sum(amount)::bigint FROM finance.transactions")
            .await,
        1_200_000
    );
    assert_eq!(
        http.count(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'InputPurchaseRegistered'"
        )
        .await,
        1
    );
}

#[sqlx::test(migrations = false)]
async fn a_replay_says_that_the_goods_are_to_come_and_another_answer_is_another_body(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = input_purchase(&http).await;
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    case.saved(&http, &clerk, Some(key)).await;
    sqlx::query("UPDATE finance.input_purchases SET awaits_delivery = true")
        .execute(&pool)
        .await
        .unwrap();
    let mut other = case.body.clone();
    other["awaits_delivery"] = json!(true);

    let again = case.repeated(&http, &clerk, key).await;
    let refused = case.refused(&http, &clerk, key, &other).await;

    assert_eq!(again["data"]["awaits_delivery"], true);
    assert_eq!(refused, "idempotency_key_reused");
}

#[sqlx::test(migrations = false)]
async fn the_carrier_freight_of_an_input_purchase_is_saved_with_it_and_stays(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = input_purchase(&http).await;
    let clerk = reader(
        &case.clerk(&http),
        &["input_purchase:create", "freight:create", "freight:delete"],
    );
    let mut body = case.body.clone();
    body["freight"] = json!({
        "value": 100_000, "carrier_id": http.kit.carrier, "due_on": "2026-04-10"
    });

    let (status, saved) = case.post(&http, &clerk, None, &body).await;

    assert_eq!(status, StatusCode::CREATED, "{saved}");
    let data = &saved["data"];
    assert_eq!(data["total"], 1_200_000);
    assert_eq!(data["freight_value"], 100_000);
    assert_eq!(data["items"][0]["stock_cost"], 1_300_000);
    let freight = format!("/freights/{}", data["freight_id"].as_str().unwrap());
    let (status, refused) = read(
        http.send(Method::DELETE, &freight, &clerk, None, Value::Null)
            .await,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "freight_of_input_purchase");
}

#[sqlx::test(migrations = false)]
async fn the_key_of_an_input_purchase_undone_since_is_refused(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = input_purchase(&http).await;
    for status in ["canceled", "reverted"] {
        let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
        case.saved(&http, &clerk, Some(key)).await;
        sqlx::query("UPDATE finance.input_purchases SET status = $1")
            .bind(status)
            .execute(&pool)
            .await
            .unwrap();

        let refused = case.refused(&http, &clerk, key, &case.body).await;

        assert_eq!(refused, "idempotency_record_removed", "{status}");
    }
}

fn payment_case(http: &Http, employee: Uuid, kind: &str, paid: Value) -> Case {
    let body = |amount: i64| {
        json!({
            "employee_id": employee, "kind": kind, "reference_month": "2026-09",
            "amount": amount, "category_id": http.kit.expense().id(), "paid_from": paid,
            "confirm_smaller_salary": true
        })
    };
    Case {
        uri: "/employee-payments",
        permission: "employee_payment:create",
        table: "finance.employee_payments",
        body: body(250_000),
        other: body(260_000),
    }
}

async fn employee_payment(http: &Http) -> Case {
    let account = cash(http).await;
    payment_case(
        http,
        http.kit.employee("José"),
        "salary",
        json!({ "account_id": account, "settled_on": "2026-10-05" }),
    )
}

/// The automatic launch of September, delivered as `staff` sends it.
async fn launched(http: &Http, employee: Uuid) -> Uuid {
    let launch_id = Uuid::now_v7();
    deliver(
        http,
        &EmployeeSalaryLaunchRequested {
            company_id: http.kit.company_id,
            launch_id,
            partner_id: employee,
            reference_month: "2026-09-01".parse().unwrap(),
            amount: 250_000,
            due_on: "2026-10-07".parse().unwrap(),
            category_id: http.kit.expense().id(),
        },
    )
    .await;
    sqlx::query_scalar("SELECT id FROM finance.employee_payments WHERE origin_id = $1")
        .bind(launch_id)
        .fetch_one(&http.pool)
        .await
        .unwrap()
}

const PAYMENT_READER: &[&str] = &["employee_payment:create", "employee_payment:read"];

retries!(employee_payment);

#[sqlx::test(migrations = false)]
async fn a_replayed_salary_cancels_the_automatic_one_once(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = employee_payment(&http).await;
    let employee = case.body["employee_id"].as_str().unwrap().parse().unwrap();
    let launch = launched(&http, employee).await;
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let reader = reader(&clerk, PAYMENT_READER);
    let saved = case.saved(&http, &reader, Some(key)).await;
    let before = case.rows(&http).await;

    let shown = case.repeated(&http, &reader, key).await;

    assert_eq!(saved["salary_duplicate"]["outcome"], "canceled");
    assert_eq!(
        saved["salary_duplicate"]["canceled_payment_ids"],
        json!([launch])
    );
    assert_eq!(record(&shown), record(&saved));
    assert_eq!(shown["salary_duplicate"], Value::Null);
    assert_eq!(case.rows(&http).await, before);
    assert_eq!(
        http.count(
            "SELECT count(*) FROM outbox.events
             WHERE event_type = 'ScheduledSalaryReplacedByManual'"
        )
        .await,
        1
    );
}

#[sqlx::test(migrations = false)]
async fn two_equal_salaries_at_once_cancel_the_automatic_one_once(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = employee_payment(&http).await;
    let employee = case.body["employee_id"].as_str().unwrap().parse().unwrap();
    launched(&http, employee).await;

    let [replayed, saved] = case.at_once(&http, &case.body, &case.body).await;

    assert_eq!(
        (replayed.0, saved.0),
        (StatusCode::OK, StatusCode::CREATED),
        "{} {}",
        replayed.1,
        saved.1
    );
    assert_eq!(replayed.1["data"]["id"], saved.1["data"]["id"]);
    assert_eq!(saved.1["salary_duplicate"]["outcome"], "canceled");
    assert_eq!(
        http.count("SELECT count(*) FROM finance.employee_payments")
            .await,
        2
    );
    assert_eq!(
        http.count(
            "SELECT count(*) FROM outbox.events
             WHERE event_type = 'ScheduledSalaryReplacedByManual'"
        )
        .await,
        1
    );
}

#[sqlx::test(migrations = false)]
async fn a_replayed_salary_warns_of_a_paid_automatic_one_only_who_reads(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = employee_payment(&http).await;
    let employee = case.body["employee_id"].as_str().unwrap().parse().unwrap();
    let launch = launched(&http, employee).await;
    let title: Uuid = sqlx::query_scalar("SELECT id FROM finance.titles WHERE origin_id = $1")
        .bind(launch)
        .fetch_one(&pool)
        .await
        .unwrap();
    owner_calls(
        &http,
        Method::POST,
        "/settlements",
        json!({
            "title_id": title, "installment_number": 1,
            "account_id": case.body["paid_from"]["account_id"], "amount": 250_000,
            "settled_on": "2026-10-07"
        }),
    )
    .await;
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;

    let hidden = case.repeated(&http, &clerk, key).await;
    let shown = case
        .repeated(&http, &reader(&clerk, PAYMENT_READER), key)
        .await;

    assert_eq!(saved["salary_duplicate"]["outcome"], "warning");
    assert_eq!(shown["salary_duplicate"], saved["salary_duplicate"]);
    assert_eq!(record(&shown), record(&saved));
    assert_eq!(hidden["salary_duplicate"], Value::Null);
    assert_eq!(hidden["data"]["title_id"], Value::Null);
    assert_eq!(hidden["data"]["title_status"], Value::Null);
    assert_eq!(hidden["data"]["open_amount"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn the_key_of_a_payment_canceled_since_is_refused(pool: PgPool) {
    let http = Http::new(&pool).await;
    let mut case = payment_case(&http, http.kit.employee("José"), "bonus", Value::Null);
    case.body["due_on"] = json!("2026-10-05");
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;
    owner_calls(
        &http,
        Method::POST,
        &format!("{}/cancel", uri_of(case.uri, &saved)),
        json!({}),
    )
    .await;

    let refused = case.refused(&http, &clerk, key, &case.body).await;

    assert_eq!(refused, "idempotency_record_removed");
}

async fn purchase(http: &Http) -> Case {
    let kit = &http.kit;
    kit.stock.set(
        kit.company_id,
        kit.soybean.id,
        Some(kit.producer),
        Some(kit.harvest.id),
        1_000 * SACK,
    );
    let owner = kit.owner();
    owner_posts(
        http,
        &owner,
        "/board-prices",
        json!({ "product_id": kit.soybean.id, "effective_at": "2026-03-10T08:00:00-03:00", "price_per_sack": 12_000 }),
    )
    .await;
    let tax = owner_posts(
        http,
        &owner,
        "/withholding-taxes",
        json!({ "name": "Funrural", "rate": "1.63", "payee_id": kit.government, "due_day": 20, "withheld_by_default": true, "active": true }),
    )
    .await["id"]
        .clone();
    let body = |sacks: i64| {
        json!({
            "producer_id": kit.producer, "product_id": kit.soybean.id,
            "harvest_id": kit.harvest.id, "quantity": sacks * SACK,
            "purchased_on": "2026-03-10", "spot_price": {}, "producer_note": "with_note",
            "withholding_tax_ids": [tax]
        })
    };
    Case {
        uri: "/purchases",
        permission: "purchase:create",
        table: "finance.purchases",
        body: body(100),
        other: body(110),
    }
}

const PURCHASE_READER: &[&str] = &["purchase:create", "purchase:read"];

retries!(purchase);

#[sqlx::test(migrations = false)]
async fn a_replayed_purchase_moves_the_grain_and_withholds_once(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = purchase(&http).await;
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;
    sqlx::query(
        "UPDATE finance.purchases
         SET stock_movement_id = gen_random_uuid(), competence = '2026-04-01',
             competence_source = 'document', version = version + 2",
    )
    .execute(&pool)
    .await
    .unwrap();

    let hidden = case.repeated(&http, &clerk, key).await;
    let shown = case
        .repeated(&http, &reader(&clerk, PURCHASE_READER), key)
        .await;

    assert_eq!(saved["data"]["gross_value"], 1_200_000);
    assert_eq!(saved["data"]["withheld_value"], 19_560);
    assert_eq!(saved["data"]["title_amount"], 1_180_440);
    let mut expected = record(&saved);
    for (field, value) in expected.as_object_mut().unwrap() {
        if field.starts_with("title_") {
            *value = Value::Null;
        }
    }
    expected["title_offset_only"] = json!(false);
    expected["title_encontro_amount"] = json!(0);
    assert_eq!(record(&hidden), expected);
    assert!(shown["data"]["stock_movement_id"].is_string());
    assert_eq!(shown["data"]["competence"], "2026-04-01");
    assert_eq!(shown["data"]["title_id"], saved["data"]["title_id"]);
    assert_eq!(
        http.count("SELECT count(*) FROM outbox.events WHERE event_type = 'PurchaseRegistered'")
            .await,
        1
    );
    assert_eq!(
        http.count(
            "SELECT sum(i.amount)::bigint FROM finance.installments i
             JOIN finance.titles t ON t.id = i.title_id WHERE t.origin = 'monthly_withholding'"
        )
        .await,
        19_560
    );
}

#[sqlx::test(migrations = false)]
async fn a_replayed_purchase_keeps_the_moment_saved_first(pool: PgPool) {
    let http = Http::new(&pool).await;
    let mut case = purchase(&http).await;
    let now = shared_kernel::now();
    case.body["purchased_on"] = json!(date_of(now));
    case.body["purchased_at"] = json!(now + Duration::minutes(2));
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;

    let hidden = case.repeated(&http, &clerk, key).await;
    let shown = case
        .repeated(&http, &reader(&clerk, PURCHASE_READER), key)
        .await;
    let mut other = case.body.clone();
    other["purchased_at"] = json!(now + Duration::minutes(1));
    let refused = case.refused(&http, &clerk, key, &other).await;

    let moment: DateTime<Utc> = saved["data"]["purchased_at"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(moment >= now && moment < now + Duration::minutes(1));
    for again in [&hidden, &shown] {
        assert_eq!(again["data"]["purchased_at"], saved["data"]["purchased_at"]);
        assert_eq!(again["data"]["gross_value"], saved["data"]["gross_value"]);
    }
    assert_eq!(refused, "idempotency_key_reused");
    assert_eq!(
        http.count("SELECT count(*) FROM finance.purchases").await,
        1
    );
}

#[sqlx::test(migrations = false)]
async fn a_replay_answers_the_saved_purchase_with_no_balance_left(pool: PgPool) {
    let http = Http::new(&pool).await;
    let mut case = purchase(&http).await;
    case.body["quantity"] = json!(1_000 * SACK);
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    case.saved(&http, &clerk, Some(key)).await;

    let another = case
        .refused(&http, &clerk, Uuid::now_v7(), &case.body)
        .await;
    case.repeated(&http, &clerk, key).await;

    assert_eq!(another, "purchase_above_balance");
    assert_eq!(
        http.count("SELECT count(*) FROM finance.purchases").await,
        1
    );
}

#[sqlx::test(migrations = false)]
async fn a_purchase_whose_price_or_taxes_changed_since_is_shown_only_to_who_reads(pool: PgPool) {
    let http = Http::new(&pool).await;
    let taxed = purchase(&http).await;
    let mut unpriced = Case {
        body: taxed.body.clone(),
        other: taxed.other.clone(),
        ..taxed
    };
    unpriced.body.as_object_mut().unwrap().remove("spot_price");
    for (case, change) in [
        (
            &taxed,
            json!({ "withholding_tax_ids": [], "withholding_reason": "Produtor isento por liminar" }),
        ),
        (&unpriced, json!({ "spot_price": {} })),
    ] {
        let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
        let saved = case.saved(&http, &clerk, Some(key)).await;
        owner_calls(&http, Method::PATCH, &uri_of(case.uri, &saved), change).await;

        let refused = case.refused(&http, &clerk, key, &case.body).await;
        let shown = case
            .repeated(&http, &reader(&clerk, PURCHASE_READER), key)
            .await;

        assert_eq!(refused, "idempotency_key_reused");
        assert_eq!(shown["data"]["id"], saved["data"]["id"]);
        assert_ne!(shown["data"]["net_value"], saved["data"]["net_value"]);
    }
}

#[sqlx::test(migrations = false)]
async fn a_purchase_whose_note_answer_changed_since_is_shown_only_to_who_reads(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = purchase(&http).await;
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;
    owner_calls(
        &http,
        Method::PATCH,
        &uri_of(case.uri, &saved),
        json!({ "producer_note": "note_to_come" }),
    )
    .await;

    let refused = case.refused(&http, &clerk, key, &case.body).await;
    let shown = case
        .repeated(&http, &reader(&clerk, PURCHASE_READER), key)
        .await;

    assert_eq!(refused, "idempotency_key_reused");
    assert_eq!(shown["data"]["producer_note"], "note_to_come");
    assert_eq!(shown["data"]["net_value"], saved["data"]["net_value"]);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_with_the_default_taxes_is_shown_to_who_creates_until_they_change(pool: PgPool) {
    let http = Http::new(&pool).await;
    let mut case = purchase(&http).await;
    let body = case.body.as_object_mut().unwrap();
    body.remove("withholding_tax_ids").unwrap();
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;

    let again = case.repeated(&http, &clerk, key).await;
    sqlx::query("UPDATE finance.withholding_taxes SET withheld_by_default = false")
        .execute(&pool)
        .await
        .unwrap();
    let refused = case.refused(&http, &clerk, key, &case.body).await;
    let shown = case
        .repeated(&http, &reader(&clerk, PURCHASE_READER), key)
        .await;

    assert_eq!(saved["data"]["withheld_value"], 19_560);
    assert_eq!(again["data"]["id"], saved["data"]["id"]);
    assert_eq!(again["data"]["withheld_value"], 19_560);
    assert_eq!(refused, "idempotency_key_reused");
    assert_eq!(shown["data"]["id"], saved["data"]["id"]);
}

#[sqlx::test(migrations = false)]
async fn the_key_of_a_purchase_undone_since_is_refused(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = purchase(&http).await;
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;
    deliver(
        &http,
        &PurchaseRejected {
            purchase_id: saved["data"]["id"].as_str().unwrap().parse().unwrap(),
            company_id: http.kit.company_id,
            code: "invalid".to_string(),
        },
    )
    .await;

    let refused = case.refused(&http, &clerk, key, &case.body).await;

    assert_eq!(refused, "idempotency_record_removed");
}

/// A sale contract with a broker whose commission is owed at once, so it comes with a payable.
async fn contract(http: &Http) -> Case {
    let body = |sacks: i64| {
        json!({
            "kind": "sale", "partner_id": http.kit.buyer, "product_id": http.kit.soybean.id,
            "harvest_id": http.kit.harvest.id, "quantity": sacks * SACK,
            "delivery_from": "2026-01-01", "delivery_until": "2026-06-30",
            "pricing": "fixed", "price_per_sack": 13_000, "payment_modality": "term",
            "payment_term_days": 30,
            "quality_items": [{
                "name": "Umidade",
                "limit": {
                    "kind": "maximum", "value": "13", "unit": "percent", "allowed": null,
                    "text": null
                }
            }],
            "brokerage": {
                "broker_id": http.kit.broker, "rate": { "kind": "fixed", "value": 50_000 },
                "due_on": "2026-06-30"
            }
        })
    };
    Case {
        uri: "/contracts",
        permission: "contract:create",
        table: "finance.contracts",
        body: body(1_000),
        other: body(1_100),
    }
}

async fn with_shareholder(http: &Http) {
    owner_calls(
        http,
        Method::PATCH,
        "/finance/settings",
        json!({ "shareholder_ids": [http.kit.producer] }),
    )
    .await;
}

async fn partner_contract(http: &Http) -> Case {
    with_shareholder(http).await;
    let body = |price: i64| {
        json!({
            "seller_id": http.kit.producer, "buyer_id": http.kit.buyer,
            "product_id": http.kit.soybean.id, "harvest_id": http.kit.harvest.id,
            "quantity": 1_000 * SACK, "price_per_sack": price,
            "delivery_from": "2026-03-01", "delivery_until": "2026-05-31"
        })
    };
    Case {
        uri: "/partner-contracts",
        permission: "partner_contract:create",
        table: "finance.partner_contracts",
        body: body(13_000),
        other: body(13_100),
    }
}

async fn service_contract(http: &Http) -> Case {
    let body = |price: i64| {
        json!({
            "partner_id": http.kit.producer, "product_id": http.kit.soybean.id,
            "harvest_id": http.kit.harvest.id, "estimated_quantity": 1_000 * SACK,
            "payment_modality": "term", "payment_term_days": 30,
            "delivery_from": "2026-11-01", "delivery_until": "2026-11-30",
            "lines": [{ "service_type": "cleaning", "pricing": "per_sack", "price": price }]
        })
    };
    Case {
        uri: "/service-contracts",
        permission: "service_contract:create",
        table: "finance.service_contracts",
        body: body(150),
        other: body(160),
    }
}

async fn reference_price(http: &Http) -> Case {
    with_shareholder(http).await;
    let body = |price: i64| {
        json!({
            "partner_id": http.kit.producer, "product_id": http.kit.soybean.id,
            "price_per_sack": price
        })
    };
    Case {
        uri: "/shareholder-reference-prices",
        permission: OWNER,
        table: "finance.shareholder_reference_prices",
        body: body(6_000),
        other: body(6_100),
    }
}

retries!(contract);
retries!(partner_contract);
retries!(service_contract);
retries!(reference_price);

/// The contracts, each with its read permission and the body that corrects it.
async fn contracts(http: &Http) -> [(Case, &'static str, Value); 3] {
    [
        (
            contract(http).await,
            "contract:read",
            json!({ "notes": "Entrega no porto" }),
        ),
        (
            partner_contract(http).await,
            "partner_contract:read",
            json!({ "version": 0, "notes": "Entrega no porto" }),
        ),
        (
            service_contract(http).await,
            "service_contract:read",
            json!({ "version": 0, "notes": "Entrega no porto" }),
        ),
    ]
}

#[sqlx::test(migrations = false)]
async fn a_replayed_contract_is_shown_as_registered_with_or_without_the_read_permission(
    pool: PgPool,
) {
    let http = Http::new(&pool).await;
    for (case, read, _) in contracts(&http).await {
        let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
        let saved = case.saved(&http, &clerk, Some(key)).await;

        let hidden = case.repeated(&http, &clerk, key).await;
        let reader = reader(&clerk, &[case.permission, read]);
        let shown = case.repeated(&http, &reader, key).await;

        assert!(saved["data"]["number"].is_string());
        assert_eq!(record(&hidden), record(&saved), "{}", case.uri);
        assert_eq!(record(&shown), record(&saved), "{}", case.uri);
    }
}

#[sqlx::test(migrations = false)]
async fn a_contract_corrected_since_is_shown_only_to_who_reads(pool: PgPool) {
    let http = Http::new(&pool).await;
    for (case, read, change) in contracts(&http).await {
        let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
        let saved = case.saved(&http, &clerk, Some(key)).await;
        owner_calls(&http, Method::PATCH, &uri_of(case.uri, &saved), change).await;

        let refused = case.refused(&http, &clerk, key, &case.body).await;
        let reader = reader(&clerk, &[case.permission, read]);
        let shown = case.repeated(&http, &reader, key).await;

        assert_eq!(refused, "idempotency_key_reused", "{}", case.uri);
        assert_eq!(shown["data"]["id"], saved["data"]["id"]);
        assert_eq!(shown["data"]["notes"], "Entrega no porto");
    }
}

#[sqlx::test(migrations = false)]
async fn the_key_of_a_contract_removed_since_is_refused(pool: PgPool) {
    let http = Http::new(&pool).await;
    for (case, _, _) in contracts(&http).await {
        let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
        let saved = case.saved(&http, &clerk, Some(key)).await;
        let uri = format!("{}?version=0", uri_of(case.uri, &saved));
        let reason = json!({ "reason": "Digitado duas vezes" });
        owner_calls(&http, Method::DELETE, &uri, reason).await;

        let refused = case.refused(&http, &clerk, key, &case.body).await;

        assert_eq!(refused, "idempotency_record_removed", "{}", case.uri);
    }
}

#[sqlx::test(migrations = false)]
async fn a_contract_delivered_since_is_shown_only_to_who_reads(pool: PgPool) {
    let http = Http::new(&pool).await;
    let mut case = contract(&http).await;
    case.body.as_object_mut().unwrap().remove("brokerage");
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;
    delivered(&http, &saved["data"]["id"], 60).await;

    let refused = case.refused(&http, &clerk, key, &case.body).await;
    let reader = reader(&clerk, &["contract:create", "contract:read"]);
    let shown = case.repeated(&http, &reader, key).await;

    assert_eq!(refused, "idempotency_key_reused");
    assert_eq!(shown["data"]["delivered"], 60 * SACK);
}

#[sqlx::test(migrations = false)]
async fn a_barter_contract_is_replayed_only_to_who_reads(pool: PgPool) {
    let http = Http::new(&pool).await;
    let purchase = owner_posts(
        &http,
        &http.kit.owner(),
        "/input-purchases",
        json!({
            "supplier_id": http.kit.buyer, "purchased_on": "2026-03-10",
            "category_id": http.kit.expense().id(),
            "items": [{ "product_id": http.kit.diesel.id, "quantity": 2_000_000, "cost": 1_300_000 }],
            "installments": [{ "due_on": "2026-05-10", "amount": 1_300_000 }]
        }),
    )
    .await;
    let mut case = contract(&http).await;
    case.body["barter"] = json!({ "input_purchase_ids": [purchase["id"]] });
    let (clerk, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;

    let refused = case.refused(&http, &clerk, key, &case.body).await;
    let reader = reader(&clerk, &["contract:create", "contract:read"]);
    let shown = case.repeated(&http, &reader, key).await;

    assert_eq!(refused, "idempotency_key_reused");
    assert_eq!(record(&shown), record(&saved));
}

#[sqlx::test(migrations = false)]
async fn a_replayed_contract_owes_its_broker_once(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = contract(&http).await;
    let granted = &["contract:create", "commission:read"];
    let (clerk, key) = (reader(&case.clerk(&http), granted), Uuid::now_v7());
    let saved = case.saved(&http, &clerk, Some(key)).await;

    let again = case.repeated(&http, &clerk, key).await;

    let title = &saved["data"]["brokerage"]["title_id"];
    assert!(title.is_string());
    assert_eq!(again["data"]["brokerage"], saved["data"]["brokerage"]);
    for sql in [
        "SELECT count(*) FROM finance.titles",
        "SELECT count(*) FROM finance.brokerages",
        "SELECT count(*) FROM finance.commissions",
        "SELECT count(*) FROM finance.contract_quality_items",
    ] {
        assert_eq!(http.count(sql).await, 1, "{sql}");
    }
}

/// Without a typed number, two keys at once wait together, read the same last number, and the
/// second one tries again with the next.
#[sqlx::test(migrations = false)]
async fn two_keys_at_once_save_two_contracts_with_the_next_numbers(pool: PgPool) {
    let http = Http::new(&pool).await;
    for (case, _, _) in contracts(&http).await {
        let clerk = case.clerk(&http);
        let before = http.keys().await;
        let held = http.hold_claims().await;
        let (first, second, ()) = tokio::join!(
            case.post(&http, &clerk, Some(Uuid::now_v7()), &case.body),
            case.post(&http, &clerk, Some(Uuid::now_v7()), &case.body),
            async {
                http.until_waiting(2).await;
                held.rollback().await.unwrap();
            }
        );

        let mut numbers = [first, second].map(|(status, answer)| {
            assert_eq!(status, StatusCode::CREATED, "{} {answer}", case.uri);
            answer["data"]["number"].as_str().unwrap()[..3].to_string()
        });
        numbers.sort();
        assert_eq!(numbers, ["001", "002"], "{}", case.uri);
        assert_eq!(http.keys().await, before + 2);
    }
}

#[sqlx::test(migrations = false)]
async fn a_typed_number_is_replayed_and_not_refused_as_in_use(pool: PgPool) {
    let http = Http::new(&pool).await;
    for (mut case, _, _) in contracts(&http).await {
        case.body["number"] = json!("CT-7781");
        let (clerk, key) = (case.clerk(&http), Uuid::now_v7());

        let [replayed, saved] = case.at_once(&http, &case.body, &case.body).await;
        let again = case.post(&http, &clerk, Some(key), &case.body).await;

        assert_eq!(
            (replayed.0, saved.0),
            (StatusCode::OK, StatusCode::CREATED),
            "{} {}",
            replayed.1,
            saved.1
        );
        assert_eq!(replayed.1["data"]["number"], "CT-7781");
        assert_eq!(again.0, StatusCode::CONFLICT, "{}", again.1);
    }
}

#[sqlx::test(migrations = false)]
async fn two_equal_first_service_contracts_at_once_create_the_categories_once(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = service_contract(&http).await;

    let [replayed, saved] = case.at_once(&http, &case.body, &case.body).await;

    assert_eq!((replayed.0, saved.0), (StatusCode::OK, StatusCode::CREATED));
    assert_eq!(
        http.count(
            "SELECT count(*) FROM finance.categories
             WHERE name IN ('Receita de limpeza', 'Receita de secagem')"
        )
        .await,
        2
    );
}

#[sqlx::test(migrations = false)]
async fn a_replayed_price_is_the_one_saved_even_after_a_newer_one(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = reference_price(&http).await;
    let (owner, key) = (case.clerk(&http), Uuid::now_v7());
    let saved = case.saved(&http, &owner, Some(key)).await;
    case.post(&http, &owner, None, &case.other).await;

    let again = case.repeated(&http, &owner, key).await;

    assert_eq!(again["data"]["id"], saved["data"]["id"]);
    assert_eq!(again["data"]["price_per_sack"], 6_000);
    assert_eq!(
        http.count("SELECT count(*) FROM finance.shareholder_reference_prices")
            .await,
        2
    );
}

fn title(http: &Http) -> Case {
    let mut other = http.body();
    other["installments"][0]["amount"] = json!(20_001);
    Case {
        uri: "/titles",
        permission: "title:create",
        table: "finance.titles",
        body: http.body(),
        other,
    }
}

/// The same register, now as the expense of a purchase request that was bought.
fn expense_of_a_request(http: &Http, mut case: Case) -> Case {
    let request = http.kit.purchase_request("012/2026", "bought");
    case.body["purchase_request_id"] = json!(request);
    case.other["purchase_request_id"] = json!(request);
    case
}

async fn assert_a_request_gets_one_expense(http: &Http, case: Case) {
    let (clerk, key) = (case.clerk(http), Uuid::now_v7());
    let saved = case.saved(http, &clerk, Some(key)).await;
    let once = case.rows(http).await;

    let repeated = case.repeated(http, &clerk, key).await;
    let another_key = case.refused(http, &clerk, Uuid::now_v7(), &case.body).await;
    let another_body = case.refused(http, &clerk, key, &case.other).await;

    assert_eq!(repeated["data"]["id"], saved["data"]["id"]);
    assert_eq!(another_key, "purchase_request_has_expense");
    assert_eq!(another_body, "idempotency_key_reused");
    assert_eq!(case.rows(http).await, once);
    assert_eq!(
        http.count(
            "SELECT count(*) FROM outbox.events
             WHERE event_type = 'PurchaseRequestExpenseChanged'"
        )
        .await,
        1
    );
}

async fn assert_two_at_once_are_one_expense(http: &Http, case: Case) {
    let [replayed, saved] = case.at_once(http, &case.body, &case.body).await;

    assert_eq!(
        (replayed.0, saved.0),
        (StatusCode::OK, StatusCode::CREATED),
        "{} {}",
        replayed.1,
        saved.1
    );
    assert_eq!(replayed.1["data"]["id"], saved.1["data"]["id"]);
}

#[sqlx::test(migrations = false)]
async fn a_repeated_title_is_the_one_expense_of_its_purchase_request(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = expense_of_a_request(&http, title(&http));
    assert_a_request_gets_one_expense(&http, case).await;
}

#[sqlx::test(migrations = false)]
async fn a_repeated_input_purchase_is_the_one_expense_of_its_purchase_request(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = expense_of_a_request(&http, input_purchase(&http).await);
    assert_a_request_gets_one_expense(&http, case).await;
}

#[sqlx::test(migrations = false)]
async fn two_equal_expenses_of_a_purchase_request_at_once_are_one(pool: PgPool) {
    let http = Http::new(&pool).await;
    let titled = expense_of_a_request(&http, title(&http));
    assert_two_at_once_are_one_expense(&http, titled).await;
    let bought = expense_of_a_request(&http, input_purchase(&http).await);
    assert_two_at_once_are_one_expense(&http, bought).await;
}
