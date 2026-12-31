use std::collections::{BTreeSet, HashSet};

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use chrono::{Datelike, Days, NaiveDate};
use serde_json::{Value, json};
use shared_kernel::{Actor, AssistantReach, Caller, CallerKind};
use tower::ServiceExt;

use super::*;
use crate::application::ports::fakes::employee_directory::FakeEmployeeDirectory;
use crate::application::ports::fakes::member_directory::FakeMemberDirectory;
use crate::enterprise::value_objects::brasilia::today;
use crate::infra::database::testing::{actions, migrate};

mod attachments;
mod comments;
mod e4_qa;
mod files;
mod retries;
mod steps;

#[derive(Clone, Copy)]
enum As {
    Owner,
    Member(Uuid, &'static [&'static str]),
    Key(&'static [&'static str]),
    Stranger,
    SamePersonElsewhere(Uuid),
    Assistant(Uuid, &'static [&'static str], &'static [&'static str]),
}

struct Api {
    router: Router,
    company_id: Uuid,
    members: Arc<FakeMemberDirectory>,
    employees: Arc<FakeEmployeeDirectory>,
    storage: Arc<shared_kernel::storage::InMemoryFileStorage>,
    uploads: Arc<shared_kernel::storage::InMemoryStagedUploads>,
    ana: Uuid,
    joao: Uuid,
    pedro: Uuid,
}

fn day(offset: i64) -> NaiveDate {
    if offset >= 0 {
        today() + Days::new(offset.unsigned_abs())
    } else {
        today() - Days::new(offset.unsigned_abs())
    }
}

fn granted(permissions: &[&str]) -> BTreeSet<String> {
    permissions
        .iter()
        .map(|permission| permission.to_string())
        .collect()
}

impl Api {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let members = Arc::new(FakeMemberDirectory::default());
        let employees = Arc::new(FakeEmployeeDirectory::default());
        let company_id = Uuid::now_v7();
        let (ana, joao, pedro) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        members.add(company_id, ana, "Ana");
        members.add(company_id, joao, "João");
        members.add(company_id, pedro, "Pedro");
        let storage = Arc::new(shared_kernel::storage::InMemoryFileStorage::default());
        let uploads = Arc::new(shared_kernel::storage::InMemoryStagedUploads::default());
        Self {
            router: router(
                pool.clone(),
                storage.clone(),
                members.clone(),
                employees.clone(),
                uploads.clone(),
            ),
            company_id,
            members,
            employees,
            storage,
            uploads,
            ana,
            joao,
            pedro,
        }
    }

    async fn call(
        &self,
        who: As,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        let response = self.raw(who, request).await;
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn raw(&self, who: As, mut request: Request<Body>) -> axum::response::Response {
        let (caller, actor) = match who {
            As::Owner => (
                Caller::new(None, CallerKind::User(self.ana)),
                Actor::user(None, self.ana, self.company_id, true, BTreeSet::new()),
            ),
            As::Member(user_id, permissions) => (
                Caller::new(None, CallerKind::User(user_id)),
                Actor::user(None, user_id, self.company_id, false, granted(permissions)),
            ),
            As::Key(permissions) => {
                let key_id = Uuid::now_v7();
                (
                    Caller::new(None, CallerKind::Integration(key_id)),
                    Actor::integration(None, key_id, self.company_id, granted(permissions)),
                )
            }
            As::Stranger => (
                Caller::new(None, CallerKind::User(self.ana)),
                Actor::user(None, self.ana, Uuid::now_v7(), true, BTreeSet::new()),
            ),
            As::SamePersonElsewhere(user_id) => (
                Caller::new(None, CallerKind::User(user_id)),
                Actor::user(None, user_id, Uuid::now_v7(), false, BTreeSet::new()),
            ),
            As::Assistant(user_id, permissions, scope) => (
                Caller::new(None, CallerKind::User(user_id)),
                Actor::assistant(
                    None,
                    user_id,
                    self.company_id,
                    false,
                    granted(permissions),
                    AssistantReach::Only(granted(scope)),
                    Uuid::now_v7(),
                ),
            ),
        };
        request.extensions_mut().insert(caller);
        request.extensions_mut().insert(actor);
        self.router.clone().oneshot(request).await.unwrap()
    }

    async fn owner(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.call(As::Owner, method, uri, body).await
    }

    async fn created(&self, who: As, uri: &str, body: Value) -> Value {
        let (status, body) = self.call(who, Method::POST, uri, Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["data"].clone()
    }

    async fn area(&self, name: &str) -> Value {
        self.created(As::Owner, "/areas", json!({ "name": name }))
            .await
    }

    async fn sector(
        &self,
        area: &Value,
        name: &str,
        frequency: i32,
        caretakers: Vec<Uuid>,
    ) -> Value {
        self.created(
            As::Owner,
            "/sectors",
            json!({
                "area_id": area["id"],
                "name": name,
                "caretaker_ids": caretakers,
                "frequency_days": frequency
            }),
        )
        .await
    }

    async fn task(
        &self,
        area: &Value,
        responsibles: Vec<Uuid>,
        deadline: Option<NaiveDate>,
    ) -> Value {
        self.created(
            As::Owner,
            "/tasks",
            json!({
                "title": "Trocar lâmpada da moega",
                "area_id": area["id"],
                "responsible_ids": responsibles,
                "deadline": deadline
            }),
        )
        .await
    }

    async fn status(&self, who: As, task: &Value, body: Value) -> (StatusCode, Value) {
        let uri = format!("/tasks/{}/status", task["id"].as_str().unwrap());
        self.call(who, Method::POST, &uri, Some(body)).await
    }

    async fn observe(&self, sector: &Value, situation: &str, action: Option<Value>) -> Value {
        self.created(
            As::Owner,
            "/observations",
            json!({
                "sector_id": sector["id"],
                "text": "Visto na ronda",
                "situation": situation,
                "action": action
            }),
        )
        .await
    }
}

fn error_of(body: &Value) -> (&str, &str) {
    (
        body["error"]["field"]
            .as_str()
            .unwrap_or(body["error"]["code"].as_str().unwrap()),
        body["error"]["message"].as_str().unwrap(),
    )
}

fn ids(body: &Value) -> Vec<String> {
    body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_string())
        .collect()
}

#[sqlx::test(migrations = false)]
async fn a_task_the_next_version_left_without_area_is_read_listed_summed_and_edited(pool: PgPool) {
    let api = Api::new(&pool).await;
    let joao = As::Member(api.joao, &[]);
    let area = api.area("Geral").await;
    api.task(&area, vec![api.joao], None).await;
    let loose = api.task(&area, vec![api.joao], None).await;
    sqlx::query("UPDATE tasks.tasks SET area_id = NULL WHERE number = 2")
        .execute(&pool)
        .await
        .unwrap();
    let uri = format!("/tasks/{}", loose["id"].as_str().unwrap());

    let (_, read) = api.owner(Method::GET, &uri, None).await;
    let (_, all) = api.owner(Method::GET, "/tasks", None).await;
    let (_, mine) = api.call(joao, Method::GET, "/tasks/mine", None).await;
    let (_, summary) = api.owner(Method::GET, "/tasks/summary", None).await;
    let found = json!({
        "task_id": loose["id"],
        "text": "Correia rompida",
        "situation": "severe",
        "action": { "title": "Trocar a correia", "responsible_ids": [api.pedro] }
    });
    let observation = api.created(joao, "/observations", found).await;
    let opened = observation["opened_task"]["id"].as_str().unwrap();
    let (_, opened) = api
        .owner(Method::GET, &format!("/tasks/{opened}"), None)
        .await;
    let (_, retitled) = api
        .owner(Method::PATCH, &uri, Some(json!({ "title": "Varrer" })))
        .await;
    let (_, placed) = api
        .owner(Method::PATCH, &uri, Some(json!({ "area_id": area["id"] })))
        .await;

    assert_eq!(read["data"]["area"], Value::Null);
    assert_eq!(ids(&all).len(), 2);
    assert_eq!(ids(&mine).len(), 2);
    let lines = summary["data"]["areas"].as_array().unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["name"], "Geral");
    assert_eq!(
        (&lines[1]["id"], &lines[1]["name"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(lines[1]["figures"]["open"], 1);
    assert_eq!(opened["data"]["area"], Value::Null);
    assert_eq!(retitled["data"]["title"], "Varrer");
    assert_eq!(retitled["data"]["area"], Value::Null);
    assert_eq!(placed["data"]["area"]["name"], "Geral");
}

#[sqlx::test(migrations = false)]
async fn ac1_the_first_task_is_number_1_to_do_requested_by_ana_and_shows_in_each_responsibles_list(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Silos e Armazenagem").await;

    let task = api
        .created(
            As::Member(api.ana, &["task:create"]),
            "/tasks",
            json!({
                "title": "Trocar lâmpada da moega",
                "area_id": area["id"],
                "responsible_ids": [api.joao, api.pedro],
                "priority": "high",
                "deadline": day(3)
            }),
        )
        .await;
    let (_, joaos) = api
        .call(As::Member(api.joao, &[]), Method::GET, "/tasks/mine", None)
        .await;
    let (_, pedros) = api
        .call(As::Member(api.pedro, &[]), Method::GET, "/tasks/mine", None)
        .await;

    assert_eq!(task["number"], 1);
    assert_eq!(task["status"], "to_do");
    assert_eq!(task["priority"], "high");
    assert_eq!(task["situation"], "on_schedule");
    assert_eq!(
        task["area"],
        json!({ "id": area["id"], "name": "Silos e Armazenagem" })
    );
    assert_eq!(task["sector"], Value::Null);
    assert_eq!(
        task["requester"],
        json!({ "user_id": api.ana, "name": "Ana", "member": true })
    );
    assert_eq!(task["responsibles"][1]["name"], "Pedro");
    assert_eq!(
        task["origin"],
        json!({ "kind": "manual", "observation_id": null })
    );
    assert_eq!(ids(&joaos), [task["id"].as_str().unwrap()]);
    assert_eq!(ids(&pedros), [task["id"].as_str().unwrap()]);
}

#[sqlx::test(migrations = false)]
async fn ac2_a_task_without_title_responsibles_members_or_an_active_area_is_invalid_on_its_field(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let removed = api.area("Antiga").await;
    api.owner(
        Method::DELETE,
        &format!("/areas/{}", removed["id"].as_str().unwrap()),
        None,
    )
    .await;
    let body = |title: &str, area: &Value, responsibles: Vec<Uuid>| json!({ "title": title, "area_id": area["id"], "responsible_ids": responsibles });

    let cases = [
        (
            body("", &area, vec![api.joao]),
            ("title", "Informe a tarefa."),
        ),
        (
            body("Varrer", &area, vec![]),
            ("responsible_ids", "Escolha pelo menos um responsável."),
        ),
        (
            body("Varrer", &area, vec![Uuid::now_v7()]),
            (
                "responsible_ids",
                "Escolha um membro ou um funcionário atual da companhia.",
            ),
        ),
        (
            body("Varrer", &removed, vec![api.joao]),
            ("area_id", "Escolha uma área ativa."),
        ),
    ];
    for (request, expected) in cases {
        let (status, answer) = api.owner(Method::POST, "/tasks", Some(request)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["code"], "invalid");
        assert_eq!(error_of(&answer), expected);
    }
}

#[sqlx::test(migrations = false)]
async fn ac3_the_situation_and_days_late_follow_the_deadline_and_the_conclusion(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let joao = api.joao;
    let tomorrow = api.task(&area, vec![joao], Some(day(1))).await;
    let due_today = api.task(&area, vec![joao], Some(day(0))).await;
    let overdue = api.task(&area, vec![joao], Some(day(-2))).await;
    let on_time = api.task(&area, vec![joao], Some(day(-2))).await;
    let late = api.task(&area, vec![joao], Some(day(-2))).await;
    let canceled = api.task(&area, vec![joao], Some(day(-2))).await;
    let no_deadline = api.task(&area, vec![joao], None).await;
    api.status(
        As::Owner,
        &on_time,
        json!({ "status": "done", "concluded_on": day(-2) }),
    )
    .await;
    let (_, late) = api
        .status(
            As::Owner,
            &late,
            json!({ "status": "done", "concluded_on": day(-1) }),
        )
        .await;
    let (_, canceled) = api
        .status(
            As::Owner,
            &canceled,
            json!({ "status": "canceled", "reason": "Duplicada" }),
        )
        .await;
    let (_, on_time) = api
        .owner(
            Method::GET,
            &format!("/tasks/{}", on_time["id"].as_str().unwrap()),
            None,
        )
        .await;

    let reading = |task: &Value| (task["situation"].clone(), task["days_late"].clone());
    assert_eq!(reading(&tomorrow), (json!("on_schedule"), Value::Null));
    assert_eq!(reading(&due_today), (json!("due_today"), json!(0)));
    assert_eq!(reading(&overdue), (json!("overdue"), json!(2)));
    assert_eq!(reading(&on_time["data"]), (json!("on_time"), Value::Null));
    assert_eq!(reading(&late["data"]), (json!("late"), json!(1)));
    assert_eq!(reading(&canceled["data"]), (Value::Null, Value::Null));
    assert_eq!(reading(&no_deadline), (Value::Null, Value::Null));
}

#[sqlx::test(migrations = false)]
async fn ac4_concluding_takes_today_by_default_an_earlier_date_and_refuses_a_future_one(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let first = api.task(&area, vec![api.joao], None).await;
    let second = api.task(&area, vec![api.joao], None).await;
    let third = api.task(&area, vec![api.joao], None).await;
    let joao = As::Member(api.joao, &[]);

    let (_, today_body) = api.status(joao, &first, json!({ "status": "done" })).await;
    let (_, earlier) = api
        .status(
            joao,
            &second,
            json!({ "status": "done", "concluded_on": day(-1) }),
        )
        .await;
    let (future, refused) = api
        .status(
            joao,
            &third,
            json!({ "status": "done", "concluded_on": day(1) }),
        )
        .await;

    assert_eq!(today_body["data"]["concluded_on"], json!(today()));
    assert_eq!(earlier["data"]["concluded_on"], json!(day(-1)));
    assert_eq!(future, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error_of(&refused),
        (
            "concluded_on",
            "A data de conclusão não pode ser no futuro."
        )
    );
}

#[sqlx::test(migrations = false)]
async fn ac5_no_route_deletes_a_task_canceling_needs_a_reason_and_reopening_clears(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], Some(day(-1))).await;
    let concluded = api.task(&area, vec![api.joao], None).await;
    let uri = format!("/tasks/{}", task["id"].as_str().unwrap());
    let manager = As::Member(api.ana, &["task:update", "task:read"]);

    let (deleted, _) = api.owner(Method::DELETE, &uri, None).await;
    let (no_reason, refused) = api
        .status(manager, &task, json!({ "status": "canceled" }))
        .await;
    let (_, canceled) = api
        .status(
            manager,
            &task,
            json!({ "status": "canceled", "reason": "Pedido em duplicidade" }),
        )
        .await;
    let (_, summary) = api.call(manager, Method::GET, "/tasks/summary", None).await;
    let (_, reopened) = api
        .status(manager, &task, json!({ "status": "to_do" }))
        .await;
    api.status(manager, &concluded, json!({ "status": "done" }))
        .await;
    let (cancel_done, task_concluded) = api
        .status(
            manager,
            &concluded,
            json!({ "status": "canceled", "reason": "Errada" }),
        )
        .await;
    let (_, reopened_done) = api
        .status(manager, &concluded, json!({ "status": "in_progress" }))
        .await;

    assert_eq!(deleted, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(no_reason, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error_of(&refused),
        ("reason", "Informe o motivo do cancelamento.")
    );
    assert_eq!(canceled["data"]["status"], "canceled");
    assert_eq!(canceled["data"]["cancel_reason"], "Pedido em duplicidade");
    assert_eq!(summary["data"]["total"]["open"], 1);
    assert_eq!(summary["data"]["total"]["overdue"], 0);
    assert_eq!(reopened["data"]["status"], "to_do");
    assert_eq!(reopened["data"]["cancel_reason"], Value::Null);
    assert_eq!(cancel_done, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(task_concluded["error"]["code"], "task_concluded");
    assert_eq!(
        task_concluded["error"]["message"],
        "Uma tarefa concluída não pode ser cancelada. Reabra a tarefa antes."
    );
    assert_eq!(reopened_done["data"]["concluded_on"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn ac6_the_summary_counts_a_shared_task_once_per_responsible_and_once_in_the_total(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Silos e Armazenagem").await;
    let shared = api
        .task(&area, vec![api.joao, api.pedro], Some(day(0)))
        .await;
    for concluded_on in [day(-1), day(0)] {
        let task = api.task(&area, vec![api.joao], Some(day(-1))).await;
        api.status(
            As::Owner,
            &task,
            json!({ "status": "done", "concluded_on": concluded_on }),
        )
        .await;
    }
    let month = today().format("%Y-%m").to_string();

    let (status, summary) = api
        .call(
            As::Member(api.ana, &["task:read"]),
            Method::GET,
            &format!("/tasks/summary?month={month}"),
            None,
        )
        .await;
    let (bad, invalid) = api
        .owner(Method::GET, "/tasks/summary?month=10-2026", None)
        .await;

    assert_eq!(status, StatusCode::OK, "{summary}");
    let data = &summary["data"];
    assert_eq!(data["month"], month);
    assert_eq!(data["total"]["open"], 1);
    assert_eq!(data["total"]["due_today"], 1);
    assert_eq!(data["total"]["created_in_month"], 3);
    assert_eq!(data["responsibles"][0]["name"], "João");
    assert_eq!(data["responsibles"][0]["figures"]["created_in_month"], 3);
    assert_eq!(data["responsibles"][1]["name"], "Pedro");
    assert_eq!(data["responsibles"][1]["figures"]["open"], 1);
    assert_eq!(data["areas"][0]["name"], "Silos e Armazenagem");
    assert!(shared["id"].is_string());
    if day(-1).format("%Y-%m").to_string() == month {
        assert_eq!(data["total"]["concluded_in_month"], 2);
        assert_eq!(data["total"]["on_time_percent"], 50);
    }
    assert_eq!(bad, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error_of(&invalid),
        ("month", "Informe o mês no formato AAAA-MM.")
    );
}

#[sqlx::test(migrations = false)]
async fn ac7_a_responsible_without_task_permissions_moves_and_observes_his_task_only(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let seven = api.task(&area, vec![api.joao], None).await;
    let eight = api.task(&area, vec![api.pedro], None).await;
    let joao = As::Member(api.joao, &[]);
    let path = |task: &Value| format!("/tasks/{}", task["id"].as_str().unwrap());

    let (opened, _) = api.call(joao, Method::GET, &path(&seven), None).await;
    let (started, _) = api
        .status(joao, &seven, json!({ "status": "in_progress" }))
        .await;
    let (concluded, _) = api.status(joao, &seven, json!({ "status": "done" })).await;
    let (observed, observation) = api
        .call(
            joao,
            Method::POST,
            "/observations",
            Some(json!({ "task_id": seven["id"], "text": "Lâmpada trocada", "situation": "done" })),
        )
        .await;
    let (others, _) = api.call(joao, Method::GET, &path(&eight), None).await;
    let (unknown, _) = api
        .call(
            joao,
            Method::GET,
            &format!("/tasks/{}", Uuid::now_v7()),
            None,
        )
        .await;
    let (deadline, _) = api
        .call(
            joao,
            Method::PATCH,
            &path(&seven),
            Some(json!({ "deadline": day(5) })),
        )
        .await;
    let (responsibles, _) = api
        .call(
            joao,
            Method::PATCH,
            &path(&seven),
            Some(json!({ "responsible_ids": [api.pedro] })),
        )
        .await;
    let (reopen, _) = api.status(joao, &seven, json!({ "status": "to_do" })).await;
    let (cancel, _) = api
        .status(
            joao,
            &eight,
            json!({ "status": "canceled", "reason": "Não" }),
        )
        .await;
    let (his_observations, listed) = api
        .call(
            joao,
            Method::GET,
            &format!("/observations?task_id={}", seven["id"].as_str().unwrap()),
            None,
        )
        .await;

    assert_eq!(opened, StatusCode::OK);
    assert_eq!(started, StatusCode::OK);
    assert_eq!(concluded, StatusCode::OK);
    assert_eq!(observed, StatusCode::CREATED, "{observation}");
    assert_eq!(
        observation["data"]["record_of"],
        json!({ "kind": "task", "id": seven["id"] })
    );
    for status in [others, unknown, deadline, responsibles, reopen, cancel] {
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    assert_eq!(his_observations, StatusCode::OK);
    assert_eq!(listed["meta"]["total"], 1);
}

#[sqlx::test(migrations = false)]
async fn ac8_a_member_who_left_stays_on_his_tasks_is_listed_as_former_and_never_named_again(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let his = api.task(&area, vec![api.pedro], None).await;
    api.task(&area, vec![api.joao], None).await;
    api.members.leave(api.company_id, api.pedro);

    let (_, task) = api
        .owner(
            Method::GET,
            &format!("/tasks/{}", his["id"].as_str().unwrap()),
            None,
        )
        .await;
    let (_, former) = api
        .owner(Method::GET, "/tasks?former_responsible=true", None)
        .await;
    let (refused, answer) = api
        .owner(
            Method::POST,
            "/tasks",
            Some(
                json!({ "title": "Varrer", "area_id": area["id"], "responsible_ids": [api.pedro] }),
            ),
        )
        .await;
    api.members.purge(api.company_id, api.pedro);
    let (_, purged) = api
        .owner(
            Method::GET,
            &format!("/tasks/{}", his["id"].as_str().unwrap()),
            None,
        )
        .await;

    assert_eq!(
        task["data"]["responsibles"],
        json!([{ "kind": "member", "id": api.pedro, "user_id": api.pedro, "name": "Pedro",
            "member": false, "access": false, "status": "removed" }])
    );
    assert_eq!(ids(&former), [his["id"].as_str().unwrap()]);
    assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error_of(&answer),
        (
            "responsible_ids",
            "Escolha um membro ou um funcionário atual da companhia."
        )
    );
    assert_eq!(purged["data"]["responsibles"][0]["name"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn ac10_every_task_change_records_its_action_with_the_free_texts_as_personal_fields(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let uri = format!("/tasks/{}", task["id"].as_str().unwrap());
    api.owner(Method::PATCH, &uri, Some(json!({ "notes": "Ligar antes" })))
        .await;
    api.owner(Method::PATCH, &uri, Some(json!({ "notes": "Ligar antes" })))
        .await;
    api.status(
        As::Owner,
        &task,
        json!({ "status": "canceled", "reason": "Duplicada" }),
    )
    .await;

    let recorded: Vec<_> = actions(&pool)
        .await
        .into_iter()
        .filter(|action| action.action.starts_with("tasks.task."))
        .collect();

    let names: Vec<&str> = recorded
        .iter()
        .map(|action| action.action.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "tasks.task.register",
            "tasks.task.update",
            "tasks.task.change_status"
        ]
    );
    for action in &recorded {
        assert_eq!(
            action.personal_fields,
            ["/title", "/description", "/notes", "/cancel_reason"]
        );
        assert!(action.subject_ids.is_empty());
    }
    assert_eq!(
        recorded[2].after.as_ref().unwrap()["cancel_reason"],
        "Duplicada"
    );
}

#[sqlx::test(migrations = false)]
async fn ac11_each_company_sees_only_its_own_areas_tasks_sectors_and_observations(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let sector = api.sector(&area, "Oficina", 7, vec![]).await;
    let task = api.task(&area, vec![api.joao], None).await;
    let observation = api.observe(&sector, "ok", None).await;

    let mut found = Vec::new();
    for uri in [
        format!("/areas/{}", area["id"].as_str().unwrap()),
        format!("/sectors/{}", sector["id"].as_str().unwrap()),
        format!("/tasks/{}", task["id"].as_str().unwrap()),
        format!("/observations/{}", observation["id"].as_str().unwrap()),
    ] {
        found.push(api.call(As::Stranger, Method::GET, &uri, None).await.0);
    }
    let mut totals = Vec::new();
    for uri in ["/areas", "/sectors", "/tasks", "/observations"] {
        totals
            .push(api.call(As::Stranger, Method::GET, uri, None).await.1["meta"]["total"].clone());
    }

    assert!(
        found.iter().all(|status| *status == StatusCode::NOT_FOUND),
        "{found:?}"
    );
    assert_eq!(totals, [json!(0), json!(0), json!(0), json!(0)]);
}

#[sqlx::test(migrations = false)]
async fn ac13_sector_names_caretakers_and_frequency_are_checked_and_an_area_with_sectors_stays(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Barracão").await;
    let sector = api.sector(&area, "Oficina", 7, vec![api.joao]).await;
    let post = |body: Value| api.owner(Method::POST, "/sectors", Some(body));

    let (repeated, name_in_use) =
        post(json!({ "area_id": area["id"], "name": "OFICINA", "frequency_days": 1 })).await;
    let (four, too_many) = post(json!({
        "area_id": area["id"],
        "name": "Depósito",
        "caretaker_ids": [api.ana, api.joao, api.pedro, Uuid::now_v7()],
        "frequency_days": 1
    }))
    .await;
    let (zero, frequency) =
        post(json!({ "area_id": area["id"], "name": "Depósito", "frequency_days": 0 })).await;
    let (removing, in_use) = api
        .owner(
            Method::DELETE,
            &format!("/areas/{}", area["id"].as_str().unwrap()),
            None,
        )
        .await;

    assert_eq!(sector["area"]["name"], "Barracão");
    assert_eq!(
        sector["caretakers"],
        json!([{
            "kind": "member", "id": api.joao, "user_id": api.joao, "name": "João",
            "member": true, "access": true, "status": "active"
        }])
    );
    assert_eq!(repeated, StatusCode::CONFLICT);
    assert_eq!(name_in_use["error"]["code"], "sector_name_in_use");
    assert_eq!(
        name_in_use["error"]["message"],
        "Já existe um setor com este nome."
    );
    assert_eq!(four, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error_of(&too_many),
        (
            "caretaker_ids",
            "Escolha no máximo 3 responsáveis pelo setor."
        )
    );
    assert_eq!(zero, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error_of(&frequency),
        (
            "frequency_days",
            "Informe de quantos em quantos dias o setor é vistoriado."
        )
    );
    assert_eq!(removing, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(in_use["error"]["code"], "area_in_use");
}

#[sqlx::test(migrations = false)]
async fn areas_and_sectors_are_read_by_any_member_not_a_key_and_changed_only_with_sector_permissions(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let sector = api.sector(&area, "Oficina", 7, vec![]).await;
    let joao = As::Member(api.joao, &[]);
    let area_uri = format!("/areas/{}", area["id"].as_str().unwrap());
    let sector_uri = format!("/sectors/{}", sector["id"].as_str().unwrap());

    let (read_area, _) = api.call(joao, Method::GET, &area_uri, None).await;
    let (read_sectors, _) = api.call(joao, Method::GET, "/sectors", None).await;
    let key = As::Key(&["sector:create", "sector:update", "sector:delete"]);
    let mut by_key = Vec::new();
    for uri in ["/areas", area_uri.as_str(), "/sectors", sector_uri.as_str()] {
        let (status, body) = api.call(key, Method::GET, uri, None).await;
        by_key.push((status, body["error"]["code"].clone()));
    }
    let (create, _) = api
        .call(
            joao,
            Method::POST,
            "/areas",
            Some(json!({ "name": "Nova" })),
        )
        .await;
    let (rename, _) = api
        .call(
            joao,
            Method::PATCH,
            &sector_uri,
            Some(json!({ "name": "Nova" })),
        )
        .await;
    let (unknown_field, _) = api
        .owner(
            Method::PATCH,
            &sector_uri,
            Some(json!({ "company_id": Uuid::now_v7() })),
        )
        .await;
    let (_, renamed) = api
        .owner(
            Method::PATCH,
            &sector_uri,
            Some(json!({ "name": "Oficina mecânica", "what_to_look_at": null })),
        )
        .await;
    let (removed, gone) = api.owner(Method::DELETE, &sector_uri, None).await;
    let (_, with_removed) = api
        .owner(Method::GET, "/sectors?include_removed=true", None)
        .await;

    assert_eq!((read_area, read_sectors), (StatusCode::OK, StatusCode::OK));
    for answer in by_key {
        assert_eq!(answer, (StatusCode::FORBIDDEN, json!("forbidden")));
    }
    assert_eq!(
        (create, rename),
        (StatusCode::FORBIDDEN, StatusCode::FORBIDDEN)
    );
    assert_eq!(unknown_field, StatusCode::BAD_REQUEST);
    assert_eq!(renamed["data"]["name"], "Oficina mecânica");
    assert_eq!(renamed["data"]["what_to_look_at"], Value::Null);
    assert_eq!(removed, StatusCode::OK);
    assert!(gone["data"]["deleted_at"].is_string());
    assert_eq!(with_removed["meta"]["total"], 1);
}

#[sqlx::test(migrations = false)]
async fn ac14_an_observation_is_saved_today_by_its_author_and_refused_without_text_or_in_the_future(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Barracão").await;
    let barracao = api.sector(&area, "Barracão", 1, vec![]).await;
    let ana = As::Member(api.ana, &["observation:create"]);
    let body = |text: &str, date: Option<NaiveDate>| {
        json!({
            "sector_id": barracao["id"],
            "point": "telhado",
            "situation": "moderate",
            "text": text,
            "date": date
        })
    };

    let saved = api
        .created(
            ana,
            "/observations",
            body("Goteira sobre os sacos de adubo", None),
        )
        .await;
    let (_, without_text) = api
        .call(ana, Method::POST, "/observations", Some(body(" ", None)))
        .await;
    let (_, future) = api
        .call(
            ana,
            Method::POST,
            "/observations",
            Some(body("Goteira", Some(day(1)))),
        )
        .await;
    let (key, _) = api
        .call(
            As::Key(&["observation:create"]),
            Method::POST,
            "/observations",
            Some(body("Goteira", None)),
        )
        .await;

    assert_eq!(saved["date"], json!(today()));
    assert_eq!(
        saved["author"],
        json!({ "user_id": api.ana, "name": "Ana", "member": true })
    );
    assert_eq!(saved["point"], "telhado");
    assert_eq!(saved["situation"], "moderate");
    assert_eq!(
        saved["record_of"],
        json!({ "kind": "inspection", "id": null })
    );
    assert_eq!(saved["sector"]["area"]["name"], "Barracão");
    assert_eq!(saved["opened_task"], Value::Null);
    assert_eq!(
        error_of(&without_text),
        ("text", "Descreva o que foi visto.")
    );
    assert_eq!(
        error_of(&future),
        ("date", "A data não pode ser no futuro.")
    );
    assert_eq!(key, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn ac17_a_severe_finding_opens_the_next_task_and_shows_it_as_it_changes(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Silos e Armazenagem").await;
    let silo = api.sector(&area, "Silo 2", 1, vec![api.pedro]).await;
    api.task(&area, vec![api.joao], None).await;
    let inspector = As::Member(api.ana, &["observation:create"]);

    let observation = api
        .created(
            inspector,
            "/observations",
            json!({
                "sector_id": silo["id"],
                "text": "Escada do silo 2 solta",
                "situation": "severe",
                "action": { "title": "Fixar a escada", "responsible_ids": [api.joao], "deadline": day(1) }
            }),
        )
        .await;
    let opened = observation["opened_task"].clone();
    let (_, task) = api
        .owner(
            Method::GET,
            &format!("/tasks/{}", opened["id"].as_str().unwrap()),
            None,
        )
        .await;
    api.status(
        As::Member(api.joao, &[]),
        &opened,
        json!({ "status": "in_progress" }),
    )
    .await;
    let (_, again) = api
        .call(
            inspector,
            Method::GET,
            &format!("/observations/{}", observation["id"].as_str().unwrap()),
            None,
        )
        .await;
    let (_, without_action) = api
        .call(
            inspector,
            Method::POST,
            "/observations",
            Some(
                json!({ "sector_id": silo["id"], "text": "Correia solta", "situation": "severe" }),
            ),
        )
        .await;
    let (_, ok_with_action) = api
        .call(
            inspector,
            Method::POST,
            "/observations",
            Some(json!({
                "sector_id": silo["id"],
                "text": "Tudo certo",
                "situation": "ok",
                "action": { "title": "Nada" }
            })),
        )
        .await;

    assert_eq!(opened["number"], 2);
    assert_eq!(opened["status"], "to_do");
    assert_eq!(opened["deadline"], json!(day(1)));
    let task = &task["data"];
    assert_eq!(task["priority"], "high");
    assert_eq!(task["area"]["id"], area["id"]);
    assert_eq!(task["sector"]["id"], silo["id"]);
    assert_eq!(task["requester"]["user_id"], json!(api.ana));
    assert_eq!(
        task["origin"],
        json!({ "kind": "observation", "observation_id": observation["id"] })
    );
    assert_eq!(again["data"]["opened_task"]["status"], "in_progress");
    assert_eq!(
        error_of(&without_action),
        ("action", "Uma observação grave precisa de uma ação.")
    );
    assert_eq!(
        error_of(&ok_with_action),
        (
            "action",
            "Só uma observação leve, média ou grave abre uma tarefa."
        )
    );
}

#[sqlx::test(migrations = false)]
async fn ac15_ac16_ac18_the_days_report_scores_each_sector_and_lists_what_was_not_visited(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let barracao_area = api.area("Barracão").await;
    let animais = api.area("Animais").await;
    let barracao = api
        .sector(&barracao_area, "Barracão", 1, vec![api.joao])
        .await;
    let oficina = api
        .sector(&barracao_area, "Oficina", 1, vec![api.joao])
        .await;
    let ninho = api.sector(&animais, "Ninho", 1, vec![]).await;
    let galinheiro = api.sector(&animais, "Galinheiro", 1, vec![]).await;
    api.observe(&barracao, "minor", None).await;
    api.observe(&barracao, "moderate", None).await;
    for _ in 0..3 {
        api.observe(&oficina, "severe", Some(json!({ "title": "Consertar" })))
            .await;
    }
    api.observe(&ninho, "ok", None).await;
    api.observe(&ninho, "done", None).await;
    let uri = format!("/daily-reports/{}", today());

    let (status, report) = api
        .call(
            As::Member(api.pedro, &["observation:read"]),
            Method::GET,
            &uri,
            None,
        )
        .await;
    let (forbidden, _) = api
        .call(
            As::Member(api.pedro, &["observation:create"]),
            Method::GET,
            &uri,
            None,
        )
        .await;
    let (future, invalid) = api
        .owner(Method::GET, &format!("/daily-reports/{}", day(1)), None)
        .await;

    assert_eq!(status, StatusCode::OK, "{report}");
    let data = &report["data"];
    assert_eq!(
        data["inspected_by"],
        json!([{ "user_id": api.ana, "name": "Ana", "member": true }])
    );
    assert_eq!(data["areas"][0]["name"], "Animais");
    assert_eq!(data["areas"][0]["sectors"][0]["name"], "Ninho");
    assert_eq!(data["areas"][0]["sectors"][0]["score"], 5.0);
    assert_eq!(data["areas"][1]["sectors"][0]["name"], "Barracão");
    assert_eq!(data["areas"][1]["sectors"][0]["score"], 3.5);
    let oficina_line = &data["areas"][1]["sectors"][1];
    assert_eq!(oficina_line["score"], 1.0);
    assert_eq!(oficina_line["points"][0]["point"], Value::Null);
    assert_eq!(
        oficina_line["points"][0]["observations"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert!(oficina_line["points"][0]["observations"][0]["opened_task"]["number"].is_number());
    assert_eq!(
        data["not_visited"],
        json!([{
            "sector": { "id": galinheiro["id"], "name": "Galinheiro" },
            "area": { "id": animais["id"], "name": "Animais" },
            "last_observed_on": null
        }])
    );
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
    assert_eq!(future, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error_of(&invalid),
        ("date", "A data não pode ser no futuro.")
    );
}

#[sqlx::test(migrations = false)]
async fn list_filters_repeat_in_the_query_and_a_bad_value_answers_400(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let sector = api.sector(&area, "Oficina", 7, vec![]).await;
    let first = api.task(&area, vec![api.joao], None).await;
    let second = api.task(&area, vec![api.joao], None).await;
    api.task(&area, vec![api.joao], None).await;
    api.status(As::Owner, &first, json!({ "status": "done" }))
        .await;
    api.status(As::Owner, &second, json!({ "status": "in_progress" }))
        .await;
    api.observe(&sector, "minor", None).await;
    api.observe(&sector, "ok", None).await;
    api.observe(&sector, "moderate", None).await;

    let (_, tasks) = api
        .owner(
            Method::GET,
            "/tasks?status=done&status=in_progress&per_page=1",
            None,
        )
        .await;
    let (_, observations) = api
        .owner(
            Method::GET,
            "/observations?situation=minor&situation=moderate&record_of=inspection",
            None,
        )
        .await;
    let (bad_status, _) = api.owner(Method::GET, "/tasks?status=feita", None).await;
    let (bad_page, _) = api.owner(Method::GET, "/observations?page=um", None).await;
    let (no_reader, _) = api
        .call(
            As::Member(api.joao, &[]),
            Method::GET,
            "/observations",
            None,
        )
        .await;

    assert_eq!(
        tasks["meta"],
        json!({ "page": 1, "per_page": 1, "total": 2 })
    );
    assert_eq!(tasks["data"][0]["number"], 2);
    assert_eq!(observations["meta"]["total"], 2);
    assert_eq!(bad_status, StatusCode::BAD_REQUEST);
    assert_eq!(bad_page, StatusCode::BAD_REQUEST);
    assert_eq!(no_reader, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn an_observation_is_edited_with_observation_update_and_its_action_opens_a_task_once(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Barracão").await;
    let sector = api.sector(&area, "Oficina", 7, vec![api.pedro]).await;
    let observation = api.observe(&sector, "minor", None).await;
    let uri = format!("/observations/{}", observation["id"].as_str().unwrap());
    let author = As::Member(api.ana, &["observation:create"]);
    let editor = As::Member(api.joao, &["observation:update", "observation:read"]);

    let (by_author, _) = api
        .call(
            author,
            Method::PATCH,
            &uri,
            Some(json!({ "text": "Outra" })),
        )
        .await;
    let (unknown, _) = api
        .call(
            editor,
            Method::PATCH,
            &uri,
            Some(json!({ "author_id": api.joao })),
        )
        .await;
    let (_, edited) = api
        .call(
            editor,
            Method::PATCH,
            &uri,
            Some(json!({ "point": "calha", "situation": "moderate", "action": { "title": "Limpar a calha" } })),
        )
        .await;
    let (twice, again) = api
        .call(
            editor,
            Method::PATCH,
            &uri,
            Some(json!({ "action": { "title": "De novo" } })),
        )
        .await;

    assert_eq!(by_author, StatusCode::FORBIDDEN);
    assert_eq!(unknown, StatusCode::BAD_REQUEST);
    let data = &edited["data"];
    assert_eq!(data["point"], "calha");
    assert_eq!(data["situation"], "moderate");
    assert_eq!(data["opened_task"]["title"], "Limpar a calha");
    assert_eq!(data["opened_task"]["responsibles"][0]["name"], "Pedro");
    assert_eq!(twice, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error_of(&again).1,
        format!(
            "Esta observação já abriu a tarefa nº {}.",
            data["opened_task"]["number"]
        )
    );
}

#[sqlx::test(migrations = false)]
async fn minhas_tarefas_needs_no_permission_lists_only_his_open_tasks_and_refuses_a_key(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let joao = As::Member(api.joao, &[]);
    let no_deadline = api.task(&area, vec![api.joao], None).await;
    let tomorrow = api.task(&area, vec![api.joao], Some(day(1))).await;
    let today_task = api.task(&area, vec![api.joao], Some(day(0))).await;
    let late = api.task(&area, vec![api.joao], Some(day(-3))).await;
    let concluded = api.task(&area, vec![api.joao], Some(day(-1))).await;
    let canceled = api.task(&area, vec![api.joao], Some(day(-1))).await;
    let pedros = api.task(&area, vec![api.pedro], Some(day(-9))).await;
    let shared = api
        .task(&area, vec![api.pedro, api.joao], Some(day(2)))
        .await;
    api.status(As::Owner, &concluded, json!({ "status": "done" }))
        .await;
    api.status(
        As::Owner,
        &canceled,
        json!({ "status": "canceled", "reason": "Duplicada" }),
    )
    .await;

    let (status, mine) = api.call(joao, Method::GET, "/tasks/mine", None).await;
    let (key, _) = api
        .call(As::Key(&["task:read"]), Method::GET, "/tasks/mine", None)
        .await;
    let (too_many, _) = api
        .call(joao, Method::GET, "/tasks/mine?per_page=101", None)
        .await;
    let (zero, _) = api
        .call(joao, Method::GET, "/tasks/mine?per_page=0", None)
        .await;
    let (_, first_page) = api
        .call(joao, Method::GET, "/tasks/mine?per_page=2&page=1", None)
        .await;

    assert_eq!(status, StatusCode::OK, "{mine}");
    let expected = |tasks: [&Value; 5]| -> Vec<String> {
        tasks
            .iter()
            .map(|task| task["id"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        ids(&mine),
        expected([&late, &today_task, &tomorrow, &shared, &no_deadline])
    );
    assert_eq!(mine["meta"]["total"], 5);
    assert_eq!(mine["data"][0]["situation"], "overdue");
    assert_eq!(mine["data"][0]["days_late"], 3);
    assert_eq!(mine["data"][1]["situation"], "due_today");
    assert!(!ids(&mine).contains(&pedros["id"].as_str().unwrap().to_string()));
    assert_eq!(key, StatusCode::FORBIDDEN);
    assert_eq!(too_many, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(zero, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(first_page["data"].as_array().unwrap().len(), 2);
    assert_eq!(first_page["meta"]["total"], 5);
}

#[sqlx::test(migrations = false)]
async fn minhas_tarefas_never_shows_the_tasks_of_another_company_to_the_same_person(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;

    let elsewhere = As::SamePersonElsewhere(api.joao);

    let (status, answer) = api.call(elsewhere, Method::GET, "/tasks/mine", None).await;
    let (task_status, _) = api.call(elsewhere, Method::GET, "/tasks", None).await;
    let (get_status, _) = api
        .call(
            elsewhere,
            Method::GET,
            &format!("/tasks/{}", task["id"].as_str().unwrap()),
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(answer["meta"]["total"], 0);
    assert_eq!(task_status, StatusCode::FORBIDDEN);
    assert_eq!(get_status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn an_unknown_field_in_a_task_or_area_patch_answers_400_and_changes_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let task_uri = format!("/tasks/{}", task["id"].as_str().unwrap());
    let area_uri = format!("/areas/{}", area["id"].as_str().unwrap());

    let (by_status, _) = api
        .owner(
            Method::PATCH,
            &task_uri,
            Some(json!({ "title": "Outro", "status": "done" })),
        )
        .await;
    let (by_number, _) = api
        .owner(Method::PATCH, &task_uri, Some(json!({ "number": 99 })))
        .await;
    let (by_origin, _) = api
        .owner(
            Method::PATCH,
            &task_uri,
            Some(json!({ "origin": "manual" })),
        )
        .await;
    let (area_field, _) = api
        .owner(
            Method::PATCH,
            &area_uri,
            Some(json!({ "name": "Outra", "deleted_at": null })),
        )
        .await;
    let (_, unchanged) = api.owner(Method::GET, &task_uri, None).await;
    let (_, area_after) = api.owner(Method::GET, &area_uri, None).await;

    for refused in [by_status, by_number, by_origin, area_field] {
        assert_eq!(refused, StatusCode::BAD_REQUEST);
    }
    assert_eq!(unchanged["data"]["title"], "Trocar lâmpada da moega");
    assert_eq!(unchanged["data"]["number"], 1);
    assert_eq!(area_after["data"]["name"], "Geral");
}

#[sqlx::test(migrations = false)]
async fn badly_formed_task_bodies_and_pages_are_refused_without_writing(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let body = |change: Value| {
        let mut base = json!({
            "title": "Varrer",
            "area_id": area["id"],
            "responsible_ids": [api.joao]
        });
        for (key, value) in change.as_object().unwrap() {
            base[key] = value.clone();
        }
        base
    };

    let mut statuses = Vec::new();
    for change in [
        json!({ "priority": "urgent" }),
        json!({ "deadline": "17/10/2026" }),
        json!({ "area_id": "not-a-uuid" }),
        json!({ "responsible_ids": "joao" }),
    ] {
        statuses.push(
            api.owner(Method::POST, "/tasks", Some(body(change)))
                .await
                .0,
        );
    }
    let (too_long, long_answer) = api
        .owner(
            Method::POST,
            "/tasks",
            Some(body(json!({ "title": "t".repeat(201) }))),
        )
        .await;
    let (control, control_answer) = api
        .owner(
            Method::POST,
            "/tasks",
            Some(body(json!({ "title": "Var\u{7}rer" }))),
        )
        .await;
    let (per_page, _) = api.owner(Method::GET, "/tasks?per_page=101", None).await;
    let (page, _) = api.owner(Method::GET, "/tasks?page=0", None).await;
    let (_, listed) = api.owner(Method::GET, "/tasks", None).await;

    assert!(
        statuses
            .iter()
            .all(|status| *status == StatusCode::BAD_REQUEST),
        "{statuses:?}"
    );
    assert_eq!(too_long, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error_of(&long_answer).0, "title");
    assert_eq!(control, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error_of(&control_answer).0, "title");
    assert_eq!(per_page, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(page, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(listed["meta"]["total"], 0);
}

#[sqlx::test(migrations = false)]
async fn former_responsible_lists_nothing_while_everyone_is_still_a_member(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    api.task(&area, vec![api.joao], None).await;
    api.task(&area, vec![api.pedro, api.joao], None).await;

    let (status, none) = api
        .owner(Method::GET, "/tasks?former_responsible=true", None)
        .await;
    api.members.leave(api.company_id, api.pedro);
    let (_, one) = api
        .owner(Method::GET, "/tasks?former_responsible=true", None)
        .await;
    let (_, all) = api.owner(Method::GET, "/tasks", None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(none["meta"]["total"], 0);
    assert_eq!(one["meta"]["total"], 1);
    assert_eq!(all["meta"]["total"], 2);
}

#[sqlx::test(migrations = false)]
async fn the_summary_of_a_past_month_counts_its_conclusions_and_its_share_on_time(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Silos e Armazenagem").await;
    let first_of_this_month = today().with_day(1).unwrap();
    let last_month = first_of_this_month - Days::new(1);
    let month = last_month.format("%Y-%m").to_string();
    let on = |day: u32| last_month.with_day(day).unwrap();
    for (deadline, concluded) in [(on(20), on(15)), (on(20), on(20)), (on(10), on(15))] {
        let task = api.task(&area, vec![api.joao], Some(deadline)).await;
        api.status(
            As::Owner,
            &task,
            json!({ "status": "done", "concluded_on": concluded }),
        )
        .await;
    }
    let no_deadline = api.task(&area, vec![api.joao], None).await;
    api.status(
        As::Owner,
        &no_deadline,
        json!({ "status": "done", "concluded_on": on(5) }),
    )
    .await;
    let open = api.task(&area, vec![api.pedro], Some(day(-1))).await;

    let (status, summary) = api
        .call(
            As::Member(api.ana, &["task:read"]),
            Method::GET,
            &format!("/tasks/summary?month={month}"),
            None,
        )
        .await;
    let (_, current) = api.owner(Method::GET, "/tasks/summary", None).await;

    assert_eq!(status, StatusCode::OK, "{summary}");
    let total = &summary["data"]["total"];
    assert_eq!(summary["data"]["month"], month);
    assert_eq!(total["concluded_in_month"], 4);
    assert_eq!(total["on_time_percent"], 67);
    assert_eq!(total["created_in_month"], 0);
    assert_eq!(total["open"], 1);
    assert_eq!(total["overdue"], 1);
    assert_eq!(summary["data"]["responsibles"][0]["name"], "João");
    assert_eq!(
        summary["data"]["responsibles"][0]["figures"]["concluded_in_month"],
        4
    );
    assert_eq!(summary["data"]["responsibles"][1]["name"], "Pedro");
    assert_eq!(
        summary["data"]["responsibles"][1]["figures"]["on_time_percent"],
        Value::Null
    );
    assert_eq!(current["data"]["total"]["concluded_in_month"], 0);
    assert_eq!(current["data"]["total"]["created_in_month"], 5);
    assert!(open["id"].is_string());
}

#[sqlx::test(migrations = false)]
async fn a_responsible_records_a_severe_finding_on_his_task_and_the_new_task_reaches_its_assignee(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Silos e Armazenagem").await;
    let his = api.task(&area, vec![api.joao], None).await;
    let joao = As::Member(api.joao, &[]);

    let (status, observation) = api
        .call(
            joao,
            Method::POST,
            "/observations",
            Some(json!({
                "task_id": his["id"],
                "text": "Correia rompida",
                "situation": "severe",
                "action": {
                    "title": "Trocar a correia",
                    "responsible_ids": [api.pedro],
                    "deadline": day(2)
                }
            })),
        )
        .await;
    let (_, pedros) = api
        .call(As::Member(api.pedro, &[]), Method::GET, "/tasks/mine", None)
        .await;
    let (without_action, refused) = api
        .call(
            joao,
            Method::POST,
            "/observations",
            Some(json!({ "task_id": his["id"], "text": "Outra", "situation": "severe" })),
        )
        .await;

    assert_eq!(status, StatusCode::CREATED, "{observation}");
    let opened = &observation["data"]["opened_task"];
    assert_eq!(opened["number"], 2);
    assert_eq!(opened["responsibles"][0]["name"], "Pedro");
    assert_eq!(pedros["meta"]["total"], 1);
    assert_eq!(pedros["data"][0]["title"], "Trocar a correia");
    assert_eq!(pedros["data"][0]["priority"], "high");
    assert_eq!(pedros["data"][0]["requester"]["user_id"], json!(api.joao));
    assert_eq!(pedros["data"][0]["area"]["id"], area["id"]);
    assert_eq!(pedros["data"][0]["sector"], Value::Null);
    assert_eq!(
        pedros["data"][0]["origin"]["observation_id"],
        observation["data"]["id"]
    );
    assert_eq!(without_action, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error_of(&refused),
        ("action", "Uma observação grave precisa de uma ação.")
    );
}

fn spec() -> Value {
    serde_json::to_value(ApiDoc::openapi()).unwrap()
}

#[test]
fn every_operation_has_a_unique_tasks_id_the_company_header_and_a_500() {
    let spec = spec();
    let mut ids = HashSet::new();
    for (path, methods) in spec["paths"].as_object().unwrap() {
        for (method, operation) in methods.as_object().unwrap() {
            let id = operation["operationId"].as_str().unwrap();
            assert!(id.starts_with("tasks_"), "{method} {path}: {id}");
            assert!(ids.insert(id.to_string()), "{id} repeats");
            assert_eq!(
                operation["parameters"][0]["$ref"], COMPANY_HEADER,
                "{method} {path}"
            );
            assert!(operation["responses"]["500"].is_object(), "{method} {path}");
        }
    }
    assert_eq!(ids.len(), 40);
}

#[test]
fn always_present_nullable_fields_are_required() {
    let spec = spec();
    let expected: [(&str, &[&str]); 4] = [
        (
            "TaskData",
            &[
                "description",
                "notes",
                "sector",
                "deadline",
                "concluded_on",
                "cancel_reason",
                "situation",
                "days_late",
            ],
        ),
        ("ObservationData", &["sector", "point", "opened_task"]),
        ("SectorData", &["what_to_look_at", "deleted_at"]),
        ("PersonData", &["name"]),
    ];
    for (schema, fields) in expected {
        let required = spec["components"]["schemas"][schema]["required"]
            .as_array()
            .unwrap();
        for field in fields {
            assert!(required.contains(&json!(field)), "{schema}.{field}");
        }
    }
}

const NOT_CURRENT: &str = "Escolha um membro ou um funcionário atual da companhia.";

impl Api {
    fn hire(&self, name: &str, account: Option<Uuid>) -> Uuid {
        let partner_id = Uuid::now_v7();
        self.employees
            .hire(self.company_id, partner_id, name, day(-30), account);
        partner_id
    }

    async fn task_of(&self, area: &Value, responsibles: Value) -> (StatusCode, Value) {
        self.owner(
            Method::POST,
            "/tasks",
            Some(json!({
                "title": "Limpar a moega",
                "area_id": area["id"],
                "responsibles": responsibles
            })),
        )
        .await
    }
}

fn keys(object: &Value) -> BTreeSet<String> {
    object.as_object().unwrap().keys().cloned().collect()
}

#[sqlx::test(migrations = false)]
async fn e2_an_employee_responsible_has_the_pinned_key_set_and_no_user_id(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Moega").await;
    let account = Uuid::now_v7();
    api.members.add(api.company_id, account, "Luiz");
    let luiz = api.hire("Luiz", Some(account));
    let pedro = api.hire("Pedro Silva", None);

    let (status, created) = api
        .task_of(
            &area,
            json!([{ "kind": "employee", "id": pedro }, { "kind": "member", "id": account }]),
        )
        .await;
    let (_, read) = api
        .owner(
            Method::GET,
            &format!("/tasks/{}", created["data"]["id"].as_str().unwrap()),
            None,
        )
        .await;

    assert_eq!(status, StatusCode::CREATED, "{created}");
    let responsibles = read["data"]["responsibles"].as_array().unwrap();
    for responsible in responsibles {
        assert_eq!(
            keys(responsible),
            [
                "access", "id", "kind", "member", "name", "status", "user_id"
            ]
            .map(String::from)
            .into(),
        );
    }
    assert_eq!(
        responsibles[0],
        json!({ "kind": "employee", "id": pedro, "user_id": null, "name": "Pedro Silva",
            "member": true, "access": false, "status": "active" })
    );
    // the member linked to Luiz's current record is stored as Luiz (canonical form)
    assert_eq!(responsibles[1]["kind"], "employee");
    assert_eq!(responsibles[1]["id"], json!(luiz));
    assert_eq!(responsibles[1]["user_id"], Value::Null);
    assert_eq!(responsibles[1]["access"], true);
    assert_eq!(read["data"]["caller_is_responsible"], false);
}

#[sqlx::test(migrations = false)]
async fn e2_another_companys_employee_is_refused_on_write_and_invisible_on_read(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Moega").await;
    let theirs = Uuid::now_v7();
    api.employees
        .hire(Uuid::now_v7(), theirs, "Carlos de Fora", day(-30), None);
    api.task_of(&area, json!([{ "kind": "member", "id": api.joao }]))
        .await;

    let (status, refused) = api
        .task_of(&area, json!([{ "kind": "employee", "id": theirs }]))
        .await;
    let (_, filtered) = api
        .owner(
            Method::GET,
            &format!("/tasks?responsible_kind=employee&responsible_id={theirs}"),
            None,
        )
        .await;
    let (_, unknown) = api
        .owner(
            Method::GET,
            &format!(
                "/tasks?responsible_kind=employee&responsible_id={}",
                Uuid::now_v7()
            ),
            None,
        )
        .await;
    let (_, people) = api.owner(Method::GET, "/tasks/people", None).await;
    let (_, all) = api.owner(Method::GET, "/tasks", None).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error_of(&refused), ("responsibles", NOT_CURRENT));
    assert_eq!(all["data"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["data"], json!([]));
    assert_eq!(filtered["data"], unknown["data"]);
    assert!(
        !people.to_string().contains(&theirs.to_string()),
        "{people}"
    );
}

#[sqlx::test(migrations = false)]
async fn e2_the_people_picker_has_the_pinned_key_set_and_refuses_an_integration_key(pool: PgPool) {
    let api = Api::new(&pool).await;
    let account = Uuid::now_v7();
    api.members.add(api.company_id, account, "Luiz");
    let luiz = api.hire("Luiz", Some(account));
    let gone = api.hire("Zé Antigo", None);
    api.employees.terminate(api.company_id, gone, day(-1));

    let (status, people) = api
        .call(
            As::Member(api.joao, &[]),
            Method::GET,
            "/tasks/people",
            None,
        )
        .await;
    let (key_status, _) = api
        .call(
            As::Key(&["task:read", "task:create"]),
            Method::GET,
            "/tasks/people",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{people}");
    let items = people["data"].as_array().unwrap();
    for item in items {
        assert_eq!(
            keys(item),
            ["access", "id", "kind", "name"].map(String::from).into()
        );
    }
    let luizes: Vec<&Value> = items.iter().filter(|item| item["name"] == "Luiz").collect();
    assert_eq!(
        luizes,
        [&json!({ "kind": "employee", "id": luiz, "name": "Luiz", "access": true })]
    );
    assert!(!people.to_string().contains(&gone.to_string()));
    assert_eq!(key_status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn e2_opened_task_says_whether_the_caller_is_responsible_through_his_linked_employee(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Silos").await;
    let silo = api.sector(&area, "Silo 1", 1, vec![api.pedro]).await;
    let account = Uuid::now_v7();
    api.members.add(api.company_id, account, "Luiz");
    let luiz = api.hire("Luiz", Some(account));
    let observation = api
        .observe(
            &silo,
            "severe",
            Some(json!({ "title": "Fixar a escada", "responsibles": [{ "kind": "employee", "id": luiz }] })),
        )
        .await;
    let uri = format!("/observations/{}", observation["id"].as_str().unwrap());
    let reader = As::Member(account, &["observation:read"]);

    let (_, linked) = api.call(reader, Method::GET, &uri, None).await;
    let (_, key) = api
        .call(As::Key(&["observation:read"]), Method::GET, &uri, None)
        .await;
    api.employees.link(api.company_id, luiz, None);
    let (_, unlinked) = api.call(reader, Method::GET, &uri, None).await;

    assert_eq!(
        observation["opened_task"]["responsibles"][0]["id"],
        json!(luiz)
    );
    assert_eq!(linked["data"]["opened_task"]["caller_is_responsible"], true);
    assert_eq!(key["data"]["opened_task"]["caller_is_responsible"], false);
    assert_eq!(
        unlinked["data"]["opened_task"]["caller_is_responsible"],
        false
    );
}

#[sqlx::test(migrations = false)]
async fn e2_a_findings_action_takes_responsibles_or_responsible_ids_never_both(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Silos").await;
    let silo = api.sector(&area, "Silo 1", 1, vec![api.pedro]).await;
    let pedro = api.hire("Pedro Silva", None);
    let gone = api.hire("Zé Antigo", None);
    api.employees.terminate(api.company_id, gone, day(-1));
    let finding = |action: Value| json!({ "sector_id": silo["id"], "text": "Correia solta", "situation": "moderate", "action": action });

    let (both, both_body) = api
        .owner(
            Method::POST,
            "/observations",
            Some(finding(
                json!({ "title": "Trocar", "responsibles": [{ "kind": "employee", "id": pedro }],
                "responsible_ids": [api.joao] }),
            )),
        )
        .await;
    let (left, left_body) = api
        .owner(
            Method::POST,
            "/observations",
            Some(finding(
                json!({ "title": "Trocar", "responsibles": [{ "kind": "employee", "id": gone }] }),
            )),
        )
        .await;
    let (_, before) = api.owner(Method::GET, "/tasks", None).await;
    let with_employee = api
        .observe(
            &silo,
            "moderate",
            Some(
                json!({ "title": "Trocar", "responsibles": [{ "kind": "employee", "id": pedro }] }),
            ),
        )
        .await;
    let with_ids = api
        .observe(
            &silo,
            "moderate",
            Some(json!({ "title": "Apertar", "responsible_ids": [api.joao] })),
        )
        .await;

    assert_eq!(both, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error_of(&both_body).0, "action.responsibles");
    assert_eq!(left, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error_of(&left_body), ("action.responsibles", NOT_CURRENT));
    assert_eq!(before["data"], json!([]));
    assert_eq!(
        with_employee["opened_task"]["responsibles"][0]["kind"],
        "employee"
    );
    assert_eq!(
        with_ids["opened_task"]["responsibles"][0],
        json!({ "kind": "member", "id": api.joao, "user_id": api.joao, "name": "João",
            "member": true, "access": true, "status": "active" })
    );
}

// ---- QA (independent) ----

#[sqlx::test(migrations = false)]
async fn qa_e2_the_same_employee_twice_never_a_server_error_and_stores_one_row_at_most(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Moega").await;
    let pedro = api.hire("Pedro Silva", None);

    let (status, body) = api
        .task_of(
            &area,
            json!([{ "kind": "employee", "id": pedro }, { "kind": "employee", "id": pedro }]),
        )
        .await;

    assert!(
        status.is_client_error() || status == StatusCode::CREATED,
        "{status} {body}"
    );
    let rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks.task_responsibles WHERE partner_id = $1")
            .bind(pedro)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(rows <= 1, "{rows} rows for one employee: {body}");
}

#[sqlx::test(migrations = false)]
async fn qa_e2_an_employee_task_is_not_in_mine_of_an_unlinked_member_but_is_of_the_linked_account(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Moega").await;
    let account = Uuid::now_v7();
    api.members.add(api.company_id, account, "Luiz");
    let luiz = api.hire("Luiz", Some(account));
    let (status, created) = api
        .task_of(&area, json!([{ "kind": "employee", "id": luiz }]))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");

    let (_, linked) = api
        .call(As::Member(account, &[]), Method::GET, "/tasks/mine", None)
        .await;
    let (_, other) = api
        .call(As::Member(api.pedro, &[]), Method::GET, "/tasks/mine", None)
        .await;
    api.employees.link(api.company_id, luiz, None);
    let (_, after_unlink) = api
        .call(As::Member(account, &[]), Method::GET, "/tasks/mine", None)
        .await;

    assert_eq!(linked["data"].as_array().unwrap().len(), 1, "{linked}");
    assert_eq!(other["data"], json!([]));
    assert_eq!(after_unlink["data"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn qa_e2_a_member_responsible_and_his_own_employee_record_are_one_person_in_the_task(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Moega").await;
    let account = Uuid::now_v7();
    api.members.add(api.company_id, account, "Luiz");
    let luiz = api.hire("Luiz", Some(account));

    let (status, body) = api
        .task_of(
            &area,
            json!([{ "kind": "employee", "id": luiz }, { "kind": "member", "id": account }]),
        )
        .await;

    assert!(
        status.is_client_error() || status == StatusCode::CREATED,
        "{status} {body}"
    );
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks.task_responsibles")
        .fetch_one(&pool)
        .await
        .unwrap();
    // The same person must not be stored twice (summary would double count).
    assert!(rows <= 1, "{rows} rows for one person: {body}");
}

// ADR 0021 Erratum 2 (E4): sector caretakers and a finding's default responsibles.

impl Api {
    async fn sector_with(&self, area: &Value, name: &str, body: Value) -> (StatusCode, Value) {
        let mut request = json!({ "area_id": area["id"], "name": name, "frequency_days": 7 });
        for (key, value) in body.as_object().unwrap() {
            request[key] = value.clone();
        }
        self.owner(Method::POST, "/sectors", Some(request)).await
    }

    async fn patch_sector(&self, sector: &Value, body: Value) -> (StatusCode, Value) {
        let uri = format!("/sectors/{}", sector["id"].as_str().unwrap());
        self.owner(Method::PATCH, &uri, Some(body)).await
    }

    async fn stored_caretakers(&self, sector: &Value) -> Vec<Value> {
        let uri = format!("/sectors/{}", sector["id"].as_str().unwrap());
        let (status, read) = self.owner(Method::GET, &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{read}");
        read["data"]["caretakers"].as_array().unwrap().clone()
    }
}

fn person_ref(caretaker: &Value) -> (String, String) {
    (
        caretaker["kind"].as_str().unwrap().to_string(),
        caretaker["id"].as_str().unwrap().to_string(),
    )
}

fn member(id: Uuid) -> (String, String) {
    ("member".to_string(), id.to_string())
}

fn employee(id: Uuid) -> (String, String) {
    ("employee".to_string(), id.to_string())
}

#[sqlx::test(migrations = false)]
async fn e4_caretakers_are_stored_canonical_and_read_with_the_responsible_key_set(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Barracão").await;
    let account = Uuid::now_v7();
    api.members.add(api.company_id, account, "Luiz");
    let luiz = api.hire("Luiz", Some(account));
    let pedro = api.hire("Pedro Peão", None);

    let (status, created) = api
        .sector_with(
            &area,
            "Oficina",
            json!({ "caretakers": [
                { "kind": "member", "id": api.joao },
                { "kind": "employee", "id": pedro },
                { "kind": "member", "id": account }
            ] }),
        )
        .await;
    let (legacy, by_ids) = api
        .sector_with(&area, "Depósito", json!({ "caretaker_ids": [api.ana] }))
        .await;

    assert_eq!(status, StatusCode::CREATED, "{created}");
    let caretakers = api.stored_caretakers(&created["data"]).await;
    assert_eq!(
        caretakers.iter().map(person_ref).collect::<Vec<_>>(),
        [member(api.joao), employee(pedro), employee(luiz)]
    );
    for caretaker in &caretakers {
        assert_eq!(
            keys(caretaker),
            [
                "access", "id", "kind", "member", "name", "status", "user_id"
            ]
            .map(String::from)
            .into(),
        );
    }
    assert_eq!(
        caretakers[1],
        json!({ "kind": "employee", "id": pedro, "user_id": null, "name": "Pedro Peão",
            "member": true, "access": false, "status": "active" })
    );
    assert_eq!(caretakers[2]["user_id"], Value::Null);
    assert_eq!(caretakers[2]["access"], true);
    assert_eq!(created["data"]["caretakers"], json!(caretakers));
    assert_eq!(legacy, StatusCode::CREATED, "{by_ids}");
    assert_eq!(
        api.stored_caretakers(&by_ids["data"])
            .await
            .iter()
            .map(person_ref)
            .collect::<Vec<_>>(),
        [member(api.ana)]
    );
}

#[sqlx::test(migrations = false)]
async fn e4_both_fields_a_fourth_caretaker_and_a_bad_reference_are_refused(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Barracão").await;
    let four: Vec<Value> = (0..4)
        .map(|i| json!({ "kind": "employee", "id": api.hire(&format!("Peão {i}"), None) }))
        .collect();

    let (both, both_body) = api
        .sector_with(
            &area,
            "Oficina",
            json!({ "caretakers": [], "caretaker_ids": [api.joao] }),
        )
        .await;
    let (fourth, fourth_body) = api
        .sector_with(&area, "Oficina", json!({ "caretakers": four }))
        .await;
    let (unknown_kind, _) = api
        .sector_with(
            &area,
            "Oficina",
            json!({ "caretakers": [{ "kind": "visitor", "id": api.joao }] }),
        )
        .await;
    let (extra_key, _) = api
        .sector_with(
            &area,
            "Oficina",
            json!({ "caretakers": [{ "kind": "member", "id": api.joao, "name": "João" }] }),
        )
        .await;

    assert_eq!(both, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error_of(&both_body),
        ("caretakers", "Envie os responsáveis em um só campo.")
    );
    assert_eq!(fourth, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error_of(&fourth_body),
        ("caretakers", "Escolha no máximo 3 responsáveis pelo setor.")
    );
    assert_eq!(unknown_kind, StatusCode::BAD_REQUEST);
    assert_eq!(extra_key, StatusCode::BAD_REQUEST);
    let (_, sectors) = api.owner(Method::GET, "/sectors", None).await;
    assert!(sectors["data"].as_array().unwrap().is_empty());
}

#[sqlx::test(migrations = false)]
async fn e4_another_companys_partner_is_refused_with_the_ac3_message_and_nothing_is_stored(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Barracão").await;
    let theirs = Uuid::now_v7();
    api.employees
        .hire(Uuid::now_v7(), theirs, "Carlos de Fora", day(-30), None);
    let (_, kept) = api
        .sector_with(
            &area,
            "Oficina",
            json!({ "caretakers": [{ "kind": "member", "id": api.joao }] }),
        )
        .await;

    let (created, created_body) = api
        .sector_with(
            &area,
            "Depósito",
            json!({ "caretakers": [{ "kind": "employee", "id": theirs }] }),
        )
        .await;
    let (patched, patched_body) = api
        .patch_sector(
            &kept["data"],
            json!({ "caretakers": [
                { "kind": "member", "id": api.joao },
                { "kind": "employee", "id": theirs }
            ] }),
        )
        .await;

    assert_eq!(created, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error_of(&created_body), ("caretakers", NOT_CURRENT));
    assert_eq!(patched, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error_of(&patched_body), ("caretakers", NOT_CURRENT));
    let (_, sectors) = api.owner(Method::GET, "/sectors", None).await;
    assert_eq!(ids(&sectors), [kept["data"]["id"].as_str().unwrap()]);
    assert_eq!(
        api.stored_caretakers(&kept["data"])
            .await
            .iter()
            .map(person_ref)
            .collect::<Vec<_>>(),
        [member(api.joao)]
    );
    let stored: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks.sector_caretakers WHERE partner_id = $1")
            .bind(theirs)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, 0);
}

#[sqlx::test(migrations = false)]
async fn e4_a_terminated_or_removed_employee_is_refused_when_added_and_kept_when_already_there(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Barracão").await;
    let gone = api.hire("Zé Desligado", None);
    let removed = api.hire("Tião Removido", None);
    let (_, sector) = api
        .sector_with(
            &area,
            "Oficina",
            json!({ "caretakers": [{ "kind": "employee", "id": gone }] }),
        )
        .await;
    api.employees.terminate(api.company_id, gone, day(-1));
    api.employees.remove(api.company_id, removed);

    let (kept, kept_body) = api
        .patch_sector(
            &sector["data"],
            json!({ "caretakers": [
                { "kind": "employee", "id": gone },
                { "kind": "member", "id": api.pedro }
            ] }),
        )
        .await;
    let (added_removed, removed_body) = api
        .patch_sector(
            &sector["data"],
            json!({ "caretakers": [{ "kind": "employee", "id": removed }] }),
        )
        .await;
    let (added_gone, gone_body) = api
        .sector_with(
            &area,
            "Depósito",
            json!({ "caretakers": [{ "kind": "employee", "id": gone }] }),
        )
        .await;

    assert_eq!(kept, StatusCode::OK, "{kept_body}");
    assert_eq!(kept_body["data"]["caretakers"][0]["status"], "terminated");
    assert_eq!(kept_body["data"]["caretakers"][0]["member"], false);
    assert_eq!(added_removed, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error_of(&removed_body), ("caretakers", NOT_CURRENT));
    assert_eq!(added_gone, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error_of(&gone_body), ("caretakers", NOT_CURRENT));
}

#[sqlx::test(migrations = false)]
async fn e4_the_audit_records_caretakers_as_kind_and_id_without_names(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Barracão").await;
    let pedro = api.hire("Pedro Peão", None);

    let (_, sector) = api
        .sector_with(
            &area,
            "Oficina",
            json!({ "caretakers": [{ "kind": "employee", "id": pedro }] }),
        )
        .await;

    let recorded = actions(&pool).await;
    let register = recorded
        .iter()
        .find(|action| action.action == "tasks.sector.register")
        .unwrap();
    assert_eq!(
        register.entity_id.to_string(),
        sector["data"]["id"].as_str().unwrap()
    );
    let after = register.after.clone().unwrap();
    assert_eq!(
        after["caretakers"],
        json!([{ "kind": "employee", "id": pedro }])
    );
    assert!(!after.to_string().contains("Pedro"));
}

#[sqlx::test(migrations = false)]
async fn e4_a_findings_default_takes_the_active_caretakers_in_order(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Silos").await;
    let left = Uuid::now_v7();
    api.members.add(api.company_id, left, "Saiu");
    let gone = api.hire("Zé Desligado", None);
    let pedro = api.hire("Pedro Peão", None);
    let (_, silo) = api
        .sector_with(
            &area,
            "Silo 2",
            json!({ "caretakers": [
                { "kind": "member", "id": left },
                { "kind": "employee", "id": gone },
                { "kind": "employee", "id": pedro }
            ] }),
        )
        .await;
    // At most 3 caretakers: the "member still in" case is on the second sector below.
    api.members.leave(api.company_id, left);
    api.employees.terminate(api.company_id, gone, day(-1));
    let action = json!({ "title": "Fixar a correia", "deadline": day(1) });

    let observation = api
        .observe(&silo["data"], "severe", Some(action.clone()))
        .await;

    assert_eq!(
        observation["opened_task"]["responsibles"]
            .as_array()
            .unwrap()
            .iter()
            .map(person_ref)
            .collect::<Vec<_>>(),
        [employee(pedro)]
    );

    let (_, mixed) = api
        .sector_with(
            &area,
            "Silo 3",
            json!({ "caretakers": [
                { "kind": "employee", "id": pedro },
                { "kind": "member", "id": api.joao }
            ] }),
        )
        .await;
    let mixed_observation = api
        .observe(&mixed["data"], "severe", Some(action.clone()))
        .await;
    assert_eq!(
        mixed_observation["opened_task"]["responsibles"]
            .as_array()
            .unwrap()
            .iter()
            .map(person_ref)
            .collect::<Vec<_>>(),
        [employee(pedro), member(api.joao)]
    );
}

#[sqlx::test(migrations = false)]
async fn e4_no_active_caretaker_left_answers_on_action_responsibles(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Silos").await;
    let gone = api.hire("Zé Desligado", None);
    let (_, silo) = api
        .sector_with(
            &area,
            "Silo 2",
            json!({ "caretakers": [{ "kind": "employee", "id": gone }] }),
        )
        .await;
    api.employees.terminate(api.company_id, gone, day(-1));

    let (status, refused) = api
        .owner(
            Method::POST,
            "/observations",
            Some(json!({
                "sector_id": silo["data"]["id"],
                "text": "Correia solta",
                "situation": "severe",
                "action": { "title": "Fixar a correia" }
            })),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error_of(&refused),
        ("action.responsibles", "Escolha pelo menos um responsável.")
    );
}

#[sqlx::test(migrations = false)]
async fn e4_a_legacy_member_caretaker_now_linked_to_an_employee_is_stored_as_the_employee(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Silos").await;
    let silo = api.sector(&area, "Silo 2", 1, vec![api.joao]).await;
    let joao_employee = api.hire("João", Some(api.joao));

    let observation = api
        .observe(&silo, "severe", Some(json!({ "title": "Fixar a correia" })))
        .await;
    let task_id = observation["opened_task"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let stored: Vec<(Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT user_id, partner_id FROM tasks.task_responsibles WHERE task_id = $1::uuid",
    )
    .bind(&task_id)
    .fetch_all(&pool)
    .await
    .unwrap();

    assert_eq!(stored, [(None, Some(joao_employee))]);
    assert_eq!(
        api.stored_caretakers(&silo).await[0]["kind"],
        "employee",
        "read normalization shows the legacy member as the employee"
    );
}
