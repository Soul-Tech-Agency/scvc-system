use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::Actor;
use sqlx::{PgPool, Postgres, Transaction};
use tower::ServiceExt;
use uuid::Uuid;

use super::tests::Api;
use crate::application::usecases::company_data::purge::{
    PurgeCompanyDataRequest, PurgeCompanyDataUseCase,
};
use crate::application::usecases::fixtures::{inbox, system};
use crate::infra::database::company_data_repository::PgCompanyDataRepository;

const VERSION: i64 = 20261225130200;

const WRITTEN: [&str; 4] = [
    "SELECT count(*) FROM farming.applications",
    "SELECT count(*) FROM farming.application_items",
    "SELECT count(*) FROM farming.harvest_records",
    "SELECT count(*) FROM outbox.events",
];

struct Http {
    pool: PgPool,
    router: Router,
    company_id: Uuid,
    api: Api,
}

impl Http {
    async fn new(pool: &PgPool) -> Self {
        let api = Api::new(pool).await;
        Self {
            pool: pool.clone(),
            router: api.router.clone(),
            company_id: api.company_id,
            api,
        }
    }

    async fn cases(&self) -> Vec<Case> {
        let api = &self.api;
        let field = api
            .created(
                "/fields",
                json!({ "name": "Talhão A", "area_m2": 2_420_000 }),
            )
            .await;
        let soybean = api.harvests.add(
            api.company_id,
            "Soja 2025/26",
            "soybean",
            None,
            ("2025-09-01", "2026-04-30"),
        );
        let planting = api
            .created(
                "/plantings",
                json!({ "field_id": field["id"], "harvest_id": soybean.id }),
            )
            .await["id"]
            .clone();
        let disperse = api
            .products
            .add(api.company_id, "Disperse", "agrochemical", "liter");
        api.stock.set(api.company_id, disperse.id, 1_000_000);
        let application = |quantity: i64| {
            json!({
                "planting_id": planting, "started_on": "2025-11-10",
                "items": [{
                    "product_id": disperse.id, "dose_per_area": 100, "dose_area_unit": "hectare",
                    "quantity": quantity
                }]
            })
        };
        let harvested = |net: i64| {
            json!({
                "planting_id": planting, "harvested_on": "2026-02-10", "net_grams": net,
                "final_grams": 29_000_000, "ticket_code": "48213",
                "ticket_code_confirmed": true
            })
        };
        vec![
            Case {
                uri: "/field-applications",
                permission: "field_application:create",
                body: application(10_000),
                other: application(10_001),
            },
            Case {
                uri: "/harvest-records",
                permission: "field_harvest:create",
                body: harvested(30_000_000),
                other: harvested(30_000_001),
            },
        ]
    }

    async fn purge(&self) -> i64 {
        PurgeCompanyDataUseCase::new(Arc::new(PgCompanyDataRepository::new(self.pool.clone())))
            .handle(
                &system(self.company_id),
                PurgeCompanyDataRequest {
                    inbox: inbox("farming.CompanyPurged"),
                },
            )
            .await
            .unwrap()
            .data
            .unwrap()
            .write_idempotency
    }
}

struct Case {
    uri: &'static str,
    permission: &'static str,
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

    async fn post(
        &self,
        case: &Case,
        actor: &Actor,
        key: Option<Uuid>,
        body: &Value,
    ) -> (StatusCode, Value) {
        self.send(actor, Method::POST, case.uri, key, body).await
    }

    fn clerk(&self, case: &Case) -> Actor {
        user(Uuid::now_v7(), self.company_id, &[case.permission])
    }

    async fn saved(&self, case: &Case, actor: &Actor, key: Option<Uuid>) -> Value {
        let (status, answer) = self.post(case, actor, key, &case.body).await;
        assert_eq!(status, StatusCode::CREATED, "{} {answer}", case.uri);
        answer
    }

    async fn repeated(&self, case: &Case, actor: &Actor, key: Uuid) -> Value {
        let (status, answer) = self.post(case, actor, Some(key), &case.body).await;
        assert_eq!(status, StatusCode::OK, "{} {answer}", case.uri);
        answer
    }

    async fn refused(&self, case: &Case, actor: &Actor, key: Uuid, body: &Value) -> String {
        let (status, answer) = self.post(case, actor, Some(key), body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        answer["error"]["code"].as_str().unwrap().to_string()
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    async fn keys(&self) -> i64 {
        self.count("SELECT count(*) FROM farming.write_idempotency")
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
        sqlx::query("LOCK TABLE farming.write_idempotency IN SHARE MODE")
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
        let (actor, key) = (self.clerk(case), Some(Uuid::now_v7()));
        let held = self.hold_claims().await;
        let (first, second, ()) = tokio::join!(
            self.post(case, &actor, key, &case.body),
            self.post(case, &actor, key, second),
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

fn reader(actor: &Actor, granted: &[&str]) -> Actor {
    user(actor.user_id().unwrap(), actor.company_id(), granted)
}

#[sqlx::test(migrations = false)]
async fn two_equal_requests_at_once_save_one_record(pool: PgPool) {
    let http = Http::new(&pool).await;
    for case in http.cases().await {
        http.saved(&case, &http.clerk(&case), None).await;
        let before = http.written().await;
        http.saved(&case, &http.clerk(&case), None).await;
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
        assert_eq!(
            added(&http.written().await, &once),
            added(&once, &before),
            "{}",
            case.uri
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_key_with_another_body_is_refused_also_while_the_first_is_in_flight(pool: PgPool) {
    let http = Http::new(&pool).await;
    for case in http.cases().await {
        let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
        http.saved(&case, &clerk, Some(key)).await;
        let before = http.written().await;

        let refused = http.refused(&case, &clerk, key, &case.other).await;

        assert_eq!(refused, "idempotency_key_reused");
        assert_eq!(http.written().await, before);

        let [saved, refused] = http.at_once(&case, &case.other).await;

        assert_eq!(saved.0, StatusCode::CREATED, "{}", saved.1);
        assert_eq!(refused.0, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused.1["error"]["code"], "idempotency_key_reused");
    }
}

#[sqlx::test(migrations = false)]
async fn a_key_is_not_replayed_without_the_permission(pool: PgPool) {
    let http = Http::new(&pool).await;
    for case in http.cases().await {
        let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
        http.saved(&case, &clerk, Some(key)).await;

        let barred = reader(&clerk, &["field:read"]);
        let (status, answer) = http.post(&case, &barred, Some(key), &case.body).await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert!(answer["data"].is_null());
    }
}

#[sqlx::test(migrations = false)]
async fn a_request_that_rolled_back_leaves_its_key_free(pool: PgPool) {
    let http = Http::new(&pool).await;
    for case in http.cases().await {
        http.saved(&case, &http.clerk(&case), None).await;
        let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
        let before = (http.written().await, http.keys().await);
        sqlx::query("ALTER TABLE outbox.events ADD CONSTRAINT refused CHECK (false) NOT VALID")
            .execute(&pool)
            .await
            .unwrap();
        let (failed, answer) = http.post(&case, &clerk, Some(key), &case.body).await;
        assert!(!failed.is_success(), "{answer}");
        assert_eq!((http.written().await, http.keys().await), before);
        sqlx::query("ALTER TABLE outbox.events DROP CONSTRAINT refused")
            .execute(&pool)
            .await
            .unwrap();

        http.saved(&case, &clerk, Some(key)).await;
    }
}

#[sqlx::test(migrations = false)]
async fn without_the_header_equal_requests_are_two_records(pool: PgPool) {
    let http = Http::new(&pool).await;
    for case in http.cases().await {
        let clerk = http.clerk(&case);

        let first = http.saved(&case, &clerk, None).await;
        let second = http.saved(&case, &clerk, None).await;

        assert_ne!(first["data"]["id"], second["data"]["id"]);
    }
    assert_eq!(http.keys().await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_same_key_of_another_user_integration_key_or_company_saves_its_own_record(
    pool: PgPool,
) {
    let (http, other) = (Http::new(&pool).await, Http::new(&pool).await);
    for (case, elsewhere) in http.cases().await.iter().zip(&other.cases().await) {
        let (key, caller) = (Some(Uuid::now_v7()), Uuid::now_v7());
        let granted = &[case.permission];

        let ids: BTreeSet<String> = [
            http.saved(case, &user(caller, http.company_id, granted), key)
                .await,
            http.saved(case, &http.clerk(case), key).await,
            http.saved(
                case,
                &Actor::integration(None, caller, http.company_id, permissions(granted)),
                key,
            )
            .await,
            other
                .saved(elsewhere, &user(caller, other.company_id, granted), key)
                .await,
        ]
        .iter()
        .map(|answer| answer["data"]["id"].to_string())
        .collect();

        assert_eq!(ids.len(), 4);
    }
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_deletes_only_its_keys(pool: PgPool) {
    let (http, other) = (Http::new(&pool).await, Http::new(&pool).await);
    for http in [&http, &other] {
        for case in http.cases().await {
            http.saved(&case, &http.clerk(&case), Some(Uuid::now_v7()))
                .await;
        }
    }

    let counted = http.purge().await;

    let left: Vec<Uuid> =
        sqlx::query_scalar("SELECT DISTINCT company_id FROM farming.write_idempotency")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(left, [other.company_id]);
    assert_eq!(counted, http.keys().await);
    let recorded: Value = sqlx::query_scalar(
        "SELECT payload->'payload'->'after'->'write_idempotency' FROM outbox.events
         WHERE payload->'payload'->>'action' = 'farming.company_purged'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(recorded, json!(counted));
}

#[sqlx::test(migrations = false)]
async fn the_migration_goes_down_and_up_and_keeps_the_records(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = http.cases().await.remove(0);
    let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
    http.saved(&case, &clerk, Some(key)).await;
    let before = http.written().await;

    sqlx::migrate!().undo(&pool, VERSION - 1).await.unwrap();
    assert_eq!(
        http.count("SELECT count(to_regclass('farming.write_idempotency'))")
            .await,
        0
    );
    assert_eq!(http.written().await, before);

    crate::migrate(&pool).await.unwrap();
    http.saved(&case, &clerk, Some(key)).await;
    http.repeated(&case, &clerk, key).await;
}

#[sqlx::test(migrations = false)]
async fn what_the_stock_answered_an_application_since_is_shown_only_to_who_reads(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = http.cases().await.remove(0);
    let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
    let saved = http.saved(&case, &clerk, Some(key)).await;
    sqlx::raw_sql(
        "UPDATE farming.applications SET stock_status = 'posted';
         UPDATE farming.application_items SET movement_id = gen_random_uuid(), cost = 50000;",
    )
    .execute(&pool)
    .await
    .unwrap();

    let hidden = http.repeated(&case, &clerk, key).await;
    let granted = &["field_application:create", "field_application:read"];
    let shown = http.repeated(&case, &reader(&clerk, granted), key).await;

    assert_eq!(saved["data"]["stock_status"], "requested");
    assert_eq!(record(&hidden), record(&saved));
    assert_eq!(shown["data"]["stock_status"], "posted");
    assert_eq!(shown["data"]["cost"], 50_000);
}

#[sqlx::test(migrations = false)]
async fn the_key_of_an_application_canceled_since_is_refused(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = http.cases().await.remove(0);
    let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
    http.saved(&case, &clerk, Some(key)).await;
    sqlx::query("UPDATE farming.applications SET stock_status = 'canceled'")
        .execute(&pool)
        .await
        .unwrap();

    let refused = http.refused(&case, &clerk, key, &case.body).await;

    assert_eq!(refused, "idempotency_record_removed");
}

#[sqlx::test(migrations = false)]
async fn a_colheita_corrected_since_is_shown_only_to_who_reads_and_a_removed_one_is_refused(
    pool: PgPool,
) {
    let http = Http::new(&pool).await;
    let case = http.cases().await.remove(1);
    let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
    let saved = http.saved(&case, &clerk, Some(key)).await;
    let first = http.repeated(&case, &clerk, key).await;
    let uri = format!("{}/{}", case.uri, saved["data"]["id"].as_str().unwrap());
    let (status, answer) = http
        .api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "notes": "Carga molhada" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");

    let corrected = http.refused(&case, &clerk, key, &case.body).await;
    let reader = reader(&clerk, &["field_harvest:create", "field_harvest:read"]);
    let shown = http.repeated(&case, &reader, key).await;
    let (status, answer) = http.api.owner(Method::DELETE, &uri, None).await;
    assert!(status.is_success(), "{answer}");
    let removed = http.refused(&case, &reader, key, &case.body).await;

    assert_eq!(record(&first), record(&saved));
    assert_eq!(corrected, "idempotency_key_reused");
    assert_eq!(shown["data"]["notes"], "Carga molhada");
    assert_eq!(removed, "idempotency_record_removed");
}
