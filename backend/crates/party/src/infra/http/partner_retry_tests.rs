use std::collections::BTreeSet;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::Actor;
use sqlx::{PgPool, Postgres, Transaction};
use tower::ServiceExt;
use uuid::Uuid;

use super::partner_incomplete_tests::env;
use super::*;
use crate::application::ports::fakes::employee_history::no_employees;
use crate::application::ports::fakes::fiscal_note_directory::no_notes;
use crate::application::usecases::fixtures::{CATALOG, no_account_changes, nothing_open};

const VERSION: i64 = 20261225140000;

const WRITTEN: [&str; 4] = [
    "SELECT count(*) FROM party.partners",
    "SELECT count(*) FROM party.partner_phones",
    "SELECT count(*) FROM party.partner_addresses",
    "SELECT count(*) FROM outbox.events",
];

struct Http {
    pool: PgPool,
    router: Router,
    company_id: Uuid,
    other_company_id: Uuid,
}

impl Http {
    async fn new(pool: &PgPool) -> Self {
        let env = env(pool.clone()).await;
        Self {
            pool: pool.clone(),
            router: router(
                pool.clone(),
                CATALOG.into(),
                nothing_open(),
                no_account_changes(),
                no_employees(),
                no_notes(),
            ),
            company_id: env.company,
            other_company_id: env.company2,
        }
    }

    async fn owner_calls(&self, method: Method, uri: &str, body: &Value) {
        let owner = Actor::user(None, Uuid::now_v7(), self.company_id, true, BTreeSet::new());
        let (status, answer) = self.send(&owner, method, uri, None, body).await;
        assert!(status.is_success(), "{uri} {status} {answer}");
    }
}

/// A partner without a document, with every other field.
fn case() -> Case {
    let body = |name: &str| {
        json!({
            "name": name, "person_kind": "individual", "types": ["producer", "driver"],
            "phones": [
                { "phone": "(14) 98888-7777", "label": "Casa", "is_main": false },
                { "phone": "(14) 97777-6666", "is_main": true }
            ],
            "state_registration": "ISENTO",
            "address": {
                "street": "Rua das Flores", "number": "100", "complement": null,
                "district": "Centro", "city": "Bauru", "city_code": "3506003", "state": "SP",
                "zip": "17010-000"
            }
        })
    };
    Case {
        body: body("João da Silva"),
        other: body("João de Souza"),
    }
}

struct Case {
    body: Value,
    /// Another valid body.
    other: Value,
}

fn user(user_id: Uuid, company_id: Uuid, granted: &[&str]) -> Actor {
    Actor::user(None, user_id, company_id, false, permissions(granted))
}

fn permissions(granted: &[&str]) -> BTreeSet<String> {
    granted.iter().map(|name| name.to_string()).collect()
}

impl Http {
    async fn send(
        &self,
        actor: &Actor,
        method: Method,
        uri: &str,
        key: Option<Uuid>,
        body: &Value,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json");
        if let Some(key) = key {
            request = request.header("idempotency-key", key.to_string());
        }
        let mut request = request.body(Body::from(body.to_string())).unwrap();
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor.clone());
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn post(&self, actor: &Actor, key: Option<Uuid>, body: &Value) -> (StatusCode, Value) {
        self.send(actor, Method::POST, "/partners", key, body).await
    }

    fn clerk(&self) -> Actor {
        user(Uuid::now_v7(), self.company_id, &["partner:create"])
    }

    async fn saved(&self, case: &Case, actor: &Actor, key: Option<Uuid>) -> Value {
        let (status, answer) = self.post(actor, key, &case.body).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        answer
    }

    async fn repeated(&self, case: &Case, actor: &Actor, key: Uuid) -> Value {
        let (status, answer) = self.post(actor, Some(key), &case.body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer
    }

    async fn refused(&self, actor: &Actor, key: Uuid, body: &Value) -> String {
        let (status, answer) = self.post(actor, Some(key), body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        answer["error"]["code"].as_str().unwrap().to_string()
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    async fn keys(&self) -> i64 {
        self.count("SELECT count(*) FROM party.write_idempotency")
            .await
    }

    /// Everything a register writes, but its key.
    async fn written(&self) -> Vec<i64> {
        let mut written = Vec::new();
        for sql in WRITTEN {
            written.push(self.count(sql).await);
        }
        written
    }

    /// Lets every lookup through and makes every claim wait until the transaction ends.
    async fn hold_claims(&self) -> Transaction<'static, Postgres> {
        let mut held = self.pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE party.write_idempotency IN SHARE MODE")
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
        let (actor, key) = (self.clerk(), Some(Uuid::now_v7()));
        let held = self.hold_claims().await;
        let (first, second, ()) = tokio::join!(
            self.post(&actor, key, &case.body),
            self.post(&actor, key, second),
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

/// The record of an answer, but `created_at`: the first answer has more digits than the database
/// keeps.
fn record(answer: &Value) -> Value {
    let mut data = answer["data"].clone();
    assert!(data.as_object_mut().unwrap().remove("created_at").is_some());
    data
}

fn uri_of(answer: &Value) -> String {
    format!("/partners/{}", answer["data"]["id"].as_str().unwrap())
}

#[sqlx::test(migrations = false)]
async fn two_equal_requests_at_once_save_one_record(pool: PgPool) {
    let (http, case) = (Http::new(&pool).await, case());
    let before = http.written().await;
    http.saved(&case, &http.clerk(), None).await;
    let once = http.written().await;

    let [replayed, saved] = http.at_once(&case, &case.body).await;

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
    assert_eq!(added(&http.written().await, &once), added(&once, &before));
}

#[sqlx::test(migrations = false)]
async fn a_key_with_another_body_is_refused_also_while_the_first_is_in_flight(pool: PgPool) {
    let (http, case) = (Http::new(&pool).await, case());
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    http.saved(&case, &clerk, Some(key)).await;
    let before = http.written().await;

    let refused = http.refused(&clerk, key, &case.other).await;

    assert_eq!(refused, "idempotency_key_reused");
    assert_eq!(http.written().await, before);

    let [saved, refused] = http.at_once(&case, &case.other).await;

    assert_eq!(saved.0, StatusCode::CREATED, "{}", saved.1);
    assert_eq!(refused.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.1["error"]["code"], "idempotency_key_reused");
}

#[sqlx::test(migrations = false)]
async fn a_key_is_not_replayed_without_the_permission(pool: PgPool) {
    let (http, case) = (Http::new(&pool).await, case());
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    http.saved(&case, &clerk, Some(key)).await;
    let barred = user(clerk.user_id().unwrap(), http.company_id, &["partner:read"]);

    let (status, answer) = http.post(&barred, Some(key), &case.body).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(answer["data"].is_null());
}

#[sqlx::test(migrations = false)]
async fn a_request_that_rolled_back_leaves_its_key_free(pool: PgPool) {
    let (http, case) = (Http::new(&pool).await, case());
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    let before = http.written().await;
    sqlx::query("ALTER TABLE outbox.events ADD CONSTRAINT refused CHECK (false) NOT VALID")
        .execute(&pool)
        .await
        .unwrap();
    let (failed, answer) = http.post(&clerk, Some(key), &case.body).await;
    assert!(!failed.is_success(), "{answer}");
    assert_eq!((http.written().await, http.keys().await), (before, 0));
    sqlx::query("ALTER TABLE outbox.events DROP CONSTRAINT refused")
        .execute(&pool)
        .await
        .unwrap();

    http.saved(&case, &clerk, Some(key)).await;

    assert_eq!(http.keys().await, 1);
}

#[sqlx::test(migrations = false)]
async fn without_the_header_equal_requests_are_two_records(pool: PgPool) {
    let (http, case) = (Http::new(&pool).await, case());
    let clerk = http.clerk();

    let first = http.saved(&case, &clerk, None).await;
    let second = http.saved(&case, &clerk, None).await;

    assert_ne!(first["data"]["id"], second["data"]["id"]);
    assert_eq!(http.keys().await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_same_key_of_another_user_integration_key_or_company_saves_its_own_record(
    pool: PgPool,
) {
    let (http, case) = (Http::new(&pool).await, case());
    let (caller, key) = (Uuid::now_v7(), Some(Uuid::now_v7()));
    let granted = &["partner:create"];
    let integration = Actor::integration(None, caller, http.company_id, permissions(granted));

    let ids: BTreeSet<String> = [
        http.saved(&case, &user(caller, http.company_id, granted), key)
            .await,
        http.saved(&case, &http.clerk(), key).await,
        http.saved(&case, &integration, key).await,
        http.saved(&case, &user(caller, http.other_company_id, granted), key)
            .await,
    ]
    .iter()
    .map(|answer| answer["data"]["id"].to_string())
    .collect();

    assert_eq!(ids.len(), 4);
    assert_eq!(http.keys().await, 4);
}

#[sqlx::test(migrations = false)]
async fn a_replay_shows_the_partner_as_registered_without_the_read_permission(pool: PgPool) {
    let (http, case) = (Http::new(&pool).await, case());
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    let saved = http.saved(&case, &clerk, Some(key)).await;

    let again = http.repeated(&case, &clerk, key).await;

    assert_eq!(saved["data"]["phones"].as_array().unwrap().len(), 2);
    assert_eq!(record(&again), record(&saved));
}

#[sqlx::test(migrations = false)]
async fn a_partner_changed_since_is_shown_only_to_who_reads(pool: PgPool) {
    let (http, case) = (Http::new(&pool).await, case());
    for (field, value) in [
        ("name", json!("João Pereira")),
        ("document", json!("529.982.247-25")),
        (
            "phones",
            json!([{ "phone": "(14) 96666-5555", "is_main": true }]),
        ),
        ("address", Value::Null),
    ] {
        let (clerk, key) = (http.clerk(), Uuid::now_v7());
        let saved = http.saved(&case, &clerk, Some(key)).await;
        http.owner_calls(Method::PATCH, &uri_of(&saved), &json!({ field: value }))
            .await;

        let (status, refused) = http.post(&clerk, Some(key), &case.body).await;
        let reader = user(
            clerk.user_id().unwrap(),
            http.company_id,
            &["partner:create", "partner:read"],
        );
        let shown = http.repeated(&case, &reader, key).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{field}");
        assert_eq!(refused["error"]["code"], "idempotency_key_reused");
        assert!(refused["data"].is_null());
        assert_eq!(shown["data"]["id"], saved["data"]["id"]);
        assert_ne!(shown["data"][field], saved["data"][field], "{field}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_key_of_a_partner_removed_since_is_refused(pool: PgPool) {
    let (http, case) = (Http::new(&pool).await, case());
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    let saved = http.saved(&case, &clerk, Some(key)).await;
    http.owner_calls(Method::DELETE, &uri_of(&saved), &json!({}))
        .await;

    let refused = http.refused(&clerk, key, &case.body).await;

    assert_eq!(refused, "idempotency_record_removed");
}

#[sqlx::test(migrations = false)]
async fn a_partner_with_a_document_is_replayed_and_not_refused_as_in_use(pool: PgPool) {
    let (http, mut case) = (Http::new(&pool).await, case());
    case.body["document"] = json!("529.982.247-25");
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    let saved = http.saved(&case, &clerk, Some(key)).await;

    let again = http.repeated(&case, &clerk, key).await;
    let (status, answer) = http.post(&clerk, None, &case.body).await;

    assert_eq!(record(&again), record(&saved));
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(answer["error"]["code"], "partner_document_in_use");
}

#[sqlx::test(migrations = false)]
async fn the_migration_goes_down_and_up_and_keeps_the_records(pool: PgPool) {
    let (http, case) = (Http::new(&pool).await, case());
    let (clerk, key) = (http.clerk(), Uuid::now_v7());
    http.saved(&case, &clerk, Some(key)).await;
    let before = http.written().await;

    sqlx::migrate!().undo(&pool, VERSION - 1).await.unwrap();
    assert_eq!(
        http.count("SELECT count(to_regclass('party.write_idempotency'))")
            .await,
        0
    );
    assert_eq!(http.written().await, before);

    crate::migrate(&pool).await.unwrap();
    http.saved(&case, &clerk, Some(key)).await;
    http.repeated(&case, &clerk, key).await;
}

#[sqlx::test(migrations = false)]
async fn a_retry_after_the_partner_was_purged_saves_nobody_and_finds_no_hash(pool: PgPool) {
    let (http, case) = (Http::new(&pool).await, case());
    let (clerk, key, kept) = (http.clerk(), Uuid::now_v7(), Uuid::now_v7());
    let saved = http.saved(&case, &clerk, Some(key)).await;
    http.saved(&case, &clerk, Some(kept)).await;
    let uri = format!("{}/purge", uri_of(&saved));
    http.owner_calls(Method::POST, &uri, &json!({})).await;

    let refused = http.refused(&clerk, key, &case.body).await;

    assert_eq!(refused, "idempotency_key_reused");
    http.repeated(&case, &clerk, kept).await;
    assert_eq!(http.count("SELECT count(*) FROM party.partners").await, 1);
    let blanked: Vec<Uuid> = sqlx::query_scalar(
        "SELECT key FROM party.write_idempotency WHERE request_hash = repeat('0', 64)",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(blanked, [key]);
}
