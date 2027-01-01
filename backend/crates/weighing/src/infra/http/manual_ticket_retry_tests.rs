use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared_kernel::Actor;
use sqlx::{PgPool, Postgres, Transaction};
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::ports::fakes::closed_harvests::FakeClosedHarvests;
use crate::application::usecases::company_data::purge::{
    PurgeCompanyDataRequest, PurgeCompanyDataUseCase,
};
use crate::application::usecases::fixtures::{World, inbox, system};
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::testing::migrate;

const VERSION: i64 = 20261225130100;

const WRITTEN: [&str; 3] = [
    "SELECT count(*) FROM weighing.tickets",
    "SELECT COALESCE(sum(last_number), 0)::bigint FROM weighing.manual_ticket_counters",
    "SELECT count(*) FROM outbox.events",
];

struct Http {
    pool: PgPool,
    router: Router,
    company_id: Uuid,
    world: World,
}

impl Http {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let world = World::new();
        Self {
            pool: pool.clone(),
            router: super::manual_ticket_router(
                pool.clone(),
                Arc::new(world.partners()),
                Arc::new(world.products()),
                Arc::new(world.harvests()),
                Arc::new(world.memberships()),
                Arc::new(FakeClosedHarvests::default()),
                world.closed_months.clone(),
                crate::infra::database::testing::no_supplies(),
            ),
            company_id: world.company_id,
            world,
        }
    }

    async fn cases(&self) -> Vec<Case> {
        let body = |gross: i32| {
            json!({
                "direction": "inbound", "product_id": self.world.soybean,
                "partners": { "producer": self.world.magno, "carrier": self.world.joao },
                "gross_weight_kg": gross, "tare_weight_kg": 15_000,
                "second_weighing_at": "2026-10-13T09:20:00-03:00", "tractor_plate": "ABC1D23",
                "harvest_id": self.world.harvest, "reason": "paper_ticket"
            })
        };
        vec![Case {
            uri: "/manual-tickets",
            permission: "manual_ticket:create",
            body: body(45_000),
            other: body(45_001),
        }]
    }

    async fn purge(&self) -> i64 {
        PurgeCompanyDataUseCase::new(Arc::new(PgCompanyDataRepository::new(self.pool.clone())))
            .handle(
                &system(self.company_id),
                PurgeCompanyDataRequest {
                    inbox: inbox("weighing.CompanyPurged"),
                },
            )
            .await
            .unwrap()
            .data
            .unwrap()
            .write_idempotency
    }
}

const READER: &[&str] = &["manual_ticket:create", "ticket:read"];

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
        self.count("SELECT count(*) FROM weighing.write_idempotency")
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
        sqlx::query("LOCK TABLE weighing.write_idempotency IN SHARE MODE")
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

        let barred = reader(&clerk, &["ticket:read"]);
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
async fn the_same_key_of_another_user_or_company_saves_its_own_record(pool: PgPool) {
    let (http, other) = (Http::new(&pool).await, Http::new(&pool).await);
    for (case, elsewhere) in http.cases().await.iter().zip(&other.cases().await) {
        let (key, caller) = (Some(Uuid::now_v7()), Uuid::now_v7());
        let granted = &[case.permission];

        let ids: BTreeSet<String> = [
            http.saved(case, &user(caller, http.company_id, granted), key)
                .await,
            http.saved(case, &http.clerk(case), key).await,
            other
                .saved(elsewhere, &user(caller, other.company_id, granted), key)
                .await,
        ]
        .iter()
        .map(|answer| answer["data"]["id"].to_string())
        .collect();

        assert_eq!(ids.len(), 3);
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
        sqlx::query_scalar("SELECT DISTINCT company_id FROM weighing.write_idempotency")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(left, [other.company_id]);
    assert_eq!(counted, http.keys().await);
    let recorded: Value = sqlx::query_scalar(
        "SELECT payload->'payload'->'after'->'write_idempotency' FROM outbox.events
         WHERE payload->'payload'->>'action' = 'weighing.company_purged'",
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
        http.count("SELECT count(to_regclass('weighing.write_idempotency'))")
            .await,
        0
    );
    assert_eq!(http.written().await, before);

    crate::migrate(&pool).await.unwrap();
    http.saved(&case, &clerk, Some(key)).await;
    http.repeated(&case, &clerk, key).await;
}

#[sqlx::test(migrations = false)]
async fn an_integration_key_is_refused_and_keeps_no_key(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = http.cases().await.remove(0);
    let actor = Actor::integration(
        None,
        Uuid::now_v7(),
        http.company_id,
        permissions(&[case.permission]),
    );

    let (status, _) = http
        .post(&case, &actor, Some(Uuid::now_v7()), &case.body)
        .await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(http.keys().await, 0);
}

#[sqlx::test(migrations = false)]
async fn what_the_stock_answered_since_is_shown_only_to_who_reads(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = http.cases().await.remove(0);
    let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
    let saved = http.saved(&case, &clerk, Some(key)).await;
    sqlx::query(
        "UPDATE weighing.ticket_stock
         SET stock_status = 'posted', stock_movement_id = gen_random_uuid()",
    )
    .execute(&pool)
    .await
    .unwrap();

    let hidden = http.repeated(&case, &clerk, key).await;
    let shown = http.repeated(&case, &reader(&clerk, READER), key).await;

    assert_eq!(saved["data"]["scale_code"], "M-1");
    assert_eq!(saved["data"]["stock_rejection"], "awaiting_approval");
    assert_eq!(record(&hidden), record(&saved));
    assert!(saved["data"]["product"]["product_name"].is_null());
    assert!(shown["data"]["product"]["product_name"].is_string());
    assert_eq!(shown["data"]["stock_status"], "posted");
    assert!(shown["data"]["stock_movement_id"].is_string());
}

#[sqlx::test(migrations = false)]
async fn a_ticket_corrected_since_is_shown_only_to_who_reads(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = http.cases().await.remove(0);
    let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
    let saved = http.saved(&case, &clerk, Some(key)).await;
    sqlx::query(
        "INSERT INTO weighing.ticket_corrections (ticket_id, corrected_at, user_id, reason, fields)
         SELECT id, now(), gen_random_uuid(), 'Placa digitada errada', ARRAY['tractor_plate']
         FROM weighing.tickets",
    )
    .execute(&pool)
    .await
    .unwrap();

    let refused = http.refused(&case, &clerk, key, &case.body).await;
    let shown = http.repeated(&case, &reader(&clerk, READER), key).await;

    assert_eq!(refused, "idempotency_key_reused");
    assert_eq!(shown["data"]["id"], saved["data"]["id"]);
    assert_eq!(shown["data"]["corrected"], true);
}

#[sqlx::test(migrations = false)]
async fn a_ticket_saved_without_a_plate_before_it_was_required_is_still_answered(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = http.cases().await.remove(0);
    let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
    let saved = http.saved(&case, &clerk, Some(key)).await;
    let mut without_plate = case.body.clone();
    without_plate
        .as_object_mut()
        .unwrap()
        .remove("tractor_plate");
    without_plate.sort_all_objects();
    let request = format!("POST\n{}\n{without_plate}", case.uri);
    sqlx::query("UPDATE weighing.write_idempotency SET request_hash = $1")
        .bind(hex::encode(Sha256::digest(request)))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE weighing.tickets SET tractor_plate = NULL")
        .execute(&pool)
        .await
        .unwrap();
    let written = http.written().await;

    let (status, again) = http.post(&case, &clerk, Some(key), &without_plate).await;
    let refused = http
        .refused(&case, &clerk, Uuid::now_v7(), &without_plate)
        .await;

    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["data"]["id"], saved["data"]["id"]);
    assert_eq!(again["data"]["tractor_plate"], Value::Null);
    assert_eq!(refused, "invalid");
    assert_eq!(http.written().await, written);
}

#[sqlx::test(migrations = false)]
async fn the_key_of_a_ticket_removed_since_is_refused(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = http.cases().await.remove(0);
    let (clerk, key) = (http.clerk(&case), Uuid::now_v7());
    http.saved(&case, &clerk, Some(key)).await;
    sqlx::query("UPDATE weighing.tickets SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();

    let refused = http.refused(&case, &clerk, key, &case.body).await;

    assert_eq!(refused, "idempotency_record_removed");
}
