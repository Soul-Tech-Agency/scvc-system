use super::*;
use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;

fn register_body() -> Value {
    json!({
        "title": "Tratar as galinhas",
        "area_id": Uuid::now_v7(),
        "responsibles": [{ "kind": "member", "id": Uuid::now_v7() }],
        "recurrence": { "kind": "weekly", "weekdays": [1, 4] },
        "items": [{ "text": "Ração" }]
    })
}

#[sqlx::test(migrations = false)]
async fn each_route_of_the_routines_asks_for_its_permission(pool: PgPool) {
    let api = Api::new(&pool).await;
    let routine = format!("/routines/{}", Uuid::now_v7());
    let run = format!("/routine-runs/{}", Uuid::now_v7());
    let conclude = format!("{run}/conclude");
    let observation =
        json!({ "routine_run_id": Uuid::now_v7(), "text": "Limpo", "situation": "done" });

    for (method, uri, body, permission) in [
        (
            Method::POST,
            "/routines",
            Some(register_body()),
            &["routine:create"],
        ),
        (Method::GET, "/routines", None, &["routine:read"]),
        (Method::GET, routine.as_str(), None, &["routine:read"]),
        (
            Method::PATCH,
            routine.as_str(),
            Some(json!({ "title": "Tratar" })),
            &["routine:update"],
        ),
        (Method::DELETE, routine.as_str(), None, &["routine:delete"]),
        (Method::GET, "/routine-runs", None, &["routine:read"]),
        (Method::GET, run.as_str(), None, &["routine:read"]),
        (
            Method::POST,
            conclude.as_str(),
            Some(json!({ "checked_item_ids": [] })),
            &["routine:update"],
        ),
        (
            Method::POST,
            "/observations",
            Some(observation),
            &["observation:create"],
        ),
    ] {
        let (without, _) = api
            .call(
                As::Member(api.joao, &["task:read"]),
                method.clone(),
                uri,
                body.clone(),
            )
            .await;
        let (with, answer) = api
            .call(As::Member(api.joao, permission), method.clone(), uri, body)
            .await;

        assert_eq!(without, StatusCode::FORBIDDEN, "{method} {uri}");
        assert!(
            with != StatusCode::FORBIDDEN
                && !with.is_server_error()
                && with != StatusCode::BAD_REQUEST,
            "{method} {uri}: {with} {answer}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn only_a_logged_in_member_has_runs_of_today_and_concludes_one(pool: PgPool) {
    let api = Api::new(&pool).await;
    let conclude = format!("/routine-runs/{}/conclude", Uuid::now_v7());
    let key = As::Key(&["routine:read", "routine:update"]);

    let (mine, answer) = api
        .call(
            As::Member(api.joao, &[]),
            Method::GET,
            "/routine-runs/mine",
            None,
        )
        .await;
    let (key_mine, _) = api.call(key, Method::GET, "/routine-runs/mine", None).await;
    let (key_concludes, _) = api
        .call(
            key,
            Method::POST,
            &conclude,
            Some(json!({ "checked_item_ids": [] })),
        )
        .await;

    assert_eq!((mine, &answer["data"]), (StatusCode::OK, &json!([])));
    assert_eq!(key_mine, StatusCode::FORBIDDEN);
    assert_eq!(key_concludes, StatusCode::FORBIDDEN);
}

fn daily(area: &Value, user_id: Uuid) -> Value {
    json!({
        "title": "Tratar as galinhas",
        "area_id": area["id"],
        "responsibles": [{ "kind": "member", "id": user_id }],
        "recurrence": { "kind": "daily" },
        "items": [{ "text": "Ração" }, { "text": "Água" }, { "text": "Ovos" }]
    })
}

fn path(collection: &str, record: &Value) -> String {
    format!("{collection}/{}", record["id"].as_str().unwrap())
}

impl Api {
    async fn runs_of_today(&self, user_id: Uuid) -> Value {
        let who = As::Member(user_id, &[]);
        let (status, body) = self
            .call(who, Method::GET, "/routine-runs/mine", None)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].clone()
    }

    async fn routines_reported_on(&self, day: NaiveDate) -> Value {
        let uri = format!("/daily-reports/{day}");
        let (status, body) = self.owner(Method::GET, &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"]["routines"].clone()
    }

    async fn total(&self, uri: &str) -> Value {
        let (status, body) = self.owner(Method::GET, uri, None).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        body["meta"]["total"].clone()
    }
}

#[sqlx::test(migrations = false)]
async fn a_routine_due_today_is_in_hoje_and_its_responsible_concludes_it_once(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Criações").await;
    let routine = api
        .created(As::Owner, "/routines", daily(&area, api.joao))
        .await;

    let run = api.runs_of_today(api.joao).await[0].clone();
    let conclude = format!("{}/conclude", path("/routine-runs", &run));
    let items = &run["items"];
    let checked = json!({ "checked_item_ids": [items[0]["item_id"], items[1]["item_id"]] });
    let (joao, pedro) = (As::Member(api.joao, &[]), As::Member(api.pedro, &[]));
    let (by_pedro, _) = api
        .call(pedro, Method::POST, &conclude, Some(checked.clone()))
        .await;
    let (status, done) = api
        .call(joao, Method::POST, &conclude, Some(checked.clone()))
        .await;
    let (again, refused) = api.call(joao, Method::POST, &conclude, Some(checked)).await;

    assert_eq!(routine["start_date"], json!(today()));
    assert_eq!(
        routine["recurrence"],
        json!({ "kind": "daily", "every_days": null, "weekdays": [] })
    );
    assert_eq!(run["title"], "Tratar as galinhas");
    assert_eq!(run["day"], json!(today()));
    assert_eq!(run["status"], "pending");
    assert_eq!(run["caller_is_responsible"], true);
    assert_eq!(by_pedro, StatusCode::FORBIDDEN);
    assert_eq!(status, StatusCode::OK, "{done}");
    let done = &done["data"];
    assert_eq!(done["status"], "done");
    assert_eq!(done["late"], false);
    assert_eq!(done["not_done"], false);
    assert_eq!(done["concluded_by"]["name"], "João");
    assert_eq!(done["items"][1]["checked"], true);
    assert_eq!(done["items"][2]["text"], "Ovos");
    assert_eq!(done["items"][2]["checked"], false);
    assert_eq!(again, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused["error"]["code"], "run_concluded");
    assert_eq!(
        api.runs_of_today(api.joao).await.as_array().unwrap().len(),
        1
    );
    assert_eq!(api.runs_of_today(api.pedro).await, json!([]));
}

#[sqlx::test(migrations = false)]
async fn a_change_applies_from_tomorrow_and_todays_run_keeps_the_old_list(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Criações").await;
    let routine = api
        .created(As::Owner, "/routines", daily(&area, api.joao))
        .await;

    let change = json!({
        "title": "Tratar as aves",
        "recurrence": { "kind": "every_n_days", "every_days": 3 },
        "items": [{ "id": routine["items"][2]["id"], "text": "Ovos" }]
    });
    let (status, changed) = api
        .owner(Method::PATCH, &path("/routines", &routine), Some(change))
        .await;
    let companies = Arc::new(FakeCompanyDirectory::default());
    crate::infra::create_routine_runs(pool.clone(), companies, None)
        .await
        .unwrap();
    let runs = api.runs_of_today(api.joao).await;

    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["data"]["title"], "Tratar as aves");
    assert_eq!(changed["data"]["recurrence"]["every_days"], 3);
    assert_eq!(changed["data"]["items"], json!([routine["items"][2]]));
    assert_eq!(runs.as_array().unwrap().len(), 1);
    assert_eq!(runs[0]["title"], "Tratar as galinhas");
    assert_eq!(runs[0]["items"].as_array().unwrap().len(), 3);
}

#[sqlx::test(migrations = false)]
async fn a_removed_routine_is_not_found_and_its_runs_stay(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Criações").await;
    let routine = api
        .created(As::Owner, "/routines", daily(&area, api.joao))
        .await;
    let uri = path("/routines", &routine);

    let (status, removed) = api.owner(Method::DELETE, &uri, None).await;
    let (gone, _) = api.owner(Method::GET, &uri, None).await;

    assert_eq!(status, StatusCode::OK, "{removed}");
    assert!(removed["data"]["deleted_at"].is_string());
    assert_eq!(gone, StatusCode::NOT_FOUND);
    for (list, total) in [
        ("/routines", 0),
        ("/routines?include_removed=true", 1),
        ("/routine-runs", 1),
        ("/routine-runs?status=pending", 1),
        ("/routine-runs?status=not_done", 0),
        ("/routine-runs?from=2020-01-01&to=2020-01-31", 0),
    ] {
        assert_eq!(api.total(list).await, total, "{list}");
    }
    let (bad, _) = api
        .owner(Method::GET, "/routine-runs?status=feita", None)
        .await;
    assert_eq!(bad, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn a_linked_employee_has_the_run_in_hoje_and_is_found_by_either_id(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Criações").await;
    let employee = api.hire("Pedro", Some(api.pedro));
    api.created(As::Owner, "/routines", daily(&area, api.pedro))
        .await;

    let run = api.runs_of_today(api.pedro).await[0].clone();
    let key = As::Key(&["routine:read"]);
    let (_, by_key) = api
        .call(key, Method::GET, &path("/routine-runs", &run), None)
        .await;

    assert_eq!(by_key["data"]["id"], run["id"]);
    assert_eq!(by_key["data"]["caller_is_responsible"], false);
    assert_eq!(run["responsibles"][0]["kind"], "employee");
    assert_eq!(run["responsibles"][0]["id"], json!(employee));
    assert_eq!(run["caller_is_responsible"], true);
    for list in ["/routines", "/routine-runs"] {
        for (person, total) in [
            (format!("responsible_id={}", api.pedro), 1),
            (
                format!("responsible_kind=employee&responsible_id={employee}"),
                1,
            ),
            (format!("responsible_id={}", api.joao), 0),
        ] {
            assert_eq!(
                api.total(&format!("{list}?{person}")).await,
                total,
                "{list}?{person}"
            );
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_responsible_observes_his_run_and_the_report_shows_it_with_the_item_left(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Criações").await;
    let sector = api.sector(&area, "Galinheiro", 7, vec![]).await;
    let mut routine = daily(&area, api.joao);
    routine["sector_id"] = sector["id"].clone();
    api.created(As::Owner, "/routines", routine).await;
    let run = api.runs_of_today(api.joao).await[0].clone();
    let (joao, pedro) = (As::Member(api.joao, &[]), As::Member(api.pedro, &[]));
    let conclude = format!("{}/conclude", path("/routine-runs", &run));
    let items = &run["items"];
    let checked = json!({ "checked_item_ids": [items[0]["item_id"], items[1]["item_id"]] });
    api.call(joao, Method::POST, &conclude, Some(checked)).await;

    let body =
        json!({ "routine_run_id": run["id"], "text": "Galinheiro limpo", "situation": "done" });
    let observation = api.created(joao, "/observations", body.clone()).await;
    let list = format!(
        "/observations?routine_run_id={}",
        run["id"].as_str().unwrap()
    );
    let (_, listed) = api.call(joao, Method::GET, &list, None).await;
    let one = path("/observations", &observation);
    for (method, uri, body) in [
        (Method::POST, "/observations", Some(body)),
        (Method::GET, list.as_str(), None),
        (Method::GET, one.as_str(), None),
    ] {
        let (status, _) = api.call(pedro, method.clone(), uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    let clear = json!({ "sector_id": null });
    let (status, refused) = api.owner(Method::PATCH, &one, Some(clear)).await;
    let uri = format!("/daily-reports/{}", today());
    let (_, report) = api.owner(Method::GET, &uri, None).await;

    assert_eq!(
        observation["record_of"],
        json!({ "kind": "routine_run", "id": run["id"] })
    );
    assert_eq!(observation["sector"]["name"], "Galinheiro");
    assert_eq!(listed["meta"]["total"], 1);
    assert_eq!(listed["data"][0]["id"], observation["id"]);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error_of(&refused), ("sector_id", "Escolha o setor."));
    let seen = &report["data"]["areas"][0]["sectors"][0]["points"][0]["observations"][0];
    assert_eq!(
        seen["record_of"],
        json!({
            "kind": "routine_run",
            "id": run["id"],
            "task_number": null,
            "routine_title": "Tratar as galinhas"
        })
    );
    let reported = &report["data"]["routines"][0];
    assert_eq!(reported["run_id"], run["id"]);
    assert_eq!(reported["status"], "done");
    assert_eq!(reported["late"], false);
    assert_eq!(reported["unchecked_items"], json!(["Ovos"]));
}

#[sqlx::test(migrations = false)]
async fn a_run_not_done_is_in_the_report_of_its_day_and_concluded_after_it_is_late(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Criações").await;
    let mut routine = daily(&area, api.joao);
    routine["responsibles"] = json!([{ "kind": "employee", "id": api.hire("Luiz", None) }]);
    api.created(As::Owner, "/routines", routine).await;
    sqlx::query("UPDATE tasks.routine_runs SET day = day - 1")
        .execute(&pool)
        .await
        .unwrap();

    let not_done = api.routines_reported_on(day(-1)).await[0].clone();
    let conclude = format!(
        "/routine-runs/{}/conclude",
        not_done["run_id"].as_str().unwrap()
    );
    let none = json!({ "checked_item_ids": [] });
    let (status, body) = api.owner(Method::POST, &conclude, Some(none)).await;
    let late = api.routines_reported_on(day(-1)).await[0].clone();

    assert_eq!(not_done["title"], "Tratar as galinhas");
    assert_eq!(not_done["status"], "pending");
    assert_eq!(not_done["not_done"], true);
    assert_eq!(not_done["late"], false);
    assert_eq!(not_done["concluded_at"], Value::Null);
    assert_eq!(not_done["unchecked_items"], json!([]));
    assert_eq!(not_done["responsibles"][0]["name"], "Luiz");
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(late["status"], "done");
    assert_eq!(late["not_done"], false);
    assert_eq!(late["late"], true);
    assert!(late["concluded_at"].is_string());
    assert_eq!(late["unchecked_items"], json!(["Ração", "Água", "Ovos"]));
    assert_eq!(api.routines_reported_on(today()).await, json!([]));
}

#[sqlx::test(migrations = false)]
async fn another_companys_owner_finds_and_changes_no_routine_or_run(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Criações").await;
    let routine = api
        .created(As::Owner, "/routines", daily(&area, api.joao))
        .await;
    let run = path("/routine-runs", &api.runs_of_today(api.joao).await[0]);
    let routine = path("/routines", &routine);

    for (method, uri, body) in [
        (Method::GET, routine.clone(), None),
        (
            Method::PATCH,
            routine.clone(),
            Some(json!({ "title": "Outra" })),
        ),
        (Method::DELETE, routine.clone(), None),
        (Method::GET, run.clone(), None),
        (
            Method::POST,
            format!("{run}/conclude"),
            Some(json!({ "checked_item_ids": [] })),
        ),
    ] {
        let (status, _) = api.call(As::Stranger, method.clone(), &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
    for list in ["/routines?include_removed=true", "/routine-runs"] {
        let (_, body) = api.call(As::Stranger, Method::GET, list, None).await;
        assert_eq!(body["data"], json!([]), "{list}");
    }
    let (_, kept) = api.owner(Method::GET, &routine, None).await;
    assert_eq!(kept["data"]["title"], "Tratar as galinhas");
}
