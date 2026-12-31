use super::*;

impl Api {
    async fn notice(&self, user_id: Uuid) -> Value {
        let (status, body) = self
            .call(
                As::Member(user_id, &[]),
                Method::GET,
                "/tasks/mine/notice",
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].clone()
    }

    async fn seen(&self, who: As, task: &Value) -> StatusCode {
        let uri = format!("/tasks/{}/seen", task["id"].as_str().unwrap());
        self.call(who, Method::POST, &uri, None).await.0
    }

    /// A task as one created with only a title will be.
    async fn task_without_area(&self, pool: &PgPool, responsible: Uuid) -> Value {
        let area = self.area("Provisória").await;
        let task = self.task(&area, vec![responsible], None).await;
        sqlx::query("UPDATE tasks.tasks SET area_id = NULL WHERE number = $1 AND company_id = $2")
            .bind(task["number"].as_i64().unwrap())
            .bind(self.company_id)
            .execute(pool)
            .await
            .unwrap();
        task
    }
}

fn counts(new: i64, due_today: i64, overdue: i64, total: i64) -> Value {
    json!({ "new": new, "due_today": due_today, "overdue": overdue, "total": total })
}

#[sqlx::test(migrations = false)]
async fn a_new_and_late_task_counts_once_and_stops_being_new_only_when_opened(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let late = api.task(&area, vec![api.joao], Some(day(-2))).await;
    api.task(&area, vec![api.joao], Some(day(0))).await;
    let joao = As::Member(api.joao, &[]);

    let before = api.notice(api.joao).await;
    let (_, mine) = api.call(joao, Method::GET, "/tasks/mine", None).await;
    let uri = format!("/tasks/{}", late["id"].as_str().unwrap());
    let (_, read) = api.call(joao, Method::GET, &uri, None).await;
    let marked = [api.seen(joao, &late).await, api.seen(joao, &late).await];
    let after = api.notice(api.joao).await;
    let (_, opened) = api.call(joao, Method::GET, &uri, None).await;

    assert_eq!(before, counts(2, 1, 1, 2));
    assert_eq!(mine["data"][0]["is_new"], true);
    assert_eq!(read["data"]["is_new"], true);
    assert_eq!(late["is_new"], false);
    assert_eq!(marked, [StatusCode::NO_CONTENT; 2]);
    assert_eq!(after, counts(1, 1, 1, 2));
    assert_eq!(opened["data"]["is_new"], false);
    let seen = actions(&pool)
        .await
        .into_iter()
        .filter(|action| action.action == "tasks.task.seen")
        .count();
    assert_eq!(seen, 1);
}

#[sqlx::test(migrations = false)]
async fn a_task_he_gave_himself_or_of_another_company_is_never_new(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.ana, api.joao], None).await;

    let (_, elsewhere) = api
        .call(
            As::SamePersonElsewhere(api.joao),
            Method::GET,
            "/tasks/mine/notice",
            None,
        )
        .await;
    let foreign = api.seen(As::SamePersonElsewhere(api.joao), &task).await;
    let foreign_owner = api.seen(As::Stranger, &task).await;

    assert_eq!(api.notice(api.ana).await, counts(0, 0, 0, 0));
    assert_eq!(elsewhere["data"], counts(0, 0, 0, 0));
    assert_eq!(foreign, StatusCode::FORBIDDEN);
    assert_eq!(foreign_owner, StatusCode::NOT_FOUND);
    assert_eq!(api.notice(api.joao).await, counts(1, 0, 0, 1));
}

#[sqlx::test(migrations = false)]
async fn a_key_and_an_assistant_that_only_reads_do_not_mark_a_task_as_opened(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;

    let key = api.seen(As::Key(&["task:read"]), &task).await;
    let reading = As::Assistant(api.joao, &["task:read"], &["task:read"]);
    let assistant = api.seen(reading, &task).await;
    let (keys_notice, _) = api
        .call(
            As::Key(&["task:read"]),
            Method::GET,
            "/tasks/mine/notice",
            None,
        )
        .await;

    assert_eq!(key, StatusCode::FORBIDDEN);
    assert_eq!(assistant, StatusCode::FORBIDDEN);
    assert_eq!(keys_notice, StatusCode::FORBIDDEN);
    assert_eq!(api.notice(api.joao).await, counts(1, 0, 0, 1));
}

#[sqlx::test(migrations = false)]
async fn an_employee_without_login_tells_nobody_and_a_later_login_shows_no_older_task_as_new(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let luiz = Uuid::now_v7();
    api.employees
        .hire(api.company_id, luiz, "Luiz", day(-30), None);

    let task = api
        .created(
            As::Owner,
            "/tasks",
            json!({
                "title": "Consertar a cerca",
                "area_id": area["id"],
                "responsibles": [{ "kind": "employee", "id": luiz }],
                "deadline": day(-1)
            }),
        )
        .await;

    assert_eq!(task["responsibles"][0]["access"], false);
    for user_id in [api.ana, api.joao, api.pedro] {
        assert_eq!(api.notice(user_id).await, counts(0, 0, 0, 0));
    }
    api.employees.link(api.company_id, luiz, Some(api.joao));
    assert_eq!(api.notice(api.joao).await, counts(0, 0, 1, 1));
    api.task(&area, vec![api.joao], None).await;
    assert_eq!(api.notice(api.joao).await, counts(1, 0, 1, 2));
}

#[sqlx::test(migrations = false)]
async fn a_task_without_area_is_read_listed_summed_and_receives_an_area(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    api.task(&area, vec![api.joao], None).await;
    let loose = api.task_without_area(&pool, api.joao).await;
    let uri = format!("/tasks/{}", loose["id"].as_str().unwrap());

    let (_, read) = api.owner(Method::GET, &uri, None).await;
    let (_, without) = api
        .owner(Method::GET, "/tasks?without_area=true", None)
        .await;
    let (_, all) = api.owner(Method::GET, "/tasks", None).await;
    let (_, summary) = api.owner(Method::GET, "/tasks/summary", None).await;
    let (cleared, refused) = api
        .owner(Method::PATCH, &uri, Some(json!({ "area_id": null })))
        .await;
    let (retitled, _) = api
        .owner(Method::PATCH, &uri, Some(json!({ "title": "Varrer" })))
        .await;
    let (_, placed) = api
        .owner(Method::PATCH, &uri, Some(json!({ "area_id": area["id"] })))
        .await;

    assert_eq!(read["data"]["area"], Value::Null);
    assert_eq!(ids(&without), [loose["id"].as_str().unwrap()]);
    assert_eq!(ids(&all).len(), 2);
    let lines = summary["data"]["areas"].as_array().unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["name"], "Geral");
    assert_eq!(
        (&lines[1]["id"], &lines[1]["name"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(lines[1]["figures"]["open"], 1);
    assert_eq!(cleared, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error_of(&refused), ("area_id", "Escolha uma área ativa."));
    assert_eq!(retitled, StatusCode::OK);
    assert_eq!(placed["data"]["area"]["name"], "Geral");
}

#[sqlx::test(migrations = false)]
async fn a_finding_on_a_task_without_area_opens_another_without_area(pool: PgPool) {
    let api = Api::new(&pool).await;
    let loose = api.task_without_area(&pool, api.joao).await;

    let observation = api
        .created(
            As::Member(api.joao, &[]),
            "/observations",
            json!({
                "task_id": loose["id"],
                "text": "Correia rompida",
                "situation": "severe",
                "action": { "title": "Trocar a correia", "responsible_ids": [api.pedro] }
            }),
        )
        .await;
    let opened = observation["opened_task"]["id"].as_str().unwrap();
    let (_, task) = api
        .owner(Method::GET, &format!("/tasks/{opened}"), None)
        .await;

    assert_eq!(task["data"]["area"], Value::Null);
    assert_eq!(api.notice(api.pedro).await, counts(1, 0, 0, 1));
}
