use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use shared_kernel::Actor;
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::title_retry_tests::{Http, read, user};

const SACK: i64 = 60_000;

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
        user(Uuid::now_v7(), http.kit.company_id, &[self.permission])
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
    /// taxes withheld, settlements, transactions, and the outbox.
    async fn rows(&self, http: &Http) -> Vec<i64> {
        let mut rows = Vec::new();
        for table in [
            self.table,
            "finance.titles",
            "finance.monthly_withholdings",
            "finance.settlements",
            "finance.transactions",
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
        }
    };
}

/// The same user, now with the read permission too.
fn reader(actor: &Actor, granted: &[&str]) -> Actor {
    user(actor.user_id().unwrap(), actor.company_id(), granted)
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

    assert_eq!(shown["data"], saved["data"]);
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
