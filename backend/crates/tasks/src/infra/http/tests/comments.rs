use super::*;

const NOBODY: &[&str] = &[];
const FORMER: &str = "2020-01-02T12:00:00Z";

fn uri(task: &Value, rest: &str) -> String {
    format!("/tasks/{}/{rest}", task["id"].as_str().unwrap())
        .trim_end_matches('/')
        .to_string()
}

fn comment_uri(task: &Value, comment: &Value) -> String {
    uri(
        task,
        &format!("comments/{}", comment["id"].as_str().unwrap()),
    )
}

fn kinds(entries: &Value) -> Vec<&str> {
    entries
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["kind"].as_str().unwrap())
        .collect()
}

impl Api {
    async fn comment(&self, who: As, task: &Value, text: &str) -> Value {
        self.created(who, &uri(task, "comments"), json!({ "text": text }))
            .await
    }

    async fn timeline(&self, who: As, task: &Value) -> Value {
        let (status, body) = self
            .call(who, Method::GET, &uri(task, "timeline"), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].clone()
    }

    /// Every entry, read `limit` at a time.
    async fn pages(&self, task: &Value, limit: usize) -> Vec<Value> {
        let mut entries = Vec::new();
        let mut after = String::new();
        loop {
            let (status, body) = self
                .owner(
                    Method::GET,
                    &uri(task, &format!("timeline?limit={limit}{after}")),
                    None,
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{body}");
            let page = body["data"].as_array().unwrap();
            assert!(page.len() <= limit);
            entries.extend(page.iter().cloned());
            match body["next_cursor"].as_str() {
                Some(cursor) => after = format!("&after={cursor}"),
                None => return entries,
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn ac23_ac24_a_responsible_comments_and_only_he_corrects_it_and_the_audit_keeps_both_texts(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let joao = As::Member(api.joao, NOBODY);

    let written = api.comment(joao, &task, " Entrega na\nterça ").await;
    let comment = comment_uri(&task, &written);
    let (same, unchanged) = api
        .call(
            joao,
            Method::PATCH,
            &comment,
            Some(json!({ "text": "Entrega na\nterça" })),
        )
        .await;
    let (stale, _) = api
        .call(
            joao,
            Method::PATCH,
            &comment,
            Some(json!({ "text": "Outra", "seen_text": "Entrega na quinta" })),
        )
        .await;
    let correction = json!({ "text": "Entrega na quarta", "seen_text": "Entrega na\nterça" });
    let (corrected, edited) = api
        .call(joao, Method::PATCH, &comment, Some(correction.clone()))
        .await;
    let (sent_again, answered_again) = api
        .call(joao, Method::PATCH, &comment, Some(correction))
        .await;
    let (by_owner, _) = api
        .owner(Method::PATCH, &comment, Some(json!({ "text": "Do dono" })))
        .await;
    let (_, read) = api.owner(Method::GET, &comment, None).await;
    let shown = api.timeline(joao, &task).await;

    assert_eq!(written["author"]["name"], "João");
    assert_eq!(written["text"], "Entrega na\nterça");
    assert_eq!(written["edited_at"], Value::Null);
    assert_eq!(written["editable"], true);
    assert_eq!(same, StatusCode::OK);
    assert_eq!(unchanged["data"], written);
    assert_eq!(stale, StatusCode::CONFLICT);
    assert_eq!(corrected, StatusCode::OK, "{edited}");
    assert_eq!(sent_again, StatusCode::OK);
    assert_eq!(answered_again, edited);
    assert!(edited["data"]["edited_at"].is_string());
    assert_eq!(edited["data"]["at"], written["at"]);
    assert_eq!(by_owner, StatusCode::FORBIDDEN);
    assert_eq!(read["data"]["text"], "Entrega na quarta");
    assert_eq!(read["data"]["editable"], false);
    assert_eq!(kinds(&shown), ["comment", "created"]);
    for field in ["id", "at", "author"] {
        assert_eq!(shown[0][field], edited["data"][field]);
    }
    for field in ["text", "edited_at", "editable"] {
        assert_eq!(shown[0]["comment"][field], edited["data"][field]);
    }
    let recorded: Vec<_> = actions(&pool)
        .await
        .into_iter()
        .filter(|action| action.entity == "task_comment")
        .collect();
    assert_eq!(recorded.len(), 2);
    assert_eq!(recorded[1].action, "tasks.task_comment.update");
    assert_eq!(
        recorded[1].before.as_ref().unwrap()["text"],
        "Entrega na\nterça"
    );
    assert_eq!(
        recorded[1].after.as_ref().unwrap()["text"],
        "Entrega na quarta"
    );
    assert!(
        recorded
            .iter()
            .all(|action| action.personal_fields == ["/text"])
    );
}

#[sqlx::test(migrations = false)]
async fn who_may_read_the_timeline_comment_and_correct(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let pedros = api
        .comment(As::Member(api.pedro, &["task:update"]), &task, "Do Pedro")
        .await;
    let pedros = comment_uri(&task, &pedros);
    let (yes, made, no, gone) = (
        StatusCode::OK,
        StatusCode::CREATED,
        StatusCode::FORBIDDEN,
        StatusCode::NOT_FOUND,
    );

    for (name, who, expected) in [
        (
            "responsible",
            As::Member(api.joao, NOBODY),
            [yes, yes, made, no],
        ),
        (
            "reader",
            As::Member(api.ana, &["task:read"]),
            [yes, yes, no, no],
        ),
        (
            "someone who only updates tasks",
            As::Member(api.ana, &["task:update"]),
            [no, yes, made, no],
        ),
        (
            "requester who cannot open the task",
            As::Member(api.ana, NOBODY),
            [no; 4],
        ),
        (
            "author who cannot open the task any more",
            As::Member(api.pedro, NOBODY),
            [no; 4],
        ),
        (
            "author who still reads the task",
            As::Member(api.pedro, &["task:read"]),
            [yes, yes, no, yes],
        ),
        (
            "assistant of the author, only reading",
            As::Assistant(api.pedro, &["task:read"], &["task:read"]),
            [yes, yes, no, no],
        ),
        (
            "assistant of a responsible, only reading",
            As::Assistant(api.joao, NOBODY, &["task:read"]),
            [yes, yes, no, no],
        ),
        (
            "assistant of a responsible with the scope",
            As::Assistant(api.joao, NOBODY, &["task:read", "task:update"]),
            [yes, yes, made, no],
        ),
        (
            "integration key that reads tasks",
            As::Key(&["task:read", "task:update"]),
            [yes, yes, no, no],
        ),
        (
            "integration key that only updates tasks",
            As::Key(&["task:update"]),
            [no; 4],
        ),
        ("integration key without it", As::Key(NOBODY), [no; 4]),
        ("owner of another company", As::Stranger, [gone; 4]),
        (
            "the responsible in another company",
            As::SamePersonElsewhere(api.joao),
            [no; 4],
        ),
    ] {
        let mut answers = Vec::new();
        for (method, uri, body) in [
            (Method::GET, uri(&task, "timeline"), None),
            (Method::GET, pedros.clone(), None),
            (
                Method::POST,
                uri(&task, "comments"),
                Some(json!({ "text": "Oi" })),
            ),
            (Method::PATCH, pedros.clone(), Some(json!({ "text": name }))),
        ] {
            let (status, _) = api.call(who, method, &uri, body).await;
            answers.push(status);
        }
        assert_eq!(answers, expected, "{name}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_comment_answers_only_under_its_own_task_and_checks_its_text(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let other = api.task(&area, vec![api.joao], None).await;
    let comment = api.comment(As::Owner, &task, "Um").await;

    for (method, body) in [
        (Method::GET, None),
        (Method::PATCH, Some(json!({ "text": "Dois" }))),
    ] {
        let (status, _) = api
            .owner(method.clone(), &comment_uri(&other, &comment), body)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method}");
    }
    let (deleted, _) = api
        .owner(Method::DELETE, &comment_uri(&task, &comment), None)
        .await;
    assert_eq!(deleted, StatusCode::METHOD_NOT_ALLOWED);
    for text in [
        String::new(),
        " \n ".to_string(),
        "a\u{0}b".to_string(),
        "a".repeat(2_001),
    ] {
        for (method, target) in [
            (Method::POST, uri(&task, "comments")),
            (Method::PATCH, comment_uri(&task, &comment)),
        ] {
            let (status, answer) = api
                .owner(method, &target, Some(json!({ "text": text })))
                .await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
            assert_eq!(answer["error"]["field"], "text");
        }
    }
    let (unknown, _) = api
        .owner(
            Method::POST,
            &uri(&task, "comments"),
            Some(json!({ "text": "Oi", "author_id": api.joao })),
        )
        .await;
    assert_eq!(unknown, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn ac27_the_history_says_who_changed_the_status_and_when_it_was_an_integration(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    api.status(
        As::Member(api.joao, NOBODY),
        &task,
        json!({ "status": "in_progress" }),
    )
    .await;
    api.status(
        As::Member(api.joao, NOBODY),
        &task,
        json!({ "status": "in_progress" }),
    )
    .await;
    api.status(
        As::Key(&["task:update"]),
        &task,
        json!({ "status": "done" }),
    )
    .await;

    let shown = api.timeline(As::Owner, &task).await;

    assert_eq!(kinds(&shown), ["status", "status", "created"]);
    assert_eq!(
        shown[0]["status"],
        json!({ "from": "in_progress", "to": "done" })
    );
    assert_eq!(shown[0]["integration"], true);
    assert_eq!(shown[0]["author"], Value::Null);
    assert_eq!(
        shown[1]["status"],
        json!({ "from": "to_do", "to": "in_progress" })
    );
    assert_eq!(shown[1]["author"]["name"], "João");
    assert_eq!(shown[1]["integration"], false);
    assert_eq!(shown[2]["author"]["name"], "Ana");
    let (_, read) = api.owner(Method::GET, &uri(&task, ""), None).await;
    assert_eq!(shown[2]["at"], read["data"]["created_at"]);
}

#[sqlx::test(migrations = false)]
async fn a_task_opened_by_a_finding_has_its_creation_and_the_observation_never_names_more(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let luiz = api.hire("Luiz", Some(api.joao));
    let joao = As::Member(api.joao, NOBODY);
    let sector = api.sector(&area, "Oficina", 7, vec![api.ana]).await;
    api.created(
        joao,
        "/observations",
        json!({
            "task_id": task["id"],
            "sector_id": sector["id"],
            "point": "telhado",
            "text": "Goteira",
            "situation": "severe",
            "action": { "title": "Segredo da outra tarefa", "responsible_ids": [api.pedro] }
        }),
    )
    .await;

    let shown = api.timeline(joao, &task).await;
    let (_, tasks) = api.owner(Method::GET, "/tasks", None).await;
    let opened = tasks["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|other| other["id"] != task["id"])
        .unwrap()
        .clone();
    let its_own = api.timeline(As::Owner, &opened).await;

    assert_eq!(kinds(&shown), ["observation", "created"]);
    let entry = &shown[0];
    assert_eq!(entry["author"]["kind"], "employee");
    assert_eq!(entry["author"]["id"], json!(luiz));
    assert_eq!(entry["observation"]["situation"], "severe");
    assert_eq!(entry["observation"]["point"], "telhado");
    assert_eq!(entry["observation"]["sector"]["name"], "Oficina");
    assert_eq!(entry["observation"]["attachments"], json!([]));
    assert_eq!(
        entry["observation"]["opened_task"],
        json!({ "id": opened["id"], "number": opened["number"] })
    );
    let text = shown.to_string();
    for hidden in ["Segredo da outra tarefa", "Pedro"] {
        assert!(!text.contains(hidden), "{hidden}: {text}");
    }
    assert_eq!(kinds(&its_own), ["created"]);
    assert_eq!(its_own[0]["author"]["name"], "Luiz");
}

#[sqlx::test(migrations = false)]
async fn ac27_the_pages_never_repeat_or_skip_an_entry_even_at_the_same_instant(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    for index in 0..31 {
        api.comment(As::Owner, &task, &format!("Comentário {index}"))
            .await;
    }
    for status in ["in_progress", "to_do", "done"] {
        api.status(As::Owner, &task, json!({ "status": status }))
            .await;
    }
    for _ in 0..3 {
        api.created(
            As::Owner,
            "/observations",
            json!({ "task_id": task["id"], "text": "Visto", "situation": "ok" }),
        )
        .await;
    }
    let (_, first) = api.owner(Method::GET, &uri(&task, "timeline"), None).await;
    assert_eq!(first["data"].as_array().unwrap().len(), 30);
    let cursor = first["next_cursor"].as_str().unwrap();
    api.comment(As::Owner, &task, "Chegou no meio da leitura")
        .await;
    let (_, second) = api
        .owner(
            Method::GET,
            &uri(&task, &format!("timeline?after={cursor}")),
            None,
        )
        .await;
    assert_eq!(second["data"].as_array().unwrap().len(), 8);
    assert_eq!(second["next_cursor"], Value::Null);

    for statement in [
        "UPDATE tasks.task_comments SET created_at = '2026-01-02T03:04:05.123456Z'",
        "UPDATE tasks.task_events SET changed_at = '2026-01-02T03:04:05.123456Z'",
        "UPDATE tasks.observations SET created_at = '2026-01-02T03:04:05.123456Z'",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    let whole = api.pages(&task, 100).await;
    for limit in [1, 2, 7, 30] {
        assert_eq!(api.pages(&task, limit).await, whole, "{limit} at a time");
    }
    assert_eq!(whole.len(), 32 + 3 + 3 + 1);
    let whole = Value::from(whole);
    let mut order = kinds(&whole);
    order.dedup();
    assert_eq!(order, ["status", "observation", "created", "comment"]);
}

#[sqlx::test(migrations = false)]
async fn ac28_a_task_from_before_the_history_shows_only_what_is_known(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let concluded = json!({ "status": "done", "concluded_on": day(-1) });
    api.status(As::Owner, &task, concluded).await;
    sqlx::query("DELETE FROM tasks.task_events")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE tasks.tasks SET created_at = $1::timestamptz")
        .bind(FORMER)
        .execute(&pool)
        .await
        .unwrap();

    let old = api.timeline(As::Owner, &task).await;
    api.comment(As::Owner, &task, "De hoje").await;
    let with_comment = api.pages(&task, 1).await;
    api.status(As::Owner, &task, json!({ "status": "to_do" }))
        .await;
    let reopened = api.timeline(As::Owner, &task).await;
    let reopened_in_pages = api.pages(&task, 1).await;
    api.status(As::Owner, &task, json!({ "status": "done" }))
        .await;
    api.status(As::Owner, &task, json!({ "status": "to_do" }))
        .await;
    let again = api.timeline(As::Owner, &task).await;

    assert_eq!(kinds(&old), ["concluded", "created"]);
    assert_eq!(old[0]["concluded_on"], json!(day(-1)));
    for entry in old.as_array().unwrap() {
        assert_eq!(entry["author"], Value::Null);
        assert_eq!(entry["integration"], false);
    }
    assert_eq!(old[1]["at"], FORMER);
    assert_eq!(
        kinds(&Value::from(with_comment)),
        ["comment", "concluded", "created"]
    );
    assert_eq!(
        kinds(&reopened),
        ["status", "comment", "concluded", "created"]
    );
    assert_eq!(reopened[2], old[0]);
    assert_eq!(Value::from(reopened_in_pages), reopened);
    assert_eq!(
        kinds(&again),
        [
            "status",
            "status",
            "status",
            "comment",
            "concluded",
            "created"
        ]
    );
    assert_eq!(again[4], old[0]);
}

#[sqlx::test(migrations = false)]
async fn an_old_conclusion_of_today_stays_before_the_reopening_and_a_new_one_is_told_once(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let old = api.task(&area, vec![api.joao], None).await;
    let recent = api.task(&area, vec![api.joao], None).await;
    for task in [&old, &recent] {
        api.status(As::Owner, task, json!({ "status": "done" }))
            .await;
    }
    sqlx::query("DELETE FROM tasks.task_events WHERE task_id = $1 AND to_status = 'done'")
        .bind(Uuid::parse_str(old["id"].as_str().unwrap()).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    for task in [&old, &recent] {
        api.status(As::Owner, task, json!({ "status": "to_do" }))
            .await;
    }

    let shown = api.timeline(As::Owner, &old).await;
    let told = api.timeline(As::Owner, &recent).await;

    assert_eq!(kinds(&shown), ["status", "concluded", "created"]);
    assert_eq!(shown[1]["concluded_on"], json!(day(0)));
    assert_eq!(kinds(&told), ["status", "status", "created"]);
}

#[sqlx::test(migrations = false)]
async fn a_cursor_or_a_limit_that_is_not_ours_is_a_malformed_request(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let id = Uuid::now_v7();

    for query in [
        "limit=0".to_string(),
        "limit=101".to_string(),
        "limit=-1".to_string(),
        "after=".to_string(),
        "after=1.comment".to_string(),
        format!("after=x.comment.{id}"),
        format!("after=1.file.{id}"),
        format!("after=-1.comment.{id}"),
        format!("after={}.comment.{id}", i64::MAX),
        "after=1.comment.x".to_string(),
    ] {
        let (status, _) = api
            .owner(Method::GET, &uri(&task, &format!("timeline?{query}")), None)
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_comment_sent_again_with_its_key_is_saved_once(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let key = Uuid::now_v7().to_string();
    let send = async |user_id: Uuid, text: &str| {
        let request = Request::builder()
            .method(Method::POST)
            .uri(uri(&task, "comments"))
            .header("content-type", "application/json")
            .header("idempotency-key", &key)
            .body(Body::from(json!({ "text": text }).to_string()))
            .unwrap();
        let response = api.raw(As::Member(user_id, NOBODY), request).await;
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap())
    };

    let (first, second) = tokio::join!(send(api.joao, "Terça"), send(api.joao, "Terça"));
    let (other_text, reused) = send(api.joao, "Quarta").await;
    let (stranger, _) = send(api.pedro, "Terça").await;

    let mut statuses = [first.0, second.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CREATED]);
    assert_eq!(first.1, second.1);
    assert_eq!(other_text, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reused["error"]["code"], "idempotency_key_reused");
    assert_eq!(stranger, StatusCode::FORBIDDEN);
    let shown = api.timeline(As::Owner, &task).await;
    assert_eq!(kinds(&shown), ["comment", "created"]);
}
