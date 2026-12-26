use std::time::Duration;

use shared_kernel::storage::MediaType;
use sqlx::{Postgres, Transaction};

use super::quote_files::{PDF, files_uri};
use super::*;

const VERSION: i64 = 20261230120000;

const WRITTEN: [&str; 3] = [
    "SELECT count(*) FROM procurement.purchase_requests",
    "SELECT count(*) FROM procurement.quotes",
    "SELECT count(*) FROM outbox.events",
];

/// A register and what it writes: requests, quotes, and events.
struct Case {
    uri: String,
    body: Value,
    writes: [i64; 3],
}

fn with(mut body: Value, field: &str, value: Value) -> Value {
    body[field] = value;
    body
}

impl Api {
    fn request_case(&self) -> Case {
        Case {
            uri: "/purchase-requests".to_string(),
            body: json!({
                "item": "Cimento CP-II 50 kg",
                "quantity": "10",
                "unit": "bag",
                "requested_by": "Zé (oficina)",
                "quote": { "store_name": "Loja A", "product_unit_price": 3_800, "service_unit_price": 0 },
            }),
            writes: [1, 1, 1],
        }
    }

    async fn quote_case(&self) -> Case {
        let request = self.register("Prego 17x21").await;
        Case {
            uri: format!(
                "/purchase-requests/{}/quotes",
                request["id"].as_str().unwrap()
            ),
            body: json!({
                "version": request["version"],
                "store_name": "Loja B",
                "product_unit_price": 4_100,
                "service_unit_price": 0,
            }),
            writes: [0, 1, 1],
        }
    }

    async fn cases(&self) -> [Case; 2] {
        [self.request_case(), self.quote_case().await]
    }

    async fn send(
        &self,
        actor: &Actor,
        case: &Case,
        key: Option<&str>,
        body: &Value,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri(&case.uri)
            .header("content-type", "application/json");
        if let Some(key) = key {
            request = request.header("idempotency-key", key);
        }
        let mut request = request.body(Body::from(body.to_string())).unwrap();
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor.clone());
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let mut answer = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        if let Some(created_at) = answer.pointer_mut("/data/created_at") {
            *created_at = Value::Null;
        }
        (status, answer)
    }

    async fn saved(&self, actor: &Actor, case: &Case, key: Option<&str>) -> Value {
        let (status, answer) = self.send(actor, case, key, &case.body).await;
        assert_eq!(status, StatusCode::CREATED, "{} {answer}", case.uri);
        answer["data"].clone()
    }

    async fn repeated(&self, actor: &Actor, case: &Case, key: &str) -> Value {
        let (status, answer) = self.send(actor, case, Some(key), &case.body).await;
        assert_eq!(status, StatusCode::OK, "{} {answer}", case.uri);
        answer["data"].clone()
    }

    async fn refused(&self, actor: &Actor, case: &Case, key: &str, body: &Value) -> String {
        let (status, answer) = self.send(actor, case, Some(key), body).await;
        assert!(status.is_client_error(), "{} {status} {answer}", case.uri);
        assert!(answer["data"].is_null());
        error(&answer).0.to_string()
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    async fn written(&self) -> [i64; 3] {
        let mut written = [0; 3];
        for (count, sql) in written.iter_mut().zip(WRITTEN) {
            *count = self.count(sql).await;
        }
        written
    }

    async fn keys(&self) -> i64 {
        self.count("SELECT count(*) FROM procurement.write_idempotency")
            .await
    }

    /// Lets every lookup through and makes every claim wait until the transaction ends.
    async fn hold_claims(&self) -> Transaction<'static, Postgres> {
        let mut held = self.pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE procurement.write_idempotency IN SHARE MODE")
            .execute(&mut *held)
            .await
            .unwrap();
        held
    }

    async fn until_two_wait(&self) {
        let waiting = async {
            while self
                .count(
                    "SELECT count(*) FROM pg_stat_activity
                     WHERE datname = current_database() AND wait_event_type = 'Lock'",
                )
                .await
                < 2
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), waiting)
            .await
            .unwrap();
    }

    /// Sends two bodies with one key, both waiting at the claim.
    async fn at_once(&self, case: &Case, second: &Value) -> [(StatusCode, Value); 2] {
        let (owner, key) = (self.owner(), new_key());
        let held = self.hold_claims().await;
        let (first, second, ()) = tokio::join!(
            self.send(&owner, case, Some(&key), &case.body),
            self.send(&owner, case, Some(&key), second),
            async {
                self.until_two_wait().await;
                held.rollback().await.unwrap();
            }
        );
        let mut answers = [first, second];
        answers.sort_by_key(|(status, _)| *status);
        answers
    }
}

fn new_key() -> String {
    Uuid::now_v7().to_string()
}

fn added(before: [i64; 3], writes: [i64; 3]) -> [i64; 3] {
    [0, 1, 2].map(|index| before[index] + writes[index])
}

#[sqlx::test(migrations = false)]
async fn two_equal_requests_at_once_save_one(pool: PgPool) {
    let api = api(&pool).await;
    for case in api.cases().await {
        let before = api.written().await;

        let [replayed, saved] = api.at_once(&case, &case.body).await;

        assert_eq!(
            (replayed.0, saved.0),
            (StatusCode::OK, StatusCode::CREATED),
            "{} {}",
            replayed.1,
            saved.1
        );
        assert_eq!(replayed.1, saved.1);
        assert_eq!(api.written().await, added(before, case.writes));
    }
}

#[sqlx::test(migrations = false)]
async fn a_repeated_request_answers_the_same_and_saves_nothing(pool: PgPool) {
    let api = api(&pool).await;
    for case in api.cases().await {
        let key = new_key();
        let saved = api.saved(&api.owner(), &case, Some(&key)).await;
        let before = api.written().await;

        let again = api.repeated(&api.owner(), &case, &key).await;

        assert_eq!(again, saved);
        assert_eq!(api.written().await, before);
    }
}

#[sqlx::test(migrations = false)]
async fn a_key_with_another_body_is_refused_also_in_flight(pool: PgPool) {
    let api = api(&pool).await;
    for case in api.cases().await {
        let (key, before) = (new_key(), api.written().await);
        let other = with(case.body.clone(), "notes", json!("Outra"));
        api.saved(&api.owner(), &case, Some(&key)).await;

        let refused = api.refused(&api.owner(), &case, &key, &other).await;

        assert_eq!(refused, "idempotency_key_reused");
        assert_eq!(api.written().await, added(before, case.writes));
    }
    for case in api.cases().await {
        let before = api.written().await;
        let other = with(case.body.clone(), "notes", json!("Outra"));

        let [saved, refused] = api.at_once(&case, &other).await;

        assert_eq!(saved.0, StatusCode::CREATED, "{}", saved.1);
        assert_eq!(error(&refused.1).0, "idempotency_key_reused");
        assert_eq!(api.written().await, added(before, case.writes));
    }
}

#[sqlx::test(migrations = false)]
async fn a_malformed_key_is_refused_and_none_saves_two(pool: PgPool) {
    let api = api(&pool).await;
    let case = api.request_case();

    let malformed = api.refused(&api.owner(), &case, "abc", &case.body).await;
    api.saved(&api.owner(), &case, None).await;
    api.saved(&api.owner(), &case, None).await;

    assert_eq!(malformed, "bad_request");
    assert_eq!(api.written().await, [2, 2, 2]);
    assert_eq!(api.keys().await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_request_that_saved_nothing_leaves_its_key_free(pool: PgPool) {
    let api = api(&pool).await;
    for case in api.cases().await {
        let (key, keys) = (new_key(), api.keys().await);
        sqlx::query("ALTER TABLE outbox.events ADD CONSTRAINT refused CHECK (false) NOT VALID")
            .execute(&pool)
            .await
            .unwrap();
        let (failed, _) = api.send(&api.owner(), &case, Some(&key), &case.body).await;
        sqlx::query("ALTER TABLE outbox.events DROP CONSTRAINT refused")
            .execute(&pool)
            .await
            .unwrap();
        assert!(!failed.is_success());
        assert_eq!(api.keys().await, keys);

        api.saved(&api.owner(), &case, Some(&key)).await;
    }
}

#[sqlx::test(migrations = false)]
async fn a_key_is_of_its_caller_and_never_replayed_to_who_may_not_register(pool: PgPool) {
    let api = api(&pool).await;
    let user = Uuid::now_v7();
    let clerk = api.member(
        user,
        &[
            "purchase_request:create",
            "purchase_request:read",
            "quote:create",
        ],
    );
    for case in api.cases().await {
        let key = new_key();
        api.saved(&api.owner(), &case, Some(&key)).await;
        let refused = api
            .refused(&api.member(api.owner_id, &[]), &case, &key, &case.body)
            .await;
        assert_eq!(refused, "forbidden");

        let mut own = case;
        if own.body.get("version").is_some() {
            own.body["version"] = Value::Null;
        }
        let before = api.written().await;
        api.saved(&clerk, &own, Some(&key)).await;

        assert_eq!(api.written().await, added(before, own.writes));
    }
}

#[sqlx::test(migrations = false)]
async fn a_request_changed_since_is_shown_as_it_is_only_to_who_reads(pool: PgPool) {
    let api = api(&pool).await;
    let (user, key) = (Uuid::now_v7(), new_key());
    let creates = ["purchase_request:create", "quote:create"];
    let blind = api.member(user, &creates);
    let case = api.request_case();
    let saved = api.saved(&blind, &case, Some(&key)).await;
    assert_eq!(api.repeated(&blind, &case, &key).await, saved);
    let id = saved["id"].as_str().unwrap();
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/cancel"),
        Some(json!({ "reason": "Comprado errado" })),
    )
    .await;

    let refused = api.refused(&blind, &case, &key, &case.body).await;
    let reader = api.member(user, &[&creates[..], &["purchase_request:read"]].concat());
    let shown = api.repeated(&reader, &case, &key).await;

    assert_eq!(refused, "idempotency_key_reused");
    assert_eq!(shown["status"], "canceled");
}

#[sqlx::test(migrations = false)]
async fn a_quote_is_replayed_after_the_cancellation_and_only_to_who_reads(pool: PgPool) {
    let api = api(&pool).await;
    let (user, key) = (Uuid::now_v7(), new_key());
    let blind = api.member(user, &["quote:create"]);
    let case = api.quote_case().await;
    let saved = api.saved(&blind, &case, Some(&key)).await;
    let id = saved["id"].as_str().unwrap();
    api.ok(
        Method::POST,
        &format!("/purchase-requests/{id}/cancel"),
        Some(json!({ "reason": "Comprado errado" })),
    )
    .await;

    let refused = api.refused(&blind, &case, &key, &case.body).await;
    let reader = api.member(user, &["quote:create", "purchase_request:read"]);
    let shown = api.repeated(&reader, &case, &key).await;

    assert_eq!(refused, "idempotency_key_reused");
    assert_eq!(shown["id"], saved["id"]);
    assert_eq!(api.count(WRITTEN[1]).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_quote_removed_since_is_never_saved_again(pool: PgPool) {
    let api = api(&pool).await;
    let (case, key) = (api.quote_case().await, new_key());
    let saved = api.saved(&api.owner(), &case, Some(&key)).await;
    let id = saved["id"].as_str().unwrap();
    let quote_id = saved["quotes"][0]["id"].as_str().unwrap();
    let uri = format!("/purchase-requests/{id}/quotes/{quote_id}");
    api.ok(Method::DELETE, &uri, None).await;

    let refused = api.refused(&api.owner(), &case, &key, &case.body).await;

    assert_eq!(refused, "idempotency_record_removed");
    assert_eq!(api.count(WRITTEN[1]).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_quote_sent_again_with_its_key_takes_files_as_the_one_it_is(pool: PgPool) {
    let api = api(&pool).await;
    let owner = api.owner();
    let case = api.quote_case().await;
    let saved = api.saved(&owner, &case, Some("cotacao-1")).await;
    let again = api.repeated(&owner, &case, "cotacao-1").await;
    assert_eq!(again["quotes"], saved["quotes"]);
    let text = |value: &Value| value.as_str().unwrap().to_string();
    let (id, quote) = (text(&again["id"]), text(&again["quotes"][0]["id"]));

    let file = api.sent(&owner, &id, &quote, MediaType::Pdf, PDF).await;

    let later = api.repeated(&owner, &case, "cotacao-1").await;
    assert_eq!(later["quotes"], saved["quotes"]);
    let (_, listed) = api
        .as_actor(owner.clone(), Method::GET, &files_uri(&id, &quote), None)
        .await;
    assert_eq!(listed["data"], json!([file]));

    api.ok(
        Method::DELETE,
        &format!("/purchase-requests/{id}/quotes/{quote}"),
        None,
    )
    .await;
    assert!(api.storage.keys().is_empty());
    let refused = api.refused(&owner, &case, "cotacao-1", &case.body).await;
    assert_eq!(refused, "idempotency_record_removed");
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_deletes_only_its_keys(pool: PgPool) {
    let (api, other) = (api(&pool).await, api(&pool).await);
    api.saved(&api.owner(), &api.request_case(), Some(&new_key()))
        .await;
    other
        .saved(&other.owner(), &other.request_case(), Some(&new_key()))
        .await;

    api.deliver(
        "CompanyPurged",
        &EventEnvelope::new(
            &Caller::system(None),
            &CompanyPurged {
                company_id: api.company_id,
            },
        ),
    )
    .await;

    assert_eq!(api.keys().await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_migration_goes_down_and_up_and_keeps_the_requests(pool: PgPool) {
    let api = api(&pool).await;
    api.saved(&api.owner(), &api.request_case(), Some(&new_key()))
        .await;

    sqlx::migrate!().undo(&pool, VERSION - 1).await.unwrap();
    crate::migrate(&pool).await.unwrap();

    assert_eq!(api.keys().await, 0);
    assert_eq!(api.count(WRITTEN[0]).await, 1);
}
