use std::collections::{BTreeSet, HashSet};

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use chrono::{Duration, Utc};
use serde_json::{Value, json};
use shared_kernel::{Actor, AssistantReach, Caller, CallerKind};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::*;

mod absence;
mod time_clock;
mod work_schedule;
use crate::application::ports::fakes::cost_center_directory::FakeCostCenterDirectory;
use crate::application::ports::fakes::time_clock_limits::FakeTimeClockLimits;
use crate::application::ports::finance_directory::{
    DirectoryCategory, DirectorySalaryPayment, FinanceDirectory,
};
use crate::application::usecases::fixtures::{World, at, date, days_ago};
use crate::enterprise::entities::time_punch::{RoleChoice, TimePunch, TimePunchRecord};
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::pairing::PunchRole;
use crate::enterprise::value_objects::punch_origin::PunchOrigin;
use crate::infra::database::testing::{action, actions, migrate};

/// The finance directory of tests that never reach a salary read: every read fails.
struct UnwiredFinanceDirectory;

#[async_trait::async_trait]
impl FinanceDirectory for UnwiredFinanceDirectory {
    async fn categories(
        &self,
        _company_id: Uuid,
        _ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, DirectoryCategory>, shared_kernel::UseCaseError>
    {
        Err(unwired())
    }

    async fn salary_payment_months(
        &self,
        _company_id: Uuid,
        _partner_ids: &[Uuid],
        _months: &[chrono::NaiveDate],
    ) -> Result<HashSet<(Uuid, chrono::NaiveDate)>, shared_kernel::UseCaseError> {
        Err(unwired())
    }

    async fn salary_payments_since(
        &self,
        _company_id: Uuid,
        _partner_id: Uuid,
        _from_reference_month: chrono::NaiveDate,
    ) -> Result<Vec<crate::DirectoryPaidSalary>, shared_kernel::UseCaseError> {
        Err(unwired())
    }

    async fn salary_payments(
        &self,
        _company_id: Uuid,
        _launch_ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, DirectorySalaryPayment>, shared_kernel::UseCaseError>
    {
        Err(unwired())
    }
}

fn unwired() -> shared_kernel::UseCaseError {
    shared_kernel::UseCaseError::Gateway {
        service: "finance",
        source: "the finance directory is not wired".into(),
    }
}

fn router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    memberships: Arc<dyn MembershipDirectory>,
    companies: Arc<dyn CompanyDirectory>,
) -> Router {
    router_with_finance(
        pool,
        partners,
        memberships,
        companies,
        Arc::new(UnwiredFinanceDirectory),
        Arc::new(FakeCostCenterDirectory::default()),
        Arc::new(FakeTimeClockLimits::default()),
    )
}

enum As {
    Owner,
    Member(&'static [&'static str]),
    Key(&'static [&'static str]),
    Assistant(&'static [&'static str]),
    User(Uuid),
    Stranger,
}

struct Api {
    router: Router,
    world: World,
    pool: PgPool,
    owner_id: Uuid,
}

async fn api(pool: &PgPool) -> Api {
    migrate(pool).await;
    let world = World::new();
    let employees = PgEmployeeRepository::new(pool.clone());
    for employee in [&world.jose, &world.maria, &world.antonio] {
        employees
            .register(employee, &action(employee.id()))
            .await
            .unwrap();
    }
    Api {
        router: router(
            pool.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
            Arc::new(world.companies()),
        ),
        world,
        pool: pool.clone(),
        owner_id: Uuid::now_v7(),
    }
}

impl Api {
    async fn call(
        &self,
        who: As,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        let granted = |values: &[&str]| -> BTreeSet<String> {
            values.iter().map(|value| value.to_string()).collect()
        };
        let company_id = self.world.company_id;
        let (caller, actor) = match who {
            As::Owner => (
                Caller::new(None, CallerKind::User(self.owner_id)),
                Actor::user(None, self.owner_id, company_id, true, BTreeSet::new()),
            ),
            As::Member(permissions) => {
                let user_id = self.world.manager_user;
                (
                    Caller::new(None, CallerKind::User(user_id)),
                    Actor::user(None, user_id, company_id, false, granted(permissions)),
                )
            }
            As::Assistant(permissions) => {
                let (user_id, connection_id) = (self.world.manager_user, Uuid::now_v7());
                (
                    Caller::new(None, CallerKind::User(user_id))
                        .with_assistant_connection(connection_id),
                    Actor::assistant(
                        None,
                        user_id,
                        company_id,
                        false,
                        granted(permissions),
                        AssistantReach::Member,
                        connection_id,
                    ),
                )
            }
            As::Key(permissions) => {
                let key_id = Uuid::now_v7();
                (
                    Caller::new(None, CallerKind::Integration(key_id)),
                    Actor::integration(None, key_id, company_id, granted(permissions)),
                )
            }
            As::User(user_id) => (
                Caller::new(None, CallerKind::User(user_id)),
                Actor::user(None, user_id, company_id, false, BTreeSet::new()),
            ),
            As::Stranger => (
                Caller::new(None, CallerKind::User(self.owner_id)),
                Actor::user(None, self.owner_id, Uuid::now_v7(), true, BTreeSet::new()),
            ),
        };
        request.extensions_mut().insert(caller);
        request.extensions_mut().insert(actor);
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn owner(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.call(As::Owner, method, uri, body).await
    }

    async fn store_punch(&self, employee_id: Uuid, moment: chrono::DateTime<Utc>) -> Uuid {
        self.store_punch_choosing(employee_id, moment, None).await
    }

    async fn store_punch_choosing(
        &self,
        employee_id: Uuid,
        moment: chrono::DateTime<Utc>,
        role: Option<PunchRole>,
    ) -> Uuid {
        let punch = TimePunch::restore(TimePunchRecord {
            id: Uuid::now_v7(),
            company_id: self.world.company_id,
            employee_id,
            punched_at: moment,
            origin: PunchOrigin::Employee,
            disregarded: false,
            choice: role.map(|role| RoleChoice { role, check: None }),
            version: 1,
            created_at: moment,
        })
        .unwrap();
        PgTimePunchRepository::new(self.pool.clone())
            .register(&punch, None, None, None, &action(punch.id()))
            .await
            .unwrap();
        punch.id()
    }
}

#[sqlx::test(migrations = false)]
async fn an_employee_picks_the_role_and_the_manager_checks_it(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    api.store_punch(jose, Utc::now() - Duration::hours(3)).await;

    let (status, saved) = api
        .call(
            As::User(api.world.jose_user),
            Method::POST,
            "/time-punches",
            Some(json!({ "role": "entrada" })),
        )
        .await;
    let id = saved["data"]["id"].as_str().unwrap().to_string();
    let uri = format!("/time-punches/{id}/check-role");
    let (no_reason, refused) = api
        .owner(Method::POST, &uri, Some(json!({ "accept": false })))
        .await;
    let (checked, punch) = api
        .owner(
            Method::POST,
            &uri,
            Some(json!({ "accept": false, "reason": "Era a saída" })),
        )
        .await;

    assert_eq!(status, StatusCode::CREATED, "{saved}");
    assert_eq!(saved["data"]["role"], "entrada");
    assert_eq!(no_reason, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused["error"]["field"], "reason");
    assert_eq!(checked, StatusCode::OK, "{punch}");
    assert_eq!(punch["data"]["chosen_role"], "entrada");
    assert_eq!(punch["data"]["role_check"]["accepted"], false);
    assert_eq!(punch["data"]["role_check"]["reason"], "Era a saída");
}

fn last_month() -> Month {
    Month::of(Month::of(days_ago(0)).first_day() - Duration::days(1))
}

#[sqlx::test(migrations = false)]
async fn the_answers_tell_a_linked_owner_and_are_null_without_an_account(pool: PgPool) {
    let api = api(&pool).await;
    let world = &api.world;
    let memberships =
        world
            .memberships()
            .owner_since(world.company_id, world.jose_user, date("2026-03-02"));
    let api = Api {
        router: router(
            pool.clone(),
            Arc::new(world.partners()),
            Arc::new(memberships),
            Arc::new(world.companies()),
        ),
        ..api
    };
    let (jose, maria) = (api.world.jose.id(), api.world.maria.id());

    let (_, list) = api.owner(Method::GET, "/employees", None).await;
    let listed = |id: Uuid| {
        list["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == json!(id))
            .unwrap()
            .clone()
    };
    let mut linked = vec![listed(jose)];
    let mut unlinked = vec![listed(maria)];
    for (id, answers) in [(jose, &mut linked), (maria, &mut unlinked)] {
        let (_, one) = api
            .call(
                As::Member(&["employee:read"]),
                Method::GET,
                &format!("/employees/{id}"),
                None,
            )
            .await;
        let (status, terminated) = api
            .owner(
                Method::POST,
                &format!("/employees/{id}/terminate"),
                Some(json!({ "terminated_on": days_ago(0) })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{terminated}");
        answers.extend([one["data"].clone(), terminated["data"].clone()]);
    }

    for answer in linked {
        assert_eq!(answer["user_is_owner"], json!(true), "{answer}");
        assert_eq!(answer["user_member_since"], json!("2026-03-02"));
    }
    for answer in unlinked {
        let fields = answer.as_object().unwrap();
        for field in [
            "user_id",
            "user_is_owner",
            "user_member_since",
            "user_rehired",
        ] {
            assert_eq!(fields.get(field), Some(&Value::Null), "{field}: {answer}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_terminated_employee_with_another_record_of_the_account_is_told_as_rehired(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    let read = async || {
        let (_, one) = api
            .owner(Method::GET, &format!("/employees/{jose}"), None)
            .await;
        let (_, list) = api.owner(Method::GET, "/employees?status=all", None).await;
        let listed = list["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == json!(jose))
            .unwrap()["user_rehired"]
            .clone();
        assert_eq!(one["data"]["user_rehired"], listed);
        listed
    };
    assert_eq!(read().await, json!(false));

    let (_, terminated) = api
        .owner(
            Method::POST,
            &format!("/employees/{jose}/terminate"),
            Some(json!({ "terminated_on": days_ago(0) })),
        )
        .await;
    assert_eq!(terminated["data"]["user_rehired"], json!(false));
    let (status, another) = api
        .owner(
            Method::POST,
            "/employees",
            Some(json!({
                "partner_id": api.world.cassio_partner,
                "kind": "day_laborer",
                "job_title": "Consultor",
                "admitted_on": days_ago(0),
                "user_id": api.world.jose_user
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{another}");
    assert_eq!(another["data"]["user_rehired"], json!(false));
    assert_eq!(read().await, json!(true));

    let id = another["data"]["id"].as_str().unwrap();
    let (status, _) = api
        .owner(Method::DELETE, &format!("/employees/{id}"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(read().await, json!(false));
}

#[sqlx::test(migrations = false)]
async fn a_change_of_kind_ends_one_record_and_opens_the_other_with_the_same_account(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    let uri = format!("/employees/{jose}/change-kind");
    let body = json!({ "kind": "day_laborer", "starts_on": days_ago(0) });

    let (denied, _) = api
        .call(
            As::Member(&["employee:update"]),
            Method::POST,
            &uri,
            Some(body.clone()),
        )
        .await;
    let (status, started) = api.owner(Method::POST, &uri, Some(body)).await;
    let (_, ended) = api
        .owner(Method::GET, &format!("/employees/{jose}"), None)
        .await;

    assert_eq!(denied, StatusCode::FORBIDDEN);
    assert_eq!(status, StatusCode::CREATED, "{started}");
    assert_eq!(started["data"]["kind"], "day_laborer");
    assert_eq!(started["data"]["user_id"], json!(api.world.jose_user));
    assert_eq!(started["data"]["admitted_on"], json!(days_ago(0)));
    assert!(started["data"]["launched_months"].is_array());
    assert_eq!(ended["data"]["terminated_on"], json!(days_ago(1)));
    assert_eq!(ended["data"]["user_rehired"], json!(true));
}

#[sqlx::test(migrations = false)]
async fn the_manager_registers_lists_changes_and_terminates_an_employee(pool: PgPool) {
    let api = api(&pool).await;
    let (status, created) = api
        .owner(
            Method::POST,
            "/employees",
            Some(json!({
                "partner_id": api.world.cassio_partner,
                "kind": "day_laborer",
                "job_title": " Colheita ",
                "admitted_on": "2026-05-05",
                "user_id": api.world.manager_user
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let data = &created["data"];
    assert_eq!(data["partner_name"], "Cassio Pereira");
    assert_eq!(data["partner_document"], "28625587887");
    assert_eq!(data["kind"], "day_laborer");
    assert_eq!(data["status"], "active");
    assert_eq!(data["job_title"], "Colheita");
    assert_eq!(data["user_phone"], "14977777777");
    assert_eq!(data["user_is_member"], true);
    assert_eq!(data["user_is_owner"], false);
    assert_eq!(data["user_member_since"], "2026-01-02");
    let id = data["id"].as_str().unwrap();

    let (_, diaristas) = api
        .owner(Method::GET, "/employees?kind=day_laborer", None)
        .await;
    let (kind_change, _) = api
        .owner(
            Method::PATCH,
            &format!("/employees/{id}"),
            Some(json!({ "kind": "registered" })),
        )
        .await;
    let (stale, _) = api
        .owner(
            Method::PATCH,
            &format!("/employees/{id}"),
            Some(json!({ "notes": "Turno da noite", "version": 9 })),
        )
        .await;
    let (changed, updated) = api
        .owner(
            Method::PATCH,
            &format!("/employees/{id}"),
            Some(json!({ "notes": "Turno da noite", "version": 1 })),
        )
        .await;
    let (terminated, ended) = api
        .owner(
            Method::POST,
            &format!("/employees/{id}/terminate"),
            Some(json!({ "terminated_on": "2026-05-31" })),
        )
        .await;
    let (before_admission, refused) = api
        .owner(
            Method::POST,
            &format!("/employees/{id}/terminate"),
            Some(json!({ "terminated_on": "2026-05-01" })),
        )
        .await;
    let (_, active) = api.owner(Method::GET, "/employees", None).await;
    let (_, gone) = api
        .owner(Method::GET, "/employees?status=terminated", None)
        .await;
    let (_, duplicate) = api
        .owner(
            Method::POST,
            "/employees",
            Some(json!({
                "partner_id": api.world.jose.partner_id(),
                "kind": "day_laborer",
                "job_title": "Operador",
                "admitted_on": "2026-05-05"
            })),
        )
        .await;
    let (missing, invalid) = api
        .owner(
            Method::POST,
            "/employees",
            Some(json!({ "partner_id": api.world.cassio_partner, "kind": "day_laborer" })),
        )
        .await;

    assert_eq!(diaristas["meta"]["total"], 2);
    assert_eq!(kind_change, StatusCode::BAD_REQUEST);
    assert_eq!(stale, StatusCode::CONFLICT);
    assert_eq!(changed, StatusCode::OK);
    assert_eq!(updated["data"]["notes"], "Turno da noite");
    assert_eq!(updated["data"]["version"], 2);
    assert_eq!(terminated, StatusCode::OK);
    assert_eq!(ended["data"]["status"], "terminated");
    assert_eq!(ended["data"]["user_id"], json!(api.world.manager_user));
    assert_eq!(before_admission, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused["error"]["field"], "terminated_on");
    assert_eq!(
        refused["error"]["message"],
        "O desligamento não pode ser antes da admissão nem da última marcação de ponto."
    );
    assert_eq!(active["meta"]["total"], 3);
    assert_eq!(gone["data"][0]["id"], json!(id));
    assert_eq!(duplicate["error"]["code"], "employee_exists");
    assert_eq!(missing, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(invalid["error"]["field"], "job_title");
    let records = actions(&pool, "staff.employee.register").await;
    assert_eq!(records.len(), 1);
    assert_eq!(
        records[0]["personal_fields"],
        json!(["/job_title", "/notes"])
    );
}

#[sqlx::test(migrations = false)]
async fn the_employee_sees_his_own_record_and_nobody_elses(pool: PgPool) {
    let api = api(&pool).await;
    let jose = As::User(api.world.jose_user);
    sqlx::query("UPDATE staff.employees SET notes = 'Turno da noite' WHERE id = $1")
        .bind(api.world.jose.id())
        .execute(&pool)
        .await
        .unwrap();

    let (status, own) = api.call(jose, Method::GET, "/employees/me", None).await;
    let (other, _) = api
        .call(
            As::User(api.world.jose_user),
            Method::GET,
            &format!("/employees/{}", api.world.maria.id()),
            None,
        )
        .await;
    let (listing, _) = api
        .call(
            As::User(api.world.jose_user),
            Method::GET,
            "/employees",
            None,
        )
        .await;
    let (key, _) = api
        .call(
            As::Key(&["employee:read"]),
            Method::GET,
            "/employees/me",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{own}");
    assert_eq!(own["data"]["id"], json!(api.world.jose.id()));
    assert_eq!(own["data"]["partner_name"], "José da Silva");
    assert_eq!(own["data"]["job_title"], "Operador de secador");
    assert_eq!(own["data"].get("notes"), Some(&Value::Null));
    assert_eq!(other, StatusCode::NOT_FOUND);
    assert_eq!(listing, StatusCode::FORBIDDEN);
    assert_eq!(key, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = false)]
async fn before_his_admission_the_employee_learns_the_date_and_cannot_punch(pool: PgPool) {
    let api = api(&pool).await;
    let admitted_on = Utc::now().date_naive() + Duration::days(12);
    sqlx::query("UPDATE staff.employees SET admitted_on = $1 WHERE id = $2")
        .bind(admitted_on)
        .bind(api.world.jose.id())
        .execute(&pool)
        .await
        .unwrap();

    let (status, own) = api
        .call(
            As::User(api.world.jose_user),
            Method::GET,
            "/employees/me",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(own["error"]["code"], "not_admitted_yet");
    assert_eq!(
        own["error"]["message"],
        format!("Seu ponto começa em {}.", admitted_on.format("%d/%m/%Y"))
    );
    assert_eq!(api.tap(None).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    sqlx::query("UPDATE staff.employees SET deleted_at = now() WHERE id = $1")
        .bind(api.world.jose.id())
        .execute(&pool)
        .await
        .unwrap();
    let (removed, _) = api
        .call(
            As::User(api.world.jose_user),
            Method::GET,
            "/employees/me",
            None,
        )
        .await;
    assert_eq!(removed, StatusCode::NOT_FOUND);
}

impl Api {
    async fn last_punch(&self) -> Value {
        let month = Month::of(days_ago(0)).label();
        let (status, sheet) = self
            .call(
                As::User(self.world.jose_user),
                Method::GET,
                &format!("/employees/me/time-sheets/{month}"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{sheet}");
        assert!(
            sheet["meta"]
                .as_object()
                .unwrap()
                .contains_key("last_punch_id")
        );
        sheet["meta"]["last_punch_id"].clone()
    }

    async fn tap(&self, body: Option<Value>) -> (StatusCode, Value) {
        self.call(
            As::User(self.world.jose_user),
            Method::POST,
            "/time-punches",
            body,
        )
        .await
    }

    async fn tap_after(&self, last_punch_id: &Value) -> (StatusCode, Value) {
        self.tap(Some(json!({ "last_punch_id": last_punch_id })))
            .await
    }

    async fn disregard(&self, punch: Uuid) {
        let (status, body) = self
            .owner(
                Method::POST,
                &format!("/time-punches/{punch}/disregard"),
                Some(json!({ "reason": "Duplicada" })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn punches_saved(&self) -> usize {
        actions(&self.pool, "staff.time_punch.register").await.len()
    }
}

#[sqlx::test(migrations = false)]
async fn a_punch_sent_from_the_last_reading_is_saved_and_a_repeated_one_is_refused(pool: PgPool) {
    let api = api(&pool).await;
    let none = api.last_punch().await;
    assert_eq!(none, Value::Null);

    let (first, saved) = api.tap_after(&none).await;
    let (repeated, refused) = api.tap_after(&none).await;

    assert_eq!(first, StatusCode::CREATED, "{saved}");
    assert_eq!(repeated, StatusCode::CONFLICT);
    assert_eq!(refused["error"]["code"], "punches_changed");
    assert_eq!(api.punches_saved().await, 1);
    let last = api.last_punch().await;
    assert_eq!(last, saved["data"]["id"]);
    assert_eq!(api.tap_after(&last).await.0, StatusCode::CREATED);
}

#[sqlx::test(migrations = false)]
async fn a_punch_without_the_last_one_is_not_checked_and_a_malformed_body_is_refused(pool: PgPool) {
    let api = api(&pool).await;

    for body in [None, Some(json!({})), Some(Value::Null)] {
        assert_eq!(api.tap(body).await.0, StatusCode::CREATED);
    }
    assert_eq!(
        api.tap(Some(json!({ "last_punch": null }))).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        api.tap(Some(json!({ "last_punch_id": "x" }))).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(api.punches_saved().await, 3);
}

#[sqlx::test(migrations = false)]
async fn the_first_punch_of_the_month_answers_to_the_last_of_an_earlier_one(pool: PgPool) {
    let api = api(&pool).await;
    let old = api
        .store_punch(api.world.jose.id(), Utc::now() - Duration::days(40))
        .await;

    let last = api.last_punch().await;

    assert_eq!(last, json!(old));
    assert_eq!(api.tap_after(&last).await.0, StatusCode::CREATED);
}

#[sqlx::test(migrations = false)]
async fn a_saida_after_midnight_answers_to_the_entrada_of_the_day_before(pool: PgPool) {
    let api = api(&pool).await;
    let entrada = api
        .store_punch(api.world.jose.id(), Utc::now() - Duration::hours(23))
        .await;

    let last = api.last_punch().await;
    let (status, saida) = api.tap_after(&last).await;

    assert_eq!(last, json!(entrada));
    assert_eq!(status, StatusCode::CREATED, "{saida}");
    assert_eq!(saida["data"]["role"], "saida");
}

#[sqlx::test(migrations = false)]
async fn a_disregarded_punch_is_never_the_last_one(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    let kept = api.store_punch(jose, Utc::now() - Duration::hours(2)).await;
    let disregarded = api.store_punch(jose, Utc::now() - Duration::hours(1)).await;
    api.disregard(disregarded).await;

    let last = api.last_punch().await;

    assert_eq!(last, json!(kept));
    assert_eq!(api.tap_after(&last).await.0, StatusCode::CREATED);
}

#[sqlx::test(migrations = false)]
async fn a_managers_adjustment_after_the_reading_refuses_the_tap_until_the_next_reading(
    pool: PgPool,
) {
    let api = api(&pool).await;
    let punch = api
        .store_punch(api.world.jose.id(), Utc::now() - Duration::hours(2))
        .await;
    let last = api.last_punch().await;
    api.disregard(punch).await;

    let (status, refused) = api.tap_after(&last).await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["error"]["code"], "punches_changed");
    assert_eq!(
        refused["error"]["message"],
        "Seus pontos mudaram. Confira a lista antes de registrar de novo."
    );
    assert_eq!(api.punches_saved().await, 0);
    let last = api.last_punch().await;
    assert_eq!(api.tap_after(&last).await.0, StatusCode::CREATED);
}

#[sqlx::test(migrations = false)]
async fn a_managers_later_punch_after_the_reading_refuses_the_tap(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    api.store_punch(jose, Utc::now() - Duration::hours(2)).await;
    let last = api.last_punch().await;
    let (added, body) = api
        .owner(
            Method::POST,
            &format!("/employees/{jose}/time-punches"),
            Some(json!({
                "punched_at": Utc::now() - Duration::hours(1),
                "reason": "Esqueceu de bater",
            })),
        )
        .await;
    assert_eq!(added, StatusCode::CREATED, "{body}");

    let (status, refused) = api.tap_after(&last).await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["error"]["code"], "punches_changed");
    assert_eq!(api.punches_saved().await, 1);
}

#[sqlx::test(migrations = false)]
async fn another_employees_punch_after_the_reading_never_refuses_the_tap(pool: PgPool) {
    let api = api(&pool).await;
    api.store_punch(api.world.jose.id(), Utc::now() - Duration::hours(2))
        .await;
    let last = api.last_punch().await;
    let (other, body) = api
        .call(
            As::User(api.world.antonio_user),
            Method::POST,
            "/time-punches",
            None,
        )
        .await;
    assert_eq!(other, StatusCode::CREATED, "{body}");

    assert_eq!(api.tap_after(&last).await.0, StatusCode::CREATED);
}

#[sqlx::test(migrations = false)]
async fn of_two_taps_at_once_from_the_same_reading_only_one_is_saved(pool: PgPool) {
    let api = api(&pool).await;
    let last = api.last_punch().await;

    let (first, second) = tokio::join!(api.tap_after(&last), api.tap_after(&last));

    let mut statuses = [first.0, second.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::CREATED, StatusCode::CONFLICT]);
    assert_eq!(api.punches_saved().await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_employee_punches_and_reads_his_punches_and_sheet(pool: PgPool) {
    let api = api(&pool).await;
    let before = Utc::now() - Duration::seconds(1);

    let (first, entrada) = api
        .call(
            As::User(api.world.jose_user),
            Method::POST,
            "/time-punches",
            None,
        )
        .await;
    let (_, saida) = api
        .call(
            As::User(api.world.jose_user),
            Method::POST,
            "/time-punches",
            None,
        )
        .await;
    let (_, punches) = api
        .call(
            As::User(api.world.jose_user),
            Method::GET,
            "/employees/me/time-punches",
            None,
        )
        .await;
    let month = Month::of(days_ago(0)).label();
    let (sheet_status, sheet) = api
        .call(
            As::User(api.world.jose_user),
            Method::GET,
            &format!("/employees/me/time-sheets/{month}"),
            None,
        )
        .await;
    let (manager_status, _) = api
        .call(As::Member(&[]), Method::POST, "/time-punches", None)
        .await;
    let (forbidden, _) = api
        .call(
            As::User(api.world.jose_user),
            Method::GET,
            &format!("/employees/{}/time-sheets/{month}", api.world.maria.id()),
            None,
        )
        .await;

    assert_eq!(first, StatusCode::CREATED, "{entrada}");
    assert_eq!(entrada["data"]["role"], "entrada");
    assert_eq!(saida["data"]["role"], "saida");
    let punched_at: chrono::DateTime<Utc> = entrada["data"]["punched_at"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(punched_at >= before);
    assert_eq!(punches["meta"]["total"], 2);
    assert!(punches["meta"]["server_time"].is_string());
    assert_eq!(sheet_status, StatusCode::OK, "{sheet}");
    assert!(sheet["meta"]["server_time"].is_string());
    assert_eq!(sheet["data"]["employee_kind"], "registered");
    assert_eq!(sheet["data"]["company_name"], "Cerealista Magno");
    assert_eq!(sheet["data"]["employee_document"], "52998224725");
    assert_eq!(sheet["data"]["days_with_punches"], 1);
    assert_eq!(sheet["data"]["roles_to_check_refuse"], json!(true));
    assert_eq!(manager_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(forbidden, StatusCode::NOT_FOUND);
    assert_eq!(actions(&pool, "staff.time_punch.register").await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_picked_role_holds_the_month_until_it_is_checked_even_of_a_former_employee(pool: PgPool) {
    let api = api(&pool).await;
    let day = last_month().first_day() + Duration::days(9);
    let (jose, maria) = (api.world.jose.id(), api.world.maria.id());
    let (left, former) = api
        .owner(
            Method::POST,
            &format!("/employees/{maria}/terminate"),
            Some(json!({ "terminated_on": day })),
        )
        .await;
    assert_eq!(left, StatusCode::OK, "{former}");

    for (closed_before, employee) in [jose, maria].into_iter().enumerate() {
        let picked = api
            .store_punch_choosing(employee, at(day, "07:00"), Some(PunchRole::Entrada))
            .await;
        api.store_punch(employee, at(day, "11:00")).await;
        let uri = format!(
            "/employees/{employee}/time-sheets/{}/close",
            last_month().label()
        );
        let close = async || {
            api.call(
                As::Member(&["time_punch:update"]),
                Method::POST,
                &uri,
                Some(json!({ "signed_on": days_ago(0), "confirm_roles_to_check": true })),
            )
            .await
        };

        let (refused, error) = close().await;
        let closings = actions(&pool, "staff.time_sheet_closing.register").await;
        let (checked, punch) = api
            .call(
                As::Member(&["time_punch:update"]),
                Method::POST,
                &format!("/time-punches/{picked}/check-role"),
                Some(json!({ "accept": true })),
            )
            .await;
        let (closed, closing) = close().await;

        assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
        assert_eq!(error["error"]["code"], "roles_to_check_unconfirmed");
        assert_eq!(closings.len(), closed_before);
        assert_eq!(checked, StatusCode::OK, "{punch}");
        assert_eq!(closed, StatusCode::OK, "{closing}");
        assert_eq!(closing["data"]["month"], last_month().label());
    }
}

#[sqlx::test(migrations = false)]
async fn the_manager_fixes_a_forgotten_saida_and_closes_the_month(pool: PgPool) {
    let api = api(&pool).await;
    let month = last_month();
    let day = month.first_day() + Duration::days(15);
    let jose = api.world.jose.id();
    let first = api.store_punch(jose, at(day, "07:58")).await;
    api.store_punch(jose, at(day, "11:30")).await;
    api.store_punch(jose, at(day, "13:00")).await;
    let morning = api
        .store_punch(jose, at(day + Duration::days(1), "07:00"))
        .await;
    let sheet_uri = format!("/employees/{jose}/time-sheets/{}", month.label());

    let (_, long) = api
        .call(
            As::Member(&["time_punch:read"]),
            Method::GET,
            &sheet_uri,
            None,
        )
        .await;
    let (added_status, added) = api
        .call(
            As::Member(&["time_punch:update"]),
            Method::POST,
            &format!("/employees/{jose}/time-punches"),
            Some(json!({ "punched_at": at(day, "17:30"), "reason": "Esqueceu de bater a saída" })),
        )
        .await;
    let (_, changed) = api
        .owner(
            Method::PATCH,
            &format!("/time-punches/{first}"),
            Some(json!({ "punched_at": at(day, "07:50"), "reason": "Chegou antes", "version": 1 })),
        )
        .await;
    let (_, fixed) = api.owner(Method::GET, &sheet_uri, None).await;
    let (incomplete_status, incomplete) = api
        .owner(
            Method::POST,
            &format!("{sheet_uri}/close"),
            Some(json!({ "signed_on": days_ago(0) })),
        )
        .await;
    api.store_punch(jose, at(day + Duration::days(2), "01:00"))
        .await;
    let (unconfirmed_status, unconfirmed) = api
        .owner(
            Method::POST,
            &format!("{sheet_uri}/close"),
            Some(json!({ "signed_on": days_ago(0) })),
        )
        .await;
    let (closed_status, closed) = api
        .owner(
            Method::POST,
            &format!("{sheet_uri}/close"),
            Some(json!({
                "signed_on": days_ago(0),
                "long_nights": [{ "punch_id": morning, "reason": "Virou a noite" }],
            })),
        )
        .await;
    let (twice, again) = api
        .owner(
            Method::POST,
            &format!("{sheet_uri}/close"),
            Some(json!({ "signed_on": days_ago(0) })),
        )
        .await;
    let (in_closed, refused) = api
        .owner(
            Method::POST,
            &format!("/time-punches/{first}/disregard"),
            Some(json!({ "reason": "Duplicada" })),
        )
        .await;
    let (manager_reopens, not_owner) = api
        .call(
            As::Member(&["time_punch:read", "time_punch:update"]),
            Method::POST,
            &format!("{sheet_uri}/reopen"),
            Some(json!({ "reason": "Faltou conferir" })),
        )
        .await;
    let (reopened_status, reopened) = api
        .owner(
            Method::POST,
            &format!("{sheet_uri}/reopen"),
            Some(json!({ "reason": "Faltou conferir" })),
        )
        .await;
    let (disregarded, _) = api
        .owner(
            Method::POST,
            &format!("/time-punches/{first}/disregard"),
            Some(json!({ "reason": "Duplicada" })),
        )
        .await;
    let (current, not_ended) = api
        .owner(
            Method::POST,
            &format!(
                "/employees/{jose}/time-sheets/{}/close",
                Month::of(days_ago(0)).label()
            ),
            Some(json!({ "signed_on": days_ago(0) })),
        )
        .await;

    let line = |sheet: &Value| sheet["data"]["days"][15].clone();
    assert_eq!(line(&long)["date"], json!(day));
    assert_eq!(line(&long)["pairs"][1]["minutes"], 18 * 60);
    assert_eq!(line(&long)["pairs"][1]["long"], true);
    assert_eq!(added_status, StatusCode::CREATED, "{added}");
    assert_eq!(added["data"]["adjusted"], true);
    assert_eq!(
        added["data"]["adjustments"][0]["adjusted_by_name"],
        "Ana Gestora"
    );
    assert_eq!(changed["data"]["adjustments"][0]["kind"], "change");
    assert_eq!(line(&fixed)["minutes"], 3 * 60 + 40 + 4 * 60 + 30);
    assert_eq!(line(&fixed)["pairs"][0]["entrada"]["adjusted"], true);
    assert_eq!(incomplete_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(incomplete["error"]["code"], "month_incomplete");
    assert_eq!(
        incomplete["error"]["message"],
        format!(
            "Falta marcação de José da Silva em: {}. Corrija antes de fechar o mês.",
            (day + Duration::days(1)).format("%d/%m/%Y")
        )
    );
    assert_eq!(unconfirmed_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(unconfirmed["error"]["code"], "long_nights_unconfirmed");
    assert_eq!(closed_status, StatusCode::OK, "{closed}");
    assert_eq!(closed["data"]["month"], month.label());
    assert_eq!(manager_reopens, StatusCode::FORBIDDEN);
    assert_eq!(not_owner["error"]["code"], "forbidden");
    assert_eq!(twice, StatusCode::CONFLICT);
    assert_eq!(again["error"]["code"], "month_already_closed");
    assert_eq!(in_closed, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused["error"]["code"], "month_closed");
    assert_eq!(reopened_status, StatusCode::OK, "{reopened}");
    assert_eq!(reopened["data"]["reopen_reason"], "Faltou conferir");
    assert!(reopened["data"]["reopened_by_name"].is_null());
    assert_eq!(disregarded, StatusCode::OK);
    assert_eq!(current, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(not_ended["error"]["code"], "month_not_ended");
    assert_eq!(
        actions(&pool, "staff.time_sheet_closing.reopen").await[0]["personal_fields"],
        json!(["/reopen_reason"])
    );
}

#[sqlx::test(migrations = false)]
async fn the_sheets_documents_go_only_to_readers_of_employees(pool: PgPool) {
    let api = api(&pool).await;
    let uri = format!(
        "/employees/{}/time-sheets/{}",
        api.world.jose.id(),
        last_month().label()
    );

    let (_, hours_only) = api
        .call(As::Member(&["time_punch:read"]), Method::GET, &uri, None)
        .await;
    let (_, reader) = api
        .call(
            As::Member(&["time_punch:read", "employee:read"]),
            Method::GET,
            &uri,
            None,
        )
        .await;

    assert_eq!(hours_only["data"]["employee_name"], "José da Silva");
    assert!(hours_only["data"]["employee_document"].is_null());
    assert!(hours_only["data"]["company_document"].is_null());
    assert_eq!(reader["data"]["employee_document"], "52998224725");
    assert_eq!(reader["data"]["company_document"], "12345678000195");
}

#[sqlx::test(migrations = false)]
async fn the_day_view_lists_the_day_and_the_days_to_check(pool: PgPool) {
    let api = api(&pool).await;
    let day = days_ago(3);
    for time in ["07:58", "11:30", "13:00", "17:32"] {
        api.store_punch(api.world.jose.id(), at(day, time)).await;
    }
    api.store_punch(api.world.jose.id(), at(days_ago(5), "07:00"))
        .await;

    let (status, view) = api
        .call(
            As::Member(&["time_punch:read"]),
            Method::GET,
            &format!("/time-sheets/day?date={day}"),
            None,
        )
        .await;
    let (forbidden, _) = api
        .call(
            As::User(api.world.jose_user),
            Method::GET,
            "/time-sheets/day",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{view}");
    assert!(view["meta"]["server_time"].is_string());
    let employees = view["data"]["employees"].as_array().unwrap();
    assert_eq!(employees.len(), 2);
    assert_eq!(employees[0]["employee_name"], "José da Silva");
    assert_eq!(employees[0]["minutes"], 8 * 60 + 4);
    assert_eq!(employees[1]["employee_name"], "Maria Souza");
    assert_eq!(employees[1]["pairs"], json!([]));
    assert_eq!(
        view["data"]["days_to_check"],
        json!([{
            "employee_id": api.world.jose.id(),
            "employee_name": "José da Silva",
            "date": days_ago(5),
            "reasons": ["incomplete"]
        }])
    );
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn another_company_never_reaches_the_employees_or_punches(pool: PgPool) {
    let api = api(&pool).await;
    let punch = api
        .store_punch(api.world.jose.id(), at(days_ago(2), "07:58"))
        .await;
    let jose = api.world.jose.id();
    let month = last_month().label();

    for (method, uri) in [
        (Method::GET, format!("/employees/{jose}")),
        (
            Method::GET,
            format!("/employees/{jose}/time-sheets/{month}"),
        ),
        (Method::POST, format!("/employees/{jose}/terminate")),
    ] {
        let (status, _) = api
            .call(
                As::Stranger,
                method.clone(),
                &uri,
                Some(json!({ "terminated_on": "2026-01-01" })),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
    let (status, _) = api
        .call(
            As::Stranger,
            Method::POST,
            &format!("/time-punches/{punch}/disregard"),
            Some(json!({ "reason": "Duplicada" })),
        )
        .await;
    let (_, punches) = api
        .call(As::Stranger, Method::GET, "/time-punches", None)
        .await;
    let (_, employees) = api
        .call(As::Stranger, Method::GET, "/employees?status=all", None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(punches["meta"]["total"], 0);
    assert_eq!(employees["meta"]["total"], 0);
}

#[sqlx::test(migrations = false)]
async fn every_route_asks_for_its_own_permission(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    let maria = api.world.maria.id();
    let punch = api.store_punch(jose, at(days_ago(2), "07:58")).await;
    let month = last_month().label();
    let routes: Vec<(&'static str, Method, String, Option<Value>)> = vec![
        (
            "employee:create",
            Method::POST,
            "/employees".to_string(),
            Some(json!({
                "partner_id": api.world.cassio_partner,
                "kind": "day_laborer",
                "job_title": "Operador",
                "admitted_on": "2026-01-05"
            })),
        ),
        ("employee:read", Method::GET, "/employees".to_string(), None),
        (
            "employee:read",
            Method::GET,
            format!("/employees/{jose}"),
            None,
        ),
        (
            "employee:update",
            Method::PATCH,
            format!("/employees/{jose}"),
            Some(json!({ "job_title": "Encarregado" })),
        ),
        (
            "employee:update",
            Method::POST,
            format!("/employees/{maria}/terminate"),
            Some(json!({ "terminated_on": "2026-01-31" })),
        ),
        (
            "time_punch:read",
            Method::GET,
            "/time-punches".to_string(),
            None,
        ),
        (
            "time_punch:read",
            Method::GET,
            format!("/employees/{jose}/time-sheets/{month}"),
            None,
        ),
        (
            "time_punch:read",
            Method::GET,
            "/time-sheets/day".to_string(),
            None,
        ),
        (
            "time_punch:update",
            Method::POST,
            format!("/employees/{jose}/time-punches"),
            Some(json!({ "punched_at": at(days_ago(2), "17:30"), "reason": "Esqueceu" })),
        ),
        (
            "time_punch:update",
            Method::PATCH,
            format!("/time-punches/{punch}"),
            Some(json!({ "punched_at": at(days_ago(2), "07:50"), "reason": "Ajuste" })),
        ),
        (
            "time_punch:update",
            Method::POST,
            format!("/employees/{jose}/time-sheets/{month}/close"),
            Some(json!({ "signed_on": days_ago(0) })),
        ),
        (
            "owner",
            Method::POST,
            format!("/employees/{jose}/time-sheets/{month}/reopen"),
            Some(json!({ "reason": "Ajuste" })),
        ),
        (
            "time_punch:update",
            Method::POST,
            format!("/time-punches/{punch}/disregard"),
            Some(json!({ "reason": "Duplicada" })),
        ),
        (
            "employee:delete",
            Method::DELETE,
            format!("/employees/{maria}"),
            None,
        ),
    ];

    for (permission, method, uri, body) in routes {
        let who = if permission == "owner" {
            As::Owner
        } else {
            let granted: &'static [&'static str] = crate::PERMISSIONS
                .iter()
                .find(|candidate| **candidate == permission)
                .map(std::slice::from_ref)
                .unwrap();
            As::Member(granted)
        };
        let (nobody, _) = api
            .call(As::Member(&[]), method.clone(), &uri, body.clone())
            .await;
        let (allowed, answer) = api.call(who, method.clone(), &uri, body.clone()).await;

        assert_eq!(nobody, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_ne!(allowed, StatusCode::FORBIDDEN, "{method} {uri}: {answer}");
        assert!(allowed.is_success(), "{method} {uri}: {answer}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_notices_answer_who_reads_and_edits_the_punches(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    api.store_punch(jose, at(days_ago(3), "07:58")).await;

    let (status, view) = api
        .call(
            As::Member(&["time_punch:read", "time_punch:update"]),
            Method::GET,
            "/time-sheets/notices",
            None,
        )
        .await;
    let (reader, _) = api
        .call(
            As::Member(&["time_punch:read"]),
            Method::GET,
            "/time-sheets/notices",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(view["data"]["incomplete"][0]["employee_id"], json!(jose));
    assert_eq!(view["data"]["own_adjustments"], json!([]));
    assert_eq!(view["data"]["own_closings"], json!([]));
    assert_eq!(view["data"]["own_expected_changes"], json!([]));
    assert_eq!(reader, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn the_employee_never_adjusts_closes_or_reopens_not_even_his_own(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    let punch = api.store_punch(jose, at(days_ago(2), "07:58")).await;
    let month = last_month().label();
    let routes: Vec<(Method, String, Value)> = vec![
        (
            Method::POST,
            format!("/employees/{jose}/time-punches"),
            json!({ "punched_at": at(days_ago(2), "17:30"), "reason": "Esqueceu" }),
        ),
        (
            Method::PATCH,
            format!("/time-punches/{punch}"),
            json!({ "punched_at": at(days_ago(2), "07:50"), "reason": "Ajuste" }),
        ),
        (
            Method::POST,
            format!("/time-punches/{punch}/disregard"),
            json!({ "reason": "Duplicada" }),
        ),
        (
            Method::POST,
            format!("/time-punches/{punch}/check-role"),
            json!({ "accept": true }),
        ),
        (
            Method::POST,
            format!("/employees/{jose}/time-sheets/{month}/close"),
            json!({ "signed_on": days_ago(0) }),
        ),
        (
            Method::POST,
            format!("/employees/{jose}/time-sheets/{month}/reopen"),
            json!({ "reason": "Ajuste" }),
        ),
    ];

    for (method, uri, body) in routes {
        let (employee, _) = api
            .call(
                As::User(api.world.jose_user),
                method.clone(),
                &uri,
                Some(body.clone()),
            )
            .await;
        let (key, key_body) = api
            .call(
                As::Key(&["time_punch:update"]),
                method.clone(),
                &uri,
                Some(body),
            )
            .await;

        assert_eq!(employee, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(key, StatusCode::FORBIDDEN, "{method} {uri}: {key_body}");
    }
    let (_, own) = api
        .call(
            As::User(api.world.jose_user),
            Method::GET,
            "/employees/me/time-punches",
            None,
        )
        .await;
    assert_eq!(own["meta"]["total"], 1);
    assert_eq!(own["data"][0]["adjusted"], false);
}

#[sqlx::test(migrations = false)]
async fn bad_months_dates_periods_and_pages_are_refused_with_their_field(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();

    let cases = [
        (
            format!("/employees/{jose}/time-sheets/2026-13"),
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid",
        ),
        (
            "/employees/me/time-sheets/10-2026".to_string(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid",
        ),
        (
            "/time-punches?from=2026-10-10&to=2026-10-01".to_string(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid",
        ),
        (
            "/time-punches?per_page=101".to_string(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid",
        ),
        (
            "/time-punches?page=0".to_string(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid",
        ),
        (
            "/employees?per_page=0".to_string(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid",
        ),
        (
            "/time-sheets/day?date=16-10-2026".to_string(),
            StatusCode::BAD_REQUEST,
            "bad_request",
        ),
        (
            "/time-punches?adjusted=maybe".to_string(),
            StatusCode::BAD_REQUEST,
            "bad_request",
        ),
    ];

    for (uri, status, code) in cases {
        let who = if uri.contains("/me/") {
            As::User(api.world.jose_user)
        } else {
            As::Owner
        };
        let (got, body) = api.call(who, Method::GET, &uri, None).await;

        assert_eq!(got, status, "{uri}: {body}");
        assert_eq!(body["error"]["code"], code, "{uri}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_punch_change_with_an_unknown_field_or_a_missing_reason_is_refused(pool: PgPool) {
    let api = api(&pool).await;
    let punch = api
        .store_punch(api.world.jose.id(), at(days_ago(2), "07:58"))
        .await;
    let uri = format!("/time-punches/{punch}");

    let (unknown, unknown_body) = api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "punched_at": at(days_ago(2), "07:50"), "reason": "Ajuste", "origin": "manager" })),
        )
        .await;
    let (no_reason, no_reason_body) = api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "punched_at": at(days_ago(2), "07:50") })),
        )
        .await;
    let (short, short_body) = api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "punched_at": at(days_ago(2), "07:50"), "reason": "ok" })),
        )
        .await;
    let (future, future_body) = api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "punched_at": Utc::now() + Duration::hours(2), "reason": "Ajuste" })),
        )
        .await;

    assert_eq!(unknown, StatusCode::BAD_REQUEST, "{unknown_body}");
    assert_eq!(no_reason, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(no_reason_body["error"]["field"], "reason");
    assert_eq!(short, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        short_body["error"]["message"],
        "Informe o motivo do ajuste."
    );
    assert_eq!(future, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(future_body["error"]["field"], "punched_at");
}

#[sqlx::test(migrations = false)]
async fn the_employee_sees_the_adjustment_mark_and_who_made_it_in_his_own_list(pool: PgPool) {
    let api = api(&pool).await;
    let punch = api
        .store_punch(api.world.jose.id(), at(days_ago(2), "07:58"))
        .await;
    let (status, _) = api
        .call(
            As::Member(&["time_punch:update"]),
            Method::PATCH,
            &format!("/time-punches/{punch}"),
            Some(json!({ "punched_at": at(days_ago(2), "07:50"), "reason": "Chegou antes" })),
        )
        .await;

    let (_, own) = api
        .call(
            As::User(api.world.jose_user),
            Method::GET,
            "/employees/me/time-punches",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(own["data"][0]["adjusted"], true);
    assert_eq!(own["data"][0]["adjustments"][0]["reason"], "Chegou antes");
    assert_eq!(
        own["data"][0]["adjustments"][0]["adjusted_by_name"],
        "Ana Gestora"
    );
    assert_eq!(own["data"][0]["adjustments"][0]["kind"], "change");
}

#[sqlx::test(migrations = false)]
async fn a_punch_refuses_any_time_the_phone_sends_and_takes_the_servers(pool: PgPool) {
    let api = api(&pool).await;
    let before = Utc::now() - Duration::seconds(1);

    for sent in [
        json!({ "punched_at": "2020-01-01T07:30:00-03:00" }),
        json!({ "last_punch_id": null, "role": "saida", "time": "07:30" }),
    ] {
        assert_eq!(api.tap(Some(sent)).await.0, StatusCode::BAD_REQUEST);
    }
    assert_eq!(api.punches_saved().await, 0);
    let (status, punch) = api.tap(None).await;

    assert_eq!(status, StatusCode::CREATED, "{punch}");
    let punched_at: chrono::DateTime<Utc> = punch["data"]["punched_at"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(punched_at >= before && punched_at <= Utc::now());
    assert_eq!(punch["data"]["role"], "entrada");
    assert_eq!(punch["data"].as_object().unwrap().len(), 3);
}

#[sqlx::test(migrations = false)]
async fn only_owners_purge_and_never_an_employee_with_punches(pool: PgPool) {
    let api = api(&pool).await;
    let jose = api.world.jose.id();
    let maria = api.world.maria.id();
    api.store_punch(jose, at(days_ago(2), "07:58")).await;

    let (member, _) = api
        .call(
            As::Member(crate::PERMISSIONS),
            Method::POST,
            &format!("/employees/{maria}/purge"),
            None,
        )
        .await;
    let (with_punches, refused) = api
        .owner(Method::POST, &format!("/employees/{jose}/purge"), None)
        .await;
    let (removed, _) = api
        .owner(Method::DELETE, &format!("/employees/{jose}"), None)
        .await;
    let (purged, _) = api
        .owner(Method::POST, &format!("/employees/{maria}/purge"), None)
        .await;

    assert_eq!(member, StatusCode::FORBIDDEN);
    assert_eq!(with_punches, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused["error"]["code"], "employee_has_records");
    assert_eq!(removed, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(purged, StatusCode::OK);
}

fn spec() -> Value {
    serde_json::to_value(ApiDoc::openapi()).unwrap()
}

#[test]
fn every_operation_has_a_unique_staff_id_and_the_company_header() {
    let spec = spec();
    let mut ids = HashSet::new();
    for (path, methods) in spec["paths"].as_object().unwrap() {
        for (method, operation) in methods.as_object().unwrap() {
            let id = operation["operationId"].as_str().unwrap();
            assert!(id.starts_with("staff_"), "{method} {path}: {id}");
            assert!(ids.insert(id.to_string()), "{id} repeats");
            assert_eq!(
                operation["parameters"][0]["$ref"], COMPANY_HEADER,
                "{method} {path}"
            );
            assert!(operation["responses"]["500"].is_object(), "{method} {path}");
        }
    }
    assert_eq!(ids.len(), 36);
}

#[test]
fn always_present_nullable_fields_are_required_and_nullable() {
    let spec = spec();
    let expected: [(&str, &[&str]); 9] = [
        (
            "EmployeeData",
            &[
                "partner_name",
                "partner_document",
                "terminated_on",
                "user_id",
                "user_phone",
                "user_is_member",
                "user_is_owner",
                "user_member_since",
                "user_rehired",
                "notes",
                "expected_to_punch",
                "cost_center_id",
                "deleted_at",
            ],
        ),
        ("AdjustmentData", &["before", "after", "adjusted_by_name"]),
        ("PairData", &["saida"]),
        (
            "TimeSheetData",
            &[
                "company_name",
                "company_document",
                "employee_name",
                "employee_document",
                "closing",
                "totals",
            ],
        ),
        (
            "SheetDayData",
            &[
                "expected_minutes",
                "difference_minutes",
                "situation",
                "absence_id",
            ],
        ),
        ("SheetTotalsData", &["hours"]),
        ("DayEmployeeData", &["employee_name", "situation"]),
        ("OwnExpectedChangeData", &["user_name", "ends_on"]),
        (
            "ClosingData",
            &[
                "closed_by_name",
                "reopened_at",
                "reopened_by",
                "reopened_by_name",
                "reopen_reason",
            ],
        ),
    ];

    for (name, fields) in expected {
        let schema = &spec["components"]["schemas"][name];
        let required = schema["required"].as_array().unwrap();
        for field in fields {
            assert!(
                required.contains(&json!(field)),
                "{name}.{field} is not required"
            );
            assert!(
                schema["properties"][field].to_string().contains("null"),
                "{name}.{field} is not nullable"
            );
        }
    }
}

#[test]
fn own_routes_adjustments_and_closings_need_a_session() {
    let spec = spec();
    for (path, method) in [
        ("/time-punches", "post"),
        ("/employees/me", "get"),
        ("/employees/me/time-punches", "get"),
        ("/employees/me/time-sheets/{month}", "get"),
        ("/employees/{id}/time-punches", "post"),
        ("/time-punches/{id}", "patch"),
        ("/time-punches/{id}/disregard", "post"),
        ("/time-punches/{id}/check-role", "post"),
        ("/employees/{id}/time-sheets/{month}/close", "post"),
        ("/employees/{id}/time-sheets/{month}/reopen", "post"),
        ("/employees/{id}/work-schedules/{starts_on}", "put"),
        ("/employees/{id}/work-schedules/{starts_on}", "delete"),
        ("/employees/{id}/absences", "post"),
        ("/absences/{id}", "delete"),
        ("/employees/{id}/purge", "post"),
    ] {
        assert_eq!(
            spec["paths"][path][method]["security"],
            json!([{ "session": [] }]),
            "{method} {path}"
        );
    }
}

const SECTOR: Uuid = Uuid::from_u128(0x5ec7);

async fn salary_api(pool: &PgPool) -> Api {
    let mut api = api(pool).await;
    api.router = router_with_finance(
        pool.clone(),
        Arc::new(api.world.partners()),
        Arc::new(api.world.memberships()),
        Arc::new(api.world.companies()),
        Arc::new(api.world.finance()),
        Arc::new(FakeCostCenterDirectory(vec![(
            api.world.company_id,
            SECTOR,
        )])),
        Arc::new(FakeTimeClockLimits::default()),
    );
    api
}

fn salaried_body(api: &Api) -> Value {
    json!({
        "partner_id": api.world.cassio_partner,
        "kind": "registered",
        "job_title": "Operador",
        "admitted_on": "2024-03-01",
        "salary": 250_000,
        "salary_category_id": api.world.salary_category,
        "previous_month_paid": false
    })
}

#[sqlx::test(migrations = false)]
async fn the_manager_registers_a_salaried_employee_and_sees_his_launched_months(pool: PgPool) {
    let api = salary_api(&pool).await;

    let (status, created) = api
        .owner(Method::POST, "/employees", Some(salaried_body(&api)))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let data = &created["data"];
    assert_eq!(data["salary"], 250_000);
    assert_eq!(data["salary_due_rule"], "fifth_business_day");
    assert_eq!(data["pay_day"], Value::Null);
    assert_eq!(data["salary_category_name"], "Salários");
    let months = data["launched_months"].as_array().unwrap();
    assert_eq!(months.len(), 2);
    assert_eq!(months[0]["status"], "pending");
    let id = data["id"].as_str().unwrap();

    let (_, launches) = api
        .owner(
            Method::GET,
            &format!("/employees/{id}/salary-launches"),
            None,
        )
        .await;
    let (_, reader) = api
        .call(
            As::Member(&["employee:read"]),
            Method::GET,
            &format!("/employees/{id}"),
            None,
        )
        .await;
    let (forbidden, _) = api
        .call(
            As::Member(&["employee:read"]),
            Method::GET,
            &format!("/employees/{id}/salary-launches"),
            None,
        )
        .await;
    let (elsewhere, _) = api
        .call(
            As::Stranger,
            Method::GET,
            &format!("/employees/{id}/salary-launches"),
            None,
        )
        .await;

    let rows = launches["data"].as_array().unwrap();
    assert_eq!(launches["meta"]["total"], 2);
    assert!(
        rows[0]["due_month"].as_str() > rows[1]["due_month"].as_str(),
        "newest first"
    );
    assert_eq!(rows[0]["status"], "pending");
    assert_eq!(rows[0]["amount"], 250_000);
    assert_eq!(rows[0]["failure_code"], Value::Null);
    assert_eq!(reader["data"]["salary"], Value::Null);
    assert_eq!(reader["data"]["salary_category_id"], Value::Null);
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
    assert_eq!(elsewhere, StatusCode::NOT_FOUND);

    let stop = format!("/employees/{id}/salary-launches/stop");
    let body = json!({ "month": "2020-01", "reason": "Afastado" });
    let (refused, _) = api
        .call(
            As::Member(&["employee:read", "employee_payment:read"]),
            Method::POST,
            &stop,
            Some(body.clone()),
        )
        .await;
    let (stopped, answer) = api.owner(Method::POST, &stop, Some(body)).await;
    let (_, launches) = api
        .owner(
            Method::GET,
            &format!("/employees/{id}/salary-launches"),
            None,
        )
        .await;
    let (resumed, back) = api
        .owner(
            Method::POST,
            &format!("/employees/{id}/salary-launches/resume"),
            Some(json!({ "month": "2020-01" })),
        )
        .await;

    assert_eq!(refused, StatusCode::FORBIDDEN);
    assert_eq!(stopped, StatusCode::OK);
    assert_eq!(
        answer["data"]["canceled_months"].as_array().unwrap().len(),
        2
    );
    assert_eq!(
        launches["stops"],
        json!([{ "first_month": "2020-01", "last_month": null, "reason": "Afastado" }])
    );
    assert_eq!(resumed, StatusCode::OK);
    assert_eq!(back["data"]["stops"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn a_salaried_kind_or_field_needs_employee_payment_read_and_create(pool: PgPool) {
    let api = salary_api(&pool).await;
    let jose = api.world.jose.id();

    let (register, _) = api
        .call(
            As::Member(&["employee:create", "employee_payment:read"]),
            Method::POST,
            "/employees",
            Some(salaried_body(&api)),
        )
        .await;
    let (patch, _) = api
        .call(
            As::Member(&["employee:update", "employee_payment:read"]),
            Method::PATCH,
            &format!("/employees/{jose}"),
            Some(json!({ "salary": 100_000 })),
        )
        .await;
    let (allowed, answer) = api
        .call(
            As::Member(&[
                "employee:create",
                "employee_payment:read",
                "employee_payment:create",
            ]),
            Method::POST,
            "/employees",
            Some(salaried_body(&api)),
        )
        .await;
    let (missing, invalid) = api
        .owner(
            Method::POST,
            "/employees",
            Some(json!({
                "partner_id": api.world.cassio_partner,
                "kind": "contractor",
                "job_title": "Manutenção",
                "admitted_on": "2026-11-01",
                "salary": 400_000,
                "salary_category_id": api.world.salary_category
            })),
        )
        .await;

    assert_eq!(register, StatusCode::FORBIDDEN);
    assert_eq!(patch, StatusCode::FORBIDDEN);
    assert_eq!(allowed, StatusCode::CREATED, "{answer}");
    assert_eq!(missing, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(invalid["error"]["field"], "pay_day");
}

/// The clock is the real one, so a pay day is asked about only once it has passed this month.
#[sqlx::test(migrations = false)]
async fn a_previous_month_past_its_due_date_is_refused_without_an_answer(pool: PgPool) {
    let api = salary_api(&pool).await;
    let today = days_ago(0);
    let mut body = json!({
        "partner_id": api.world.cassio_partner,
        "kind": "contractor",
        "job_title": "Manutenção",
        "admitted_on": "2024-03-01",
        "salary": 250_000,
        "pay_day": 1,
        "salary_category_id": api.world.salary_category
    });

    let (_, preview) = api
        .owner(
            Method::GET,
            "/employees/salary-preview?kind=contractor&pay_day=1&admitted_on=2024-03-01",
            None,
        )
        .await;
    if today != Month::of(today).first_day() {
        let (refused, answer) = api
            .owner(Method::POST, "/employees", Some(body.clone()))
            .await;
        assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["code"], "previous_month_unanswered");
    }
    body["previous_month_paid"] = json!(true);
    let (status, created) = api.owner(Method::POST, "/employees", Some(body)).await;

    assert_eq!(status, StatusCode::CREATED, "{created}");
    let reference = Month::of(today).previous().label();
    let informed = &created["data"]["salary_informed_paid_month"];
    if today == Month::of(today).first_day() {
        assert_eq!(preview["data"]["previous_month"], Value::Null);
        assert_eq!(*informed, Value::Null);
    } else {
        assert_eq!(
            preview["data"]["previous_month"]["reference_month"],
            reference.as_str()
        );
        assert_eq!(*informed, reference.as_str());
    }
    let overdue = created["data"]["launched_months"]
        .as_array()
        .unwrap()
        .iter()
        .any(|month| month["due_on"].as_str().unwrap() < today.to_string().as_str());
    assert!(!overdue, "{created}");
}

#[sqlx::test(migrations = false)]
async fn the_choice_of_showing_without_punches_is_set_and_cleared(pool: PgPool) {
    let api = salary_api(&pool).await;
    let path = format!("/employees/{}", api.world.antonio.id());

    let (_, before) = api.owner(Method::GET, &path, None).await;
    let (status, chosen) = api
        .owner(
            Method::PATCH,
            &path,
            Some(json!({ "expected_to_punch": true })),
        )
        .await;
    let (_, day) = api.owner(Method::GET, "/time-sheets/day", None).await;
    let (_, kept) = api
        .owner(
            Method::PATCH,
            &path,
            Some(json!({ "job_title": "Colheita" })),
        )
        .await;
    let (_, cleared) = api
        .owner(
            Method::PATCH,
            &path,
            Some(json!({ "expected_to_punch": null })),
        )
        .await;

    assert_eq!(before["data"]["expected_to_punch"], Value::Null);
    assert_eq!(status, StatusCode::OK, "{chosen}");
    assert_eq!(chosen["data"]["expected_to_punch"], true);
    assert!(
        day["data"]["employees"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["employee_id"] == json!(api.world.antonio.id())),
        "{day}"
    );
    assert_eq!(kept["data"]["expected_to_punch"], true);
    assert_eq!(cleared["data"]["expected_to_punch"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn the_sector_is_set_kept_and_cleared_and_an_unknown_one_is_404(pool: PgPool) {
    let api = salary_api(&pool).await;
    let path = format!("/employees/{}", api.world.antonio.id());
    let patch = async |body: Value| api.owner(Method::PATCH, &path, Some(body)).await;

    let (_, before) = api.owner(Method::GET, &path, None).await;
    let (status, chosen) = patch(json!({ "cost_center_id": SECTOR })).await;
    let (_, kept) = patch(json!({ "job_title": "Colheita" })).await;
    let (unknown, body) = patch(json!({ "cost_center_id": Uuid::now_v7() })).await;
    let (_, cleared) = patch(json!({ "cost_center_id": null })).await;

    assert_eq!(before["data"]["cost_center_id"], Value::Null);
    assert_eq!(status, StatusCode::OK, "{chosen}");
    assert_eq!(chosen["data"]["cost_center_id"], json!(SECTOR));
    assert_eq!(kept["data"]["cost_center_id"], json!(SECTOR));
    assert_eq!(unknown, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
    assert_eq!(cleared["data"]["cost_center_id"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn the_preview_shows_the_months_without_saving(pool: PgPool) {
    let api = salary_api(&pool).await;

    let (status, preview) = api
        .owner(
            Method::GET,
            "/employees/salary-preview?kind=contractor&pay_day=10&admitted_on=2020-01-01",
            None,
        )
        .await;
    let (diarista, nothing) = api
        .owner(
            Method::GET,
            "/employees/salary-preview?kind=day_laborer&admitted_on=2020-01-01",
            None,
        )
        .await;
    let (forbidden, _) = api
        .call(
            As::Member(&["employee:create"]),
            Method::GET,
            "/employees/salary-preview?kind=registered&admitted_on=2020-01-01",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{preview}");
    let months = preview["data"]["months"].as_array().unwrap();
    assert_eq!(months.len(), 2);
    assert!(months[0]["due_on"].as_str().unwrap().ends_with("-10"));
    assert!(months[0]["overdue"].is_boolean());
    assert!(preview["data"]["today"].is_string());
    assert_eq!(diarista, StatusCode::OK);
    assert_eq!(nothing["data"]["months"], json!([]));
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
    let launched: i64 = sqlx::query_scalar("SELECT count(*) FROM staff.salary_launches")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(launched, 0);
}

#[sqlx::test(migrations = false)]
async fn terminating_answers_the_canceled_months(pool: PgPool) {
    let api = salary_api(&pool).await;
    let (_, created) = api
        .owner(Method::POST, "/employees", Some(salaried_body(&api)))
        .await;
    let id = created["data"]["id"].as_str().unwrap();
    let last_day = Month::of(days_ago(0)).previous().last_day();

    let (status, terminated) = api
        .owner(
            Method::POST,
            &format!("/employees/{id}/terminate"),
            Some(json!({ "terminated_on": last_day })),
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{terminated}");
    assert_eq!(
        terminated["data"]["canceled_months"],
        json!([Month::of(days_ago(0)).next().label()])
    );
}

// QA [Backend], ADR 0015 S1: permissions, null fields, purge refusal and isolation
// over HTTP.
mod qa {
    use super::*;

    async fn salaried(api: &Api) -> String {
        let (status, created) = api
            .owner(Method::POST, "/employees", Some(salaried_body(api)))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        created["data"]["id"].as_str().unwrap().to_string()
    }

    #[sqlx::test(migrations = false)]
    async fn qa_the_salary_launches_need_employee_read_and_employee_payment_read(pool: PgPool) {
        let api = salary_api(&pool).await;
        let id = salaried(&api).await;
        let uri = format!("/employees/{id}/salary-launches");

        let (only_employee, _) = api
            .call(As::Member(&["employee:read"]), Method::GET, &uri, None)
            .await;
        let (only_payment, _) = api
            .call(
                As::Member(&["employee_payment:read"]),
                Method::GET,
                &uri,
                None,
            )
            .await;
        let (both, body) = api
            .call(
                As::Member(&["employee:read", "employee_payment:read"]),
                Method::GET,
                &uri,
                None,
            )
            .await;

        assert_eq!(only_employee, StatusCode::FORBIDDEN);
        assert_eq!(only_payment, StatusCode::FORBIDDEN);
        assert_eq!(both, StatusCode::OK, "{body}");
        assert_eq!(body["meta"]["total"], 2);
        let months: Vec<(&str, &str)> = body["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    row["due_month"].as_str().unwrap(),
                    row["reference_month"].as_str().unwrap(),
                )
            })
            .collect();
        let current = Month::of(days_ago(0));
        assert_eq!(
            months,
            [
                (current.next().label().as_str(), current.label().as_str()),
                (
                    current.label().as_str(),
                    current.previous().label().as_str()
                ),
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn qa_salary_fields_are_null_in_every_answer_without_employee_payment_read(pool: PgPool) {
        let api = salary_api(&pool).await;
        let id = salaried(&api).await;
        let reader = As::Member(&["employee:read"]);

        let (_, listed) = api
            .call(reader, Method::GET, "/employees?status=all", None)
            .await;
        let (_, one) = api
            .call(
                As::Member(&["employee:read"]),
                Method::GET,
                &format!("/employees/{id}"),
                None,
            )
            .await;
        let (_, owner_list) = api.owner(Method::GET, "/employees?status=all", None).await;

        let row = listed["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == id.as_str())
            .unwrap();
        for field in [
            "salary",
            "pay_day",
            "salary_due_rule",
            "salary_category_id",
            "salary_category_name",
            "salary_starts_month",
            "salary_informed_paid_month",
        ] {
            assert_eq!(row[field], Value::Null, "list {field}");
            assert_eq!(one["data"][field], Value::Null, "get {field}");
            assert!(row.get(field).is_some(), "{field} is always present");
        }
        let owner_row = owner_list["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == id.as_str())
            .unwrap();
        assert_eq!(owner_row["salary"], 250_000);
        assert_eq!(owner_row["salary_category_name"], "Salários");
    }

    #[sqlx::test(migrations = false)]
    async fn qa_terminate_and_remove_need_no_finance_permission_and_hide_the_months(pool: PgPool) {
        let api = salary_api(&pool).await;
        let id = salaried(&api).await;
        let last_day = Month::of(days_ago(0)).previous().last_day();

        let (terminated, body) = api
            .call(
                As::Member(&["employee:update"]),
                Method::POST,
                &format!("/employees/{id}/terminate"),
                Some(json!({ "terminated_on": last_day })),
            )
            .await;

        assert_eq!(terminated, StatusCode::OK, "{body}");
        assert!(
            body["data"]
                .get("canceled_months")
                .is_none_or(Value::is_null)
        );
        assert_eq!(body["data"]["salary"], Value::Null);
        let withdrawn: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM staff.salary_launches WHERE withdrawal_requested_at IS NOT NULL",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(withdrawn, 1, "the withdrawal happened anyway");
    }

    #[sqlx::test(migrations = false)]
    async fn qa_salary_writes_are_403_without_read_and_create_and_null_is_422(pool: PgPool) {
        let api = salary_api(&pool).await;
        let jose = api.world.jose.id();
        let id = jose;
        let (set, answer) = api
            .owner(
                Method::PATCH,
                &format!("/employees/{jose}"),
                Some(json!({
                    "salary": 250_000,
                    "salary_category_id": api.world.salary_category,
                    "previous_month_paid": true
                })),
            )
            .await;
        assert_eq!(set, StatusCode::OK, "{answer}");
        let maria = api.world.maria.id();

        let (null_no_perm, _) = api
            .call(
                As::Member(&["employee:update"]),
                Method::PATCH,
                &format!("/employees/{id}"),
                Some(json!({ "salary": null })),
            )
            .await;
        let (create_only, _) = api
            .call(
                As::Member(&["employee:update", "employee_payment:create"]),
                Method::PATCH,
                &format!("/employees/{maria}"),
                Some(json!({ "salary": 100_000, "salary_category_id": api.world.salary_category })),
            )
            .await;
        let (contractor, _) = api
            .call(
                As::Member(&["employee:create"]),
                Method::POST,
                "/employees",
                Some(json!({
                    "partner_id": api.world.cassio_partner,
                    "kind": "contractor",
                    "job_title": "Manutenção",
                    "admitted_on": "2026-11-01"
                })),
            )
            .await;
        let (diarista, created) = api
            .call(
                As::Member(&["employee:create"]),
                Method::POST,
                "/employees",
                Some(json!({
                    "partner_id": api.world.cassio_partner,
                    "kind": "day_laborer",
                    "job_title": "Safrista",
                    "admitted_on": "2026-11-01"
                })),
            )
            .await;
        let (diarista_salary, refused) = api
            .call(
                As::Member(&["employee:create"]),
                Method::POST,
                "/employees",
                Some(json!({
                    "partner_id": api.world.cassio_partner,
                    "kind": "day_laborer",
                    "job_title": "Safrista",
                    "admitted_on": "2026-11-01",
                    "salary": 100
                })),
            )
            .await;
        let (null_owner, stop) = api
            .owner(
                Method::PATCH,
                &format!("/employees/{id}"),
                Some(json!({ "salary": null })),
            )
            .await;
        let (patch_reader, patched) = api
            .call(
                As::Member(&["employee:update"]),
                Method::PATCH,
                &format!("/employees/{id}"),
                Some(json!({ "job_title": "Encarregado" })),
            )
            .await;

        assert_eq!(null_no_perm, StatusCode::FORBIDDEN);
        assert_eq!(create_only, StatusCode::FORBIDDEN);
        assert_eq!(contractor, StatusCode::FORBIDDEN);
        assert_eq!(diarista, StatusCode::CREATED, "{created}");
        assert_eq!(diarista_salary, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["error"]["field"], "salary");
        assert_eq!(null_owner, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            stop["error"]["message"],
            "Para não lançar mais, use Parar de lançar na página do funcionário."
        );
        // A non-salary change by someone without the finance permission keeps the terms.
        assert_eq!(patch_reader, StatusCode::OK, "{patched}");
        let salary: i64 = sqlx::query_scalar("SELECT amount FROM staff.employee_salaries")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(salary, 250_000);
    }

    #[sqlx::test(migrations = false)]
    async fn qa_purge_with_live_launches_is_refused_with_the_exact_message(pool: PgPool) {
        let api = salary_api(&pool).await;
        let id = salaried(&api).await;

        let (status, body) = api
            .owner(Method::POST, &format!("/employees/{id}/purge"), None)
            .await;
        let (_, removed) = api
            .owner(Method::DELETE, &format!("/employees/{id}"), None)
            .await;
        let (still, _) = api
            .owner(Method::POST, &format!("/employees/{id}/purge"), None)
            .await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "employee_has_salary_launches");
        assert_eq!(
            body["error"]["message"],
            "Remova o funcionário antes: isso cancela os salários lançados ainda não pagos."
        );
        assert_eq!(
            removed["data"]["canceled_months"].as_array().unwrap().len(),
            2
        );
        // Finance has not answered the requests yet: still refused.
        assert_eq!(still, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[sqlx::test(migrations = false)]
    async fn qa_another_company_never_reaches_the_salary(pool: PgPool) {
        let api = salary_api(&pool).await;
        let id = salaried(&api).await;
        let other_category = Uuid::now_v7();

        let (preview, _) = api
            .call(
                As::Stranger,
                Method::GET,
                &format!(
                    "/employees/salary-preview?kind=registered&admitted_on=2020-01-01&employee_id={id}"
                ),
                None,
            )
            .await;
        let (patch, _) = api
            .call(
                As::Stranger,
                Method::PATCH,
                &format!("/employees/{id}"),
                Some(json!({ "salary": 1 })),
            )
            .await;
        let (purge, _) = api
            .call(
                As::Stranger,
                Method::POST,
                &format!("/employees/{id}/purge"),
                None,
            )
            .await;
        let maria = api.world.maria.id();
        let (category, invalid) = api
            .owner(
                Method::PATCH,
                &format!("/employees/{maria}"),
                Some(json!({
                    "salary": 250_000,
                    "salary_category_id": other_category,
                    "previous_month_paid": true
                })),
            )
            .await;

        assert_eq!(preview, StatusCode::NOT_FOUND);
        assert_eq!(patch, StatusCode::NOT_FOUND);
        assert_eq!(purge, StatusCode::NOT_FOUND);
        assert_eq!(category, StatusCode::UNPROCESSABLE_ENTITY, "{invalid}");
        assert_eq!(invalid["error"]["field"], "salary_category_id");
        let amount: i64 = sqlx::query_scalar("SELECT amount FROM staff.employee_salaries")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(amount, 250_000);
    }
}

// QA [Backend], delta 1 recheck over HTTP: the admission refusal (M-1) and the schedule
// permissions (Sec L-1, delta 1b).
mod qa_delta1 {
    use super::*;

    const WRITER: &[&str] = &[
        "employee:update",
        "employee_payment:read",
        "employee_payment:create",
    ];

    async fn salaried(api: &Api) -> String {
        let (status, created) = api
            .owner(Method::POST, "/employees", Some(salaried_body(api)))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        created["data"]["id"].as_str().unwrap().to_string()
    }

    #[sqlx::test(migrations = false)]
    async fn qa_d1_a_later_admission_past_a_launched_month_is_422_on_admitted_on(pool: PgPool) {
        let api = salary_api(&pool).await;
        let id = salaried(&api).await;
        // The current month (previous month's salary) is launched; an admission in the
        // current month puts it before the first due month.
        let current = Month::of(days_ago(0));
        let new_admission = current.first_day();
        let latest = current.previous().last_day();

        let (refused, body) = api
            .owner(
                Method::PATCH,
                &format!("/employees/{id}"),
                Some(json!({ "admitted_on": new_admission })),
            )
            .await;
        let (pending, waiting) = api
            .owner(
                Method::PATCH,
                &format!("/employees/{id}"),
                Some(json!({ "admitted_on": latest })),
            )
            .await;
        sqlx::query(
            "UPDATE staff.salary_launches
             SET status = 'launched', employee_payment_id = $1, title_id = $1",
        )
        .bind(Uuid::now_v7())
        .execute(&api.pool)
        .await
        .unwrap();
        let (allowed, ok) = api
            .owner(
                Method::PATCH,
                &format!("/employees/{id}"),
                Some(json!({ "admitted_on": latest })),
            )
            .await;

        assert_eq!(pending, StatusCode::CONFLICT, "{waiting}");
        assert_eq!(waiting["error"]["code"], "salary_launch_pending");
        assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "invalid");
        assert_eq!(body["error"]["field"], "admitted_on");
        assert_eq!(
            body["error"]["message"],
            format!(
                "O salário de {} já está nos lançamentos deste funcionário. A admissão pode ir até {}.",
                current.previous().first_day().format("%m/%Y"),
                latest.format("%d/%m/%Y")
            )
        );
        assert_eq!(allowed, StatusCode::OK, "{ok}");
        let live: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM staff.salary_launches WHERE status <> 'withdrawn'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(live, 2, "no third open month");
    }

    #[sqlx::test(migrations = false)]
    async fn qa_d1_reopening_a_termination_needs_read_and_create_on_both_routes(pool: PgPool) {
        let api = salary_api(&pool).await;
        let id = salaried(&api).await;
        let previous_end = Month::of(days_ago(0)).previous().last_day();
        let earlier = previous_end - Duration::days(1);
        let later = Month::of(days_ago(0)).last_day();
        let terminate = |day: chrono::NaiveDate| Some(json!({ "terminated_on": day }));
        let terminate_uri = format!("/employees/{id}/terminate");
        let patch_uri = format!("/employees/{id}");
        let manager = As::Member(&["employee:update"]);

        let (first, _) = api
            .call(
                manager,
                Method::POST,
                &terminate_uri,
                terminate(previous_end),
            )
            .await;
        let (post_later, _) = api
            .call(
                As::Member(&["employee:update"]),
                Method::POST,
                &terminate_uri,
                terminate(later),
            )
            .await;
        let (patch_later, _) = api
            .call(
                As::Member(&["employee:update"]),
                Method::PATCH,
                &patch_uri,
                Some(json!({ "terminated_on": later })),
            )
            .await;
        let (patch_undo, _) = api
            .call(
                As::Member(&["employee:update"]),
                Method::PATCH,
                &patch_uri,
                Some(json!({ "terminated_on": null })),
            )
            .await;
        let (read_only, _) = api
            .call(
                As::Member(&["employee:update", "employee_payment:read"]),
                Method::PATCH,
                &patch_uri,
                Some(json!({ "terminated_on": null })),
            )
            .await;
        let (post_earlier, _) = api
            .call(
                As::Member(&["employee:update"]),
                Method::POST,
                &terminate_uri,
                terminate(earlier),
            )
            .await;
        let (post_later_writer, body) = api
            .call(
                As::Member(WRITER),
                Method::POST,
                &terminate_uri,
                terminate(later),
            )
            .await;
        let (patch_undo_writer, undone) = api
            .call(
                As::Member(WRITER),
                Method::PATCH,
                &patch_uri,
                Some(json!({ "terminated_on": null })),
            )
            .await;

        assert_eq!(first, StatusCode::OK, "a first termination stays free");
        assert_eq!(post_later, StatusCode::FORBIDDEN);
        assert_eq!(patch_later, StatusCode::FORBIDDEN);
        assert_eq!(patch_undo, StatusCode::FORBIDDEN);
        assert_eq!(read_only, StatusCode::FORBIDDEN);
        assert_eq!(post_earlier, StatusCode::OK, "moving it earlier stays free");
        assert_eq!(post_later_writer, StatusCode::OK, "{body}");
        assert_eq!(patch_undo_writer, StatusCode::OK, "{undone}");
        assert_eq!(undone["data"]["terminated_on"], Value::Null);
    }
}

#[sqlx::test(migrations = false)]
async fn a_missing_salary_permission_answers_403_with_its_reason(pool: PgPool) {
    let api = salary_api(&pool).await;

    let (salary, salary_body) = api
        .call(
            As::Member(&["employee:create"]),
            Method::POST,
            "/employees",
            Some(salaried_body(&api)),
        )
        .await;
    let (other, other_body) = api
        .call(As::Member(&[]), Method::GET, "/employees", None)
        .await;

    assert_eq!(salary, StatusCode::FORBIDDEN);
    assert_eq!(salary_body["error"]["code"], "forbidden");
    assert_eq!(salary_body["error"]["reason"], "salary_permission");
    assert_eq!(other, StatusCode::FORBIDDEN);
    assert!(other_body["error"].get("reason").is_none());
}

#[sqlx::test(migrations = false)]
async fn the_preview_with_a_partner_shows_the_salary_already_paid(pool: PgPool) {
    let mut api = salary_api(&pool).await;
    let reference = Month::of(days_ago(0)).previous();
    api.router = router_with_finance(
        pool.clone(),
        Arc::new(api.world.partners()),
        Arc::new(api.world.memberships()),
        Arc::new(api.world.companies()),
        Arc::new(api.world.finance().salary_paid(
            api.world.company_id,
            api.world.cassio_partner,
            reference.first_day(),
        )),
        Arc::new(FakeCostCenterDirectory::default()),
        Arc::new(FakeTimeClockLimits::default()),
    );

    let (status, preview) = api
        .owner(
            Method::GET,
            &format!(
                "/employees/salary-preview?kind=registered&admitted_on=2020-01-01&partner_id={}",
                api.world.cassio_partner
            ),
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["data"]["paid_reference_month"], reference.label());
    assert_eq!(
        preview["data"]["months"][0]["due_month"],
        Month::of(days_ago(0)).next().label()
    );
}
