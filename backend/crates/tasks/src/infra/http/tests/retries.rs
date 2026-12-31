use super::*;

impl Api {
    async fn send(&self, who: As, uri: &str, key: &str, body: &Value) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header("content-type", "application/json")
            .header("idempotency-key", key)
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = self.raw(who, request).await;
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    /// A task, a finding that opens another one, and a routine due today.
    async fn registers(&self) -> [(&'static str, Value); 3] {
        let area = self.area("Geral").await;
        let sector = self.sector(&area, "Oficina", 7, vec![]).await;
        [
            (
                "/tasks",
                json!({
                    "title": "Limpar a moega",
                    "area_id": area["id"],
                    "responsible_ids": [self.joao]
                }),
            ),
            (
                "/observations",
                json!({
                    "sector_id": sector["id"],
                    "text": "Goteira",
                    "situation": "severe",
                    "action": { "title": "Trocar a telha", "responsible_ids": [self.joao] }
                }),
            ),
            (
                "/routines",
                json!({
                    "title": "Tratar as galinhas",
                    "area_id": area["id"],
                    "responsibles": [{ "kind": "member", "id": self.joao }],
                    "recurrence": { "kind": "daily" },
                    "items": [{ "text": "Ração" }]
                }),
            ),
        ]
    }
}

fn key() -> String {
    Uuid::now_v7().to_string()
}

async fn saved(pool: &PgPool) -> Vec<i64> {
    sqlx::query_scalar(
        "SELECT count(*) FROM tasks.tasks
         UNION ALL SELECT count(*) FROM tasks.observations
         UNION ALL SELECT count(*) FROM tasks.task_events
         UNION ALL SELECT count(*) FROM tasks.routines
         UNION ALL SELECT count(*) FROM tasks.routine_runs
         UNION ALL SELECT count(*) FROM outbox.events",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_task_a_finding_and_a_routine_sent_again_with_their_key_are_saved_once(pool: PgPool) {
    let api = Api::new(&pool).await;
    for (uri, body) in api.registers().await {
        let key = key();
        let (first, second) = tokio::join!(
            api.send(As::Owner, uri, &key, &body),
            api.send(As::Owner, uri, &key, &body)
        );
        let after = saved(&pool).await;
        let (later, repeated) = api.send(As::Owner, uri, &key, &body).await;

        let mut statuses = [first.0, second.0];
        statuses.sort();
        assert_eq!(statuses, [StatusCode::OK, StatusCode::CREATED], "{uri}");
        assert_eq!(first.1, second.1);
        assert_eq!((later, &repeated), (StatusCode::OK, &first.1));
        assert_eq!(saved(&pool).await, after);
    }
    let tasks: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks.tasks")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(tasks, 2);
}

#[sqlx::test(migrations = false)]
async fn a_key_with_another_body_or_without_permission_saves_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    for (uri, body) in api.registers().await {
        let key = key();
        api.send(As::Owner, uri, &key, &body).await;
        let after = saved(&pool).await;
        let mut other = body.clone();
        other[if uri == "/observations" {
            "text"
        } else {
            "title"
        }] = json!("Outra");

        let (status, reused) = api.send(As::Owner, uri, &key, &other).await;
        let (refused, _) = api.send(As::Member(api.ana, &[]), uri, &key, &body).await;
        let (malformed, _) = api.send(As::Owner, uri, "abc", &body).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reused["error"]["code"], "idempotency_key_reused");
        assert_eq!(refused, StatusCode::FORBIDDEN);
        assert_eq!(malformed, StatusCode::BAD_REQUEST);
        assert_eq!(saved(&pool).await, after);
    }
}

#[sqlx::test(migrations = false)]
async fn a_register_that_failed_leaves_its_key_free(pool: PgPool) {
    let api = Api::new(&pool).await;
    for (uri, body) in api.registers().await {
        let key = key();
        let before = saved(&pool).await;
        sqlx::query("ALTER TABLE outbox.events ADD CONSTRAINT refused CHECK (false) NOT VALID")
            .execute(&pool)
            .await
            .unwrap();
        let (failed, _) = api.send(As::Owner, uri, &key, &body).await;
        sqlx::query("ALTER TABLE outbox.events DROP CONSTRAINT refused")
            .execute(&pool)
            .await
            .unwrap();
        assert!(!failed.is_success());
        assert_eq!(saved(&pool).await, before);

        let (status, _) = api.send(As::Owner, uri, &key, &body).await;

        assert_eq!(status, StatusCode::CREATED);
    }
}

#[sqlx::test(migrations = false)]
async fn a_task_changed_since_is_answered_only_to_who_can_open_it(pool: PgPool) {
    let api = Api::new(&pool).await;
    let [(uri, body), ..] = api.registers().await;
    let key = key();
    let blind = As::Member(api.pedro, &["task:create"]);
    let (_, first) = api.send(blind, uri, &key, &body).await;
    let (unchanged, _) = api.send(blind, uri, &key, &body).await;
    let (moved, _) = api
        .status(
            As::Owner,
            &first["data"],
            json!({ "status": "in_progress" }),
        )
        .await;
    assert_eq!(moved, StatusCode::OK);

    let (refused, reused) = api.send(blind, uri, &key, &body).await;
    let reader = As::Member(api.pedro, &["task:create", "task:read"]);
    let (shown, now) = api.send(reader, uri, &key, &body).await;

    assert_eq!(unchanged, StatusCode::OK);
    assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reused["error"]["code"], "idempotency_key_reused");
    assert_eq!(shown, StatusCode::OK);
    assert_eq!(now["data"]["status"], "in_progress");
}

#[sqlx::test(migrations = false)]
async fn a_step_sent_again_with_its_key_is_added_once(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let uri = format!("/tasks/{}/steps", task["id"].as_str().unwrap());
    let joao = As::Member(api.joao, &[]);
    let body = json!({ "text": "Medir" });
    let key = key();

    let (first, second) = tokio::join!(
        api.send(joao, &uri, &key, &body),
        api.send(joao, &uri, &key, &body)
    );
    let mut statuses = [first.0, second.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CREATED]);
    assert_eq!(first.1, second.1);
    assert_eq!(first.1["data"].as_array().unwrap().len(), 1);

    let (other, reused) = api
        .send(joao, &uri, &key, &json!({ "text": "Cotar" }))
        .await;
    let (stranger, _) = api
        .send(As::Member(api.pedro, &[]), &uri, &key, &body)
        .await;
    assert_eq!(other, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reused["error"]["code"], "idempotency_key_reused");
    assert_eq!(stranger, StatusCode::FORBIDDEN);

    let step = format!("{uri}/{}", first.1["data"][0]["id"].as_str().unwrap());
    let (removed, _) = api.call(As::Owner, Method::DELETE, &step, None).await;
    let (status, gone) = api.send(joao, &uri, &key, &body).await;
    assert_eq!(removed, StatusCode::OK);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(gone["error"]["code"], "idempotency_record_removed");
}

#[sqlx::test(migrations = false)]
async fn a_step_refused_at_the_limit_leaves_its_key_free(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let uri = format!("/tasks/{}/steps", task["id"].as_str().unwrap());
    sqlx::query(
        "INSERT INTO tasks.task_steps
           (id, company_id, task_id, text, position, created_by, created_at)
         SELECT gen_random_uuid(), company_id, id, 'Medir', place, requester_id, now()
         FROM tasks.tasks, generate_series(1, 50) AS place WHERE id::text = $1",
    )
    .bind(task["id"].as_str().unwrap())
    .execute(&pool)
    .await
    .unwrap();
    let key = key();
    let body = json!({ "text": "Cotar" });

    let mut last = Value::Null;
    for _ in 0..2 {
        let (status, refused) = api.send(As::Owner, &uri, &key, &body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["error"]["code"], "task_step_limit");
        (_, last) = api.call(As::Owner, Method::GET, &uri, None).await;
    }
    let step = format!("{uri}/{}", last["data"][0]["id"].as_str().unwrap());
    api.call(As::Owner, Method::DELETE, &step, None).await;
    let (status, _) = api.send(As::Owner, &uri, &key, &body).await;

    assert_eq!(status, StatusCode::CREATED);
}

async fn new_of(api: &Api, who: As) -> Value {
    let (_, notice) = api.call(who, Method::GET, "/tasks/mine/notice", None).await;
    notice["data"]["new"].clone()
}

#[sqlx::test(migrations = false)]
async fn a_task_or_a_change_sent_again_gives_no_second_notice(pool: PgPool) {
    let api = Api::new(&pool).await;
    let joao = As::Member(api.joao, &[]);
    let [(uri, body), ..] = api.registers().await;
    let key = key();
    let (_, first) = api.send(As::Owner, uri, &key, &body).await;
    api.send(As::Owner, uri, &key, &body).await;
    let task = format!("/tasks/{}", first["data"]["id"].as_str().unwrap());
    let before = new_of(&api, joao).await;
    api.call(joao, Method::POST, &format!("{task}/seen"), None)
        .await;
    api.send(As::Owner, uri, &key, &body).await;
    for title in ["Limpar a moega 2", "Limpar a moega 3"] {
        let change = json!({ "title": title, "responsible_ids": [api.joao] });
        let (status, _) = api.owner(Method::PATCH, &task, Some(change)).await;
        assert_eq!(status, StatusCode::OK);
    }

    assert_eq!(before, 1);
    assert_eq!(new_of(&api, joao).await, 0);
}
