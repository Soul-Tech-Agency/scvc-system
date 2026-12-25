use super::*;

const NOBODY: &[&str] = &[];

fn uri(task: &Value) -> String {
    format!("/tasks/{}/steps", task["id"].as_str().unwrap())
}

fn step_uri(task: &Value, step: &Value) -> String {
    format!("{}/{}", uri(task), step["id"].as_str().unwrap())
}

fn texts(body: &Value) -> Vec<&str> {
    body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["text"].as_str().unwrap())
        .collect()
}

impl Api {
    async fn steps(&self, task: &Value, names: &[&str]) -> Vec<Value> {
        let mut last = Value::Null;
        for text in names {
            last = self
                .created(As::Owner, &uri(task), json!({ "text": text }))
                .await;
        }
        last.as_array().unwrap().clone()
    }
}

#[sqlx::test(migrations = false)]
async fn ac25_a_responsible_without_permissions_adds_and_ticks_and_the_list_says_who(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let joao = As::Member(api.joao, NOBODY);

    let added = api
        .created(joao, &uri(&task), json!({ "text": " Medir " }))
        .await;
    let (status, ticked) = api
        .call(
            joao,
            Method::PATCH,
            &step_uri(&task, &added[0]),
            Some(json!({ "done": true })),
        )
        .await;
    let (read, listed) = api.call(joao, Method::GET, &uri(&task), None).await;

    assert_eq!(added[0]["text"], "Medir");
    assert_eq!(added[0]["done"], false);
    assert_eq!(added[0]["done_by"], Value::Null);
    assert_eq!(status, StatusCode::OK, "{ticked}");
    assert_eq!(read, StatusCode::OK);
    assert_eq!(ticked, listed);
    let step = &listed["data"][0];
    assert_eq!(step["position"], 1);
    assert_eq!(step["done"], true);
    assert_eq!(step["done_by"]["name"], "João");
    assert!(step["done_at"].is_string());
    let recorded = actions(&pool).await;
    let names: Vec<&str> = recorded
        .iter()
        .map(|action| action.action.as_str())
        .filter(|name| name.starts_with("tasks.task_step."))
        .collect();
    assert_eq!(
        names,
        ["tasks.task_step.register", "tasks.task_step.update"]
    );
}

#[sqlx::test(migrations = false)]
async fn ac25_who_may_write_each_thing(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let all = uri(&task);
    let (yes, made, no, gone) = (
        StatusCode::OK,
        StatusCode::CREATED,
        StatusCode::FORBIDDEN,
        StatusCode::NOT_FOUND,
    );
    let responsible = As::Member(api.joao, NOBODY);
    let requester = As::Member(api.ana, &["task:read"]);
    let requester_who_cannot_open = As::Member(api.ana, NOBODY);
    let reader = As::Member(api.pedro, &["task:read"]);
    let without_the_task = As::Member(api.pedro, NOBODY);
    let editor = As::Member(api.pedro, &["task:read", "task:update"]);
    let key = As::Key(&["task:read", "task:update"]);

    for (name, who, expected) in [
        ("responsible", responsible, [yes, made, yes, no, no, no]),
        ("requester", requester, [yes, no, no, yes, yes, yes]),
        (
            "requester who cannot open the task",
            requester_who_cannot_open,
            [no; 6],
        ),
        (
            "updater who cannot read tasks",
            As::Member(api.pedro, &["task:update"]),
            [yes, made, yes, yes, yes, yes],
        ),
        ("reader", reader, [yes, no, no, no, no, no]),
        ("member without the task", without_the_task, [no; 6]),
        ("integration key", key, [no; 6]),
        ("owner of another company", As::Stranger, [gone; 6]),
        (
            "the responsible in another company",
            As::SamePersonElsewhere(api.joao),
            [no; 6],
        ),
        ("editor", editor, [yes, made, yes, yes, yes, yes]),
    ] {
        let steps = api.steps(&task, &["Um", "Dois"]).await;
        let step = step_uri(&task, steps.last().unwrap());
        let mut answers = Vec::new();
        for (method, uri, body) in [
            (Method::GET, &all, None),
            (Method::POST, &all, Some(json!({ "text": "Três" }))),
            (Method::PATCH, &step, Some(json!({ "done": true }))),
            (Method::PATCH, &step, Some(json!({ "text": "Outro" }))),
            (Method::PATCH, &step, Some(json!({ "position": 1 }))),
            (Method::DELETE, &step, None),
        ] {
            let (status, _) = api.call(who, method, uri, body).await;
            answers.push(status);
        }
        assert_eq!(answers, expected, "{name}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_step_answers_only_under_its_own_task(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let other = api.task(&area, vec![api.joao], None).await;
    let step = api.steps(&task, &["Um"]).await[0].clone();

    for (method, body) in [
        (Method::PATCH, Some(json!({ "done": true }))),
        (Method::DELETE, None),
    ] {
        let (status, _) = api
            .owner(method.clone(), &step_uri(&other, &step), body)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method}");
    }
    let (_, kept) = api.owner(Method::GET, &uri(&task), None).await;
    assert_eq!(kept["data"][0]["done"], false);
}

#[sqlx::test(migrations = false)]
async fn a_patch_is_checked_by_each_field_and_refuses_what_it_does_not_know(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let steps = api.steps(&task, &["Um", "Dois", "Três"]).await;
    let last = step_uri(&task, &steps[2]);

    let (mixed, _) = api
        .call(
            As::Member(api.joao, NOBODY),
            Method::PATCH,
            &last,
            Some(json!({ "done": true, "position": 1 })),
        )
        .await;
    let (moved, order) = api
        .owner(
            Method::PATCH,
            &last,
            Some(json!({ "position": 1, "text": "Zero" })),
        )
        .await;
    let (unknown, _) = api
        .owner(Method::PATCH, &last, Some(json!({ "done_by": api.joao })))
        .await;

    assert_eq!(mixed, StatusCode::FORBIDDEN);
    assert_eq!(moved, StatusCode::OK);
    assert_eq!(texts(&order), ["Zero", "Um", "Dois"]);
    assert_eq!(order["data"][0]["done"], false);
    assert_eq!(unknown, StatusCode::BAD_REQUEST);
    for (body, field) in [
        (json!({ "text": " " }), "text"),
        (json!({ "text": "a".repeat(201) }), "text"),
        (json!({ "position": 0 }), "position"),
        (json!({ "position": -1 }), "position"),
    ] {
        let (status, answer) = api.owner(Method::PATCH, &last, Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["field"], field);
    }
}

#[sqlx::test(migrations = false)]
async fn the_51st_step_is_refused_and_the_steps_stay_on_a_concluded_task(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    api.steps(&task, &["Passo"; 50]).await;

    let (status, answer) = api
        .owner(
            Method::POST,
            &uri(&task),
            Some(json!({ "text": "Mais um" })),
        )
        .await;
    let (concluded, _) = api
        .status(
            As::Member(api.joao, NOBODY),
            &task,
            json!({ "status": "done" }),
        )
        .await;
    let (_, listed) = api.owner(Method::GET, &uri(&task), None).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer["error"]["code"], "task_step_limit");
    assert_eq!(concluded, StatusCode::OK);
    assert_eq!(texts(&listed).len(), 50);
}

#[sqlx::test(migrations = false)]
async fn a_former_or_terminated_responsible_no_longer_works_on_the_steps(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let luiz = api.hire("Luiz", Some(api.pedro));
    let task = api
        .created(
            As::Owner,
            "/tasks",
            json!({
                "title": "Varrer",
                "area_id": area["id"],
                "responsibles": [
                    { "kind": "member", "id": api.joao },
                    { "kind": "employee", "id": luiz }
                ]
            }),
        )
        .await;
    let step = step_uri(&task, &api.steps(&task, &["Um"]).await[0]);
    let tick = async |who| {
        let (listed, _) = api.call(who, Method::GET, &uri(&task), None).await;
        let (added, _) = api
            .call(
                who,
                Method::POST,
                &uri(&task),
                Some(json!({ "text": "Dois" })),
            )
            .await;
        let (ticked, _) = api
            .call(who, Method::PATCH, &step, Some(json!({ "done": true })))
            .await;
        [listed, added, ticked]
    };
    let (joao, pedro) = (As::Member(api.joao, NOBODY), As::Member(api.pedro, NOBODY));
    let works = [StatusCode::OK, StatusCode::CREATED, StatusCode::OK];
    assert_eq!(tick(joao).await, works);
    assert_eq!(tick(pedro).await, works);

    api.employees.terminate(api.company_id, luiz, day(-1));
    let (changed, _) = api
        .owner(
            Method::PATCH,
            &format!("/tasks/{}", task["id"].as_str().unwrap()),
            Some(json!({ "responsibles": [{ "kind": "employee", "id": luiz }] })),
        )
        .await;

    assert_eq!(changed, StatusCode::OK);
    assert_eq!(tick(joao).await, [StatusCode::FORBIDDEN; 3]);
    assert_eq!(tick(pedro).await, [StatusCode::FORBIDDEN; 3]);
}

#[sqlx::test(migrations = false)]
async fn a_change_asked_on_an_old_list_conflicts_and_the_audit_says_the_real_place(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Geral").await;
    let task = api.task(&area, vec![api.joao], None).await;
    let steps = api.steps(&task, &["Um", "Dois", "Três"]).await;
    let last = step_uri(&task, &steps[2]);
    let up = json!({ "position": 2, "seen_position": 3, "seen_neighbour_id": steps[1]["id"] });

    let (first, _) = api.owner(Method::PATCH, &last, Some(up)).await;
    let (again, answer) = api
        .owner(
            Method::PATCH,
            &step_uri(&task, &steps[0]),
            Some(json!({ "position": 2, "seen_position": 1, "seen_neighbour_id": steps[1]["id"] })),
        )
        .await;
    let (renamed, _) = api
        .owner(
            Method::PATCH,
            &last,
            Some(json!({ "text": "Quatro", "seen_text": "Dois" })),
        )
        .await;
    let (_, order) = api.owner(Method::GET, &uri(&task), None).await;

    assert_eq!(first, StatusCode::OK);
    assert_eq!(again, StatusCode::CONFLICT);
    assert_eq!(answer["error"]["code"], "conflict");
    assert_eq!(renamed, StatusCode::CONFLICT);
    assert_eq!(texts(&order), ["Um", "Três", "Dois"]);
    let moved = actions(&pool).await.pop().unwrap();
    assert_eq!(moved.before.unwrap()["position"], 3);
    assert_eq!(moved.after.unwrap()["position"], 2);
}
