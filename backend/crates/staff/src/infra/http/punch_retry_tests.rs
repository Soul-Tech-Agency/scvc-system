use std::time::Duration as Wait;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use shared_kernel::idempotency::RequestKey;
use shared_kernel::{Actor, UseCaseError};
use sqlx::{PgPool, Postgres, Transaction};
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::ports::fakes::clock::FixedClock;
use crate::application::ports::fakes::cost_center_directory::FakeCostCenterDirectory;
use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
use crate::application::ports::fakes::time_clock_limits::FakeTimeClockLimits;
use crate::application::usecases::company_data::purge::{
    PurgeCompanyDataRequest, PurgeCompanyDataUseCase,
};
use crate::application::usecases::fixtures::{
    World, at, days_ago, inbox, owner, system, today, user,
};
use crate::application::usecases::time_punch::register_own::{
    RegisterOwnPunchRequest, RegisterOwnPunchResponse,
};
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::pairing::PunchRole;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::testing::{action, migrate};

const VERSION: i64 = 20261225150000;

const WRITTEN: [&str; 3] = [
    "SELECT count(*) FROM staff.time_punches",
    "SELECT count(*) FROM staff.time_punch_adjustments",
    "SELECT count(*) FROM outbox.events",
];

struct Http {
    pool: PgPool,
    router: Router,
    world: World,
}

/// A register of a punch, sent by who may.
struct Case {
    uri: String,
    actor: Actor,
    body: Value,
}

impl Http {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let world = World::new();
        let employees = PgEmployeeRepository::new(pool.clone());
        for employee in [&world.jose, &world.maria, &world.antonio] {
            employees
                .register(employee, &action(employee.id()))
                .await
                .unwrap();
        }
        Self {
            pool: pool.clone(),
            router: router_with_finance(
                pool.clone(),
                Arc::new(world.partners()),
                Arc::new(world.memberships()),
                Arc::new(world.companies()),
                Arc::new(FakeFinanceDirectory::default()),
                Arc::new(FakeCostCenterDirectory::default()),
                Arc::new(FakeTimeClockLimits::default()),
            ),
            world,
        }
    }

    /// The employee's own punch, without `last_punch_id`.
    fn own(&self) -> Case {
        Case {
            uri: "/time-punches".to_string(),
            actor: self.world.jose_actor(),
            body: Value::Null,
        }
    }

    /// A forgotten punch, added by a manager who may not read the time sheets.
    fn add(&self) -> Case {
        Case {
            uri: format!("/employees/{}/time-punches", self.world.jose.id()),
            actor: self.manager(&["time_punch:update"]),
            body: added(at(days_ago(1), "07:58")),
        }
    }

    fn manager(&self, granted: &[&str]) -> Actor {
        user(self.world.company_id, self.world.manager_user, granted)
    }

    async fn send(
        &self,
        actor: &Actor,
        method: Method,
        uri: &str,
        key: Option<Uuid>,
        body: &Value,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(key) = key {
            request = request.header("idempotency-key", key.to_string());
        }
        let mut request = if body.is_null() {
            request.body(Body::empty())
        } else {
            request
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
        }
        .unwrap();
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
        self.send(actor, Method::POST, &case.uri, key, body).await
    }

    async fn saved(&self, case: &Case, key: Option<Uuid>) -> Value {
        let (status, answer) = self.post(case, &case.actor, key, &case.body).await;
        assert_eq!(status, StatusCode::CREATED, "{} {answer}", case.uri);
        answer
    }

    async fn repeated(&self, case: &Case, actor: &Actor, key: Uuid) -> Value {
        let (status, answer) = self.post(case, actor, Some(key), &case.body).await;
        assert_eq!(status, StatusCode::OK, "{} {answer}", case.uri);
        answer
    }

    async fn refused(&self, case: &Case, key: Uuid, body: &Value) -> String {
        let (status, answer) = self.post(case, &case.actor, Some(key), body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert!(answer["data"].is_null());
        answer["error"]["code"].as_str().unwrap().to_string()
    }

    async fn owner_calls(&self, method: Method, uri: &str, body: Value) {
        let owner = owner(self.world.company_id);
        let (status, answer) = self.send(&owner, method, uri, None, &body).await;
        assert!(status.is_success(), "{uri} {status} {answer}");
    }

    async fn change(&self, punch: &Value, moment: DateTime<Utc>) {
        let uri = format!("/time-punches/{}", punch["data"]["id"].as_str().unwrap());
        let body = json!({ "punched_at": moment, "reason": "Horário errado" });
        self.owner_calls(Method::PATCH, &uri, body).await;
    }

    async fn disregard(&self, punch: &Value) {
        let id = punch["data"]["id"].as_str().unwrap();
        let uri = format!("/time-punches/{id}/disregard");
        self.owner_calls(
            Method::POST,
            &uri,
            json!({ "reason": "Marcação em duplicidade" }),
        )
        .await;
    }

    async fn execute(&self, sql: &'static str) {
        sqlx::query(sql).execute(&self.pool).await.unwrap();
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    async fn keys(&self) -> i64 {
        self.count("SELECT count(*) FROM staff.write_idempotency")
            .await
    }

    async fn punches(&self) -> i64 {
        self.count("SELECT count(*) FROM staff.time_punches").await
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
        sqlx::query("LOCK TABLE staff.write_idempotency IN SHARE MODE")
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
                tokio::time::sleep(Wait::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Wait::from_secs(10), waiting)
            .await
            .unwrap();
    }

    /// Sends two bodies with one key, both waiting at the claim.
    async fn at_once(&self, case: &Case, second: &Value) -> [(StatusCode, Value); 2] {
        let key = Some(Uuid::now_v7());
        let held = self.hold_claims().await;
        let (first, second, ()) = tokio::join!(
            self.post(case, &case.actor, key, &case.body),
            self.post(case, &case.actor, key, second),
            async {
                self.until_two_wait().await;
                held.rollback().await.unwrap();
            }
        );
        let mut answers = [first, second];
        answers.sort_by_key(|(status, _)| *status);
        answers
    }

    /// The employee's own punch when the server's clock reads `now`.
    async fn punch_at(
        &self,
        now: DateTime<Utc>,
        key: Uuid,
    ) -> Result<RegisterOwnPunchResponse, UseCaseError> {
        RegisterOwnPunchUseCase::new(
            Arc::new(PgEmployeeRepository::new(self.pool.clone())),
            Arc::new(PgTimePunchRepository::new(self.pool.clone())),
            Arc::new(PgTimeSheetClosingRepository::new(self.pool.clone())),
            Arc::new(FixedClock(now)),
        )
        .handle(
            &self.world.jose_actor(),
            RegisterOwnPunchRequest {
                last_punch_id: None,
                role: None,
                retry: Some(RequestKey {
                    key,
                    request_hash: "a".repeat(64),
                }),
            },
        )
        .await
    }
}

fn added(moment: DateTime<Utc>) -> Value {
    json!({ "punched_at": moment, "reason": "Esqueceu de bater a entrada" })
}

/// The punch of an answer, but each `created_at`: the first answer has more digits than the
/// database keeps.
fn record(answer: &Value) -> Value {
    let mut data = answer["data"].clone();
    data.as_object_mut().unwrap().remove("created_at");
    if let Some(adjustments) = data["adjustments"].as_array_mut() {
        for adjustment in adjustments {
            adjustment.as_object_mut().unwrap().remove("created_at");
        }
    }
    data
}

#[sqlx::test(migrations = false)]
async fn two_equal_requests_at_once_save_one_punch(pool: PgPool) {
    let http = Http::new(&pool).await;
    let mut own = http.own();
    own.body = json!({ "last_punch_id": null });
    for (case, adjustments) in [(own, 0), (http.add(), 1)] {
        let before = http.written().await;

        let [replayed, saved] = http.at_once(&case, &case.body).await;

        assert_eq!(
            (replayed.0, saved.0),
            (StatusCode::OK, StatusCode::CREATED),
            "{} {}",
            replayed.1,
            saved.1
        );
        assert_eq!(record(&replayed.1), record(&saved.1));
        assert_eq!(
            http.written().await,
            [before[0] + 1, before[1] + adjustments, before[2] + 1]
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_repeated_request_answers_the_same_punch_and_saves_nothing(pool: PgPool) {
    let http = Http::new(&pool).await;
    for case in [http.own(), http.add()] {
        let key = Uuid::now_v7();
        let saved = http.saved(&case, Some(key)).await;
        let before = http.written().await;

        let again = http.repeated(&case, &case.actor, key).await;

        assert_eq!(record(&again), record(&saved));
        assert_eq!(http.written().await, before);
    }
}

#[sqlx::test(migrations = false)]
async fn a_late_retry_keeps_the_time_of_the_punch_it_repeats(pool: PgPool) {
    let http = Http::new(&pool).await;
    let day = days_ago(1);
    let (morning, noon) = (Uuid::now_v7(), Uuid::now_v7());
    let first = http.punch_at(at(day, "08:00"), morning).await.unwrap();

    let soon = http.punch_at(at(day, "08:07"), morning).await.unwrap();
    http.punch_at(at(day, "12:00"), noon).await.unwrap();
    let later = http.punch_at(at(day, "12:05"), morning).await.unwrap();

    for again in [soon, later] {
        assert!(again.replayed);
        assert_eq!(again.data.id(), first.data.id());
        assert_eq!(again.data.punched_at(), at(day, "08:00"));
        assert_eq!(again.role, PunchRole::Entrada);
    }
    assert_eq!(http.punches().await, 2);
}

#[sqlx::test(migrations = false)]
async fn a_late_retry_of_a_punch_never_saved_takes_the_time_it_arrives(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (day, key) = (days_ago(1), Uuid::now_v7());
    http.execute("ALTER TABLE outbox.events ADD CONSTRAINT refused CHECK (false) NOT VALID")
        .await;
    assert!(http.punch_at(at(day, "08:00"), key).await.is_err());
    assert_eq!((http.punches().await, http.keys().await), (0, 0));
    http.execute("ALTER TABLE outbox.events DROP CONSTRAINT refused")
        .await;

    let saved = http.punch_at(at(day, "08:07"), key).await.unwrap();

    assert!(!saved.replayed);
    assert_eq!(saved.data.punched_at(), at(day, "08:07"));
    assert_eq!(http.punches().await, 1);
}

#[sqlx::test(migrations = false)]
async fn two_keys_a_few_minutes_apart_are_two_punches(pool: PgPool) {
    let http = Http::new(&pool).await;
    let day = days_ago(1);

    let first = http.punch_at(at(day, "08:00"), Uuid::now_v7()).await;
    let second = http.punch_at(at(day, "08:03"), Uuid::now_v7()).await;

    let (first, second) = (first.unwrap(), second.unwrap());
    assert_ne!(first.data.id(), second.data.id());
    assert_eq!(second.data.punched_at(), at(day, "08:03"));
    assert_eq!(
        (first.role, second.role),
        (PunchRole::Entrada, PunchRole::Saida)
    );
}

#[sqlx::test(migrations = false)]
async fn a_key_with_another_request_is_refused_also_while_the_first_is_in_flight(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (case, key) = (http.add(), Uuid::now_v7());
    let other = added(at(days_ago(1), "08:10"));
    let of_maria = Case {
        uri: format!("/employees/{}/time-punches", http.world.maria.id()),
        ..http.add()
    };
    http.saved(&case, Some(key)).await;
    let before = http.written().await;

    let another_body = http.refused(&case, key, &other).await;
    let another_employee = http.refused(&of_maria, key, &case.body).await;

    assert_eq!(another_body, "idempotency_key_reused");
    assert_eq!(another_employee, "idempotency_key_reused");
    assert_eq!(http.written().await, before);

    let [saved, refused] = http.at_once(&case, &other).await;

    assert_eq!(saved.0, StatusCode::CREATED, "{}", saved.1);
    assert_eq!(refused.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.1["error"]["code"], "idempotency_key_reused");
}

#[sqlx::test(migrations = false)]
async fn an_own_punchs_retry_answers_it_whatever_last_punch_it_brings_and_a_malformed_key_is_refused(
    pool: PgPool,
) {
    let http = Http::new(&pool).await;
    let mut case = http.own();
    case.body = json!({ "last_punch_id": null });
    let key = Uuid::now_v7();
    let saved = http.saved(&case, Some(key)).await;

    let same = http.repeated(&case, &case.actor, key).await;
    let body = json!({ "last_punch_id": saved["data"]["id"] });
    let (status, again) = http.post(&case, &case.actor, Some(key), &body).await;
    let mut malformed = Request::post("/time-punches")
        .header("idempotency-key", "ponto-1")
        .body(Body::empty())
        .unwrap();
    malformed.extensions_mut().insert(case.actor.clone());
    let malformed = http.router.clone().oneshot(malformed).await.unwrap();

    assert_eq!(same["data"], saved["data"]);
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["data"], saved["data"]);
    assert_eq!(malformed.status(), StatusCode::BAD_REQUEST);
    assert_eq!(http.punches().await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_punch_refused_for_its_last_one_leaves_its_key_free(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = http.own();
    let first = http.saved(&case, None).await;
    let key = Uuid::now_v7();

    let (status, refused) = http
        .post(
            &case,
            &case.actor,
            Some(key),
            &json!({ "last_punch_id": null }),
        )
        .await;
    let keys = http.keys().await;
    let (saved, second) = http
        .post(
            &case,
            &case.actor,
            Some(key),
            &json!({ "last_punch_id": first["data"]["id"] }),
        )
        .await;

    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert_eq!(refused["error"]["code"], "punches_changed");
    assert_eq!(keys, 0);
    assert_eq!(saved, StatusCode::CREATED, "{second}");
    assert_eq!(http.punches().await, 2);
}

#[sqlx::test(migrations = false)]
async fn a_key_is_not_replayed_to_who_may_not_register(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (own, add) = (http.own(), http.add());
    let (own_key, add_key) = (Uuid::now_v7(), Uuid::now_v7());
    http.saved(&own, Some(own_key)).await;
    http.saved(&add, Some(add_key)).await;
    http.execute("UPDATE staff.employees SET terminated_on = '2025-01-31'")
        .await;

    let former = http.refused(&own, own_key, &own.body).await;
    let reader = http.manager(&["time_punch:read"]);
    let (status, answer) = http.post(&add, &reader, Some(add_key), &add.body).await;

    assert_eq!(former, "not_an_employee");
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(answer["data"].is_null());
}

#[sqlx::test(migrations = false)]
async fn a_request_that_rolled_back_leaves_its_key_free(pool: PgPool) {
    let http = Http::new(&pool).await;
    for case in [http.own(), http.add()] {
        let key = Uuid::now_v7();
        let (before, keys) = (http.written().await, http.keys().await);
        http.execute("ALTER TABLE outbox.events ADD CONSTRAINT refused CHECK (false) NOT VALID")
            .await;
        let (failed, answer) = http.post(&case, &case.actor, Some(key), &case.body).await;
        assert!(!failed.is_success(), "{answer}");
        assert_eq!((http.written().await, http.keys().await), (before, keys));
        http.execute("ALTER TABLE outbox.events DROP CONSTRAINT refused")
            .await;

        http.saved(&case, Some(key)).await;

        assert_eq!(http.keys().await, keys + 1);
    }
}

#[sqlx::test(migrations = false)]
async fn without_the_header_equal_requests_are_two_punches(pool: PgPool) {
    let http = Http::new(&pool).await;
    for case in [http.own(), http.add()] {
        let first = http.saved(&case, None).await;
        let second = http.saved(&case, None).await;

        assert_ne!(first["data"]["id"], second["data"]["id"]);
    }
    assert_eq!(http.keys().await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_same_key_of_another_user_or_company_saves_its_own_punch(pool: PgPool) {
    let (http, other) = (Http::new(&pool).await, Http::new(&pool).await);
    let key = Some(Uuid::now_v7());
    let antonio = Case {
        actor: http.world.antonio_actor(),
        ..http.own()
    };
    let elsewhere = Case {
        actor: user(
            other.world.company_id,
            http.world.manager_user,
            &["time_punch:update"],
        ),
        ..other.add()
    };

    http.saved(&http.own(), key).await;
    http.saved(&antonio, key).await;
    http.saved(&http.add(), key).await;
    other.saved(&elsewhere, key).await;

    assert_eq!((http.punches().await, http.keys().await), (4, 4));
}

#[sqlx::test(migrations = false)]
async fn an_added_punch_adjusted_since_is_shown_only_to_who_reads(pool: PgPool) {
    let http = Http::new(&pool).await;
    let case = http.add();
    let (changed, disregarded) = (Uuid::now_v7(), Uuid::now_v7());
    http.change(
        &http.saved(&case, Some(changed)).await,
        at(days_ago(1), "09:15"),
    )
    .await;
    http.disregard(&http.saved(&case, Some(disregarded)).await)
        .await;

    for key in [changed, disregarded] {
        assert_eq!(
            http.refused(&case, key, &case.body).await,
            "idempotency_key_reused"
        );
    }
    let reader = http.manager(&["time_punch:update", "time_punch:read"]);
    let shown = http.repeated(&case, &reader, changed).await;
    let moment: DateTime<Utc> = shown["data"]["punched_at"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(moment, at(days_ago(1), "09:15"));
    assert_eq!(shown["data"]["adjustments"].as_array().unwrap().len(), 2);
    let shown = http.repeated(&case, &reader, disregarded).await;
    assert_eq!(shown["data"]["disregarded"], true);
}

#[sqlx::test(migrations = false)]
async fn an_own_punch_adjusted_since_is_shown_as_it_is_and_a_disregarded_one_refused(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (case, key) = (http.own(), Uuid::now_v7());
    let saved = http.saved(&case, Some(key)).await;
    http.change(&saved, at(days_ago(1), "09:15")).await;

    let shown = http.repeated(&case, &case.actor, key).await;
    http.disregard(&saved).await;
    let refused = http.refused(&case, key, &case.body).await;

    let moment: DateTime<Utc> = shown["data"]["punched_at"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(shown["data"]["id"], saved["data"]["id"]);
    assert_eq!(moment, at(days_ago(1), "09:15"));
    assert_eq!(refused, "idempotency_record_removed");
}

#[sqlx::test(migrations = false)]
async fn an_account_linked_to_another_employee_never_gets_the_first_ones_punch(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (case, key) = (http.own(), Uuid::now_v7());
    http.saved(&case, Some(key)).await;
    for (employee, account) in [
        (http.world.jose.id(), None),
        (http.world.maria.id(), Some(http.world.jose_user)),
    ] {
        sqlx::query("UPDATE staff.employees SET user_id = $2 WHERE id = $1")
            .bind(employee)
            .bind(account)
            .execute(&pool)
            .await
            .unwrap();
    }

    let refused = http.refused(&case, key, &case.body).await;

    assert_eq!(refused, "idempotency_key_reused");
    assert_eq!(http.punches().await, 1);
}

#[sqlx::test(migrations = false)]
async fn an_added_punch_is_replayed_after_its_month_closed(pool: PgPool) {
    let http = Http::new(&pool).await;
    let last_day = Month::of(today()).first_day() - Duration::days(1);
    let (mut case, key) = (http.add(), Uuid::now_v7());
    case.body = added(at(last_day, "07:58"));
    let saved = http.saved(&case, Some(key)).await;
    let mut exit = http.add();
    exit.body = added(at(last_day, "11:30"));
    http.saved(&exit, Some(Uuid::now_v7())).await;
    let uri = format!(
        "/employees/{}/time-sheets/{}/close",
        http.world.jose.id(),
        last_day.format("%Y-%m")
    );
    http.owner_calls(Method::POST, &uri, json!({ "signed_on": today() }))
        .await;

    let again = http.repeated(&case, &case.actor, key).await;
    let refused = http.refused(&case, Uuid::now_v7(), &case.body).await;

    assert_eq!(record(&again), record(&saved));
    assert_eq!(refused, "month_closed");
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_deletes_its_keys_and_counts_them(pool: PgPool) {
    let (http, other) = (Http::new(&pool).await, Http::new(&pool).await);
    http.saved(&http.own(), Some(Uuid::now_v7())).await;
    http.saved(&http.add(), Some(Uuid::now_v7())).await;
    other.saved(&other.own(), Some(Uuid::now_v7())).await;

    let purged = PurgeCompanyDataUseCase::new(Arc::new(PgCompanyDataRepository::new(pool.clone())))
        .handle(
            &system(http.world.company_id),
            PurgeCompanyDataRequest {
                inbox: inbox("staff.CompanyPurged"),
            },
        )
        .await
        .unwrap();

    assert_eq!(purged.data.unwrap().write_idempotency, 2);
    let left: Vec<Uuid> = sqlx::query_scalar("SELECT company_id FROM staff.write_idempotency")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(left, [other.world.company_id]);
}

#[sqlx::test(migrations = false)]
async fn the_migration_goes_down_and_up_and_keeps_the_punches(pool: PgPool) {
    let http = Http::new(&pool).await;
    let (case, key) = (http.add(), Uuid::now_v7());
    http.saved(&case, Some(key)).await;
    let before = http.written().await;

    sqlx::migrate!().undo(&pool, VERSION - 1).await.unwrap();
    assert_eq!(
        http.count("SELECT count(to_regclass('staff.write_idempotency'))")
            .await,
        0
    );
    assert_eq!(http.written().await, before);

    crate::migrate(&pool).await.unwrap();
    http.saved(&case, Some(key)).await;
    http.repeated(&case, &case.actor, key).await;
}
