use super::*;

struct World {
    connected: Connected,
    own_task: String,
    own_request: String,
    other_task: String,
    other_request: String,
}

async fn created(connected: &Connected, path: &str, body: Value) -> Value {
    let (status, _, answer) = connected
        .api
        .call(
            "POST",
            path,
            Some(&connected.session),
            Some(&connected.company),
            Some(body),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{path} {answer}");
    answer["data"].clone()
}

fn id_of(record: &Value) -> String {
    record["id"].as_str().unwrap().to_string()
}

fn quote(store: &str) -> Value {
    json!({ "store_name": store, "product_unit_price": 25_000, "service_unit_price": 0 })
}

async fn request_in(connected: &Connected, task_id: &str) -> String {
    id_of(
        &created(
            connected,
            "/purchase-requests",
            json!({
                "task_id": task_id,
                "item": "Câmera externa",
                "quantity": "8",
                "unit": "unit",
                "requested_by": "Ana",
                "quote": quote("Loja A"),
            }),
        )
        .await,
    )
}

async fn without_permissions(connected: &Connected, user_id: Uuid) {
    sqlx::query("UPDATE party.members SET role = 'restricted' WHERE user_id = $1")
        .bind(user_id)
        .execute(&connected.api.pool)
        .await
        .unwrap();
}

async fn dora(pool: &PgPool) -> Uuid {
    sqlx::query_scalar("SELECT id FROM party.users WHERE email = 'dora@example.com'")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn world(pool: PgPool, scope: &str) -> World {
    let connected = connect_assistant_with(pool, scope).await;
    let dora = dora(&connected.api.pool).await;
    let ana = confirmed_user_ana(&connected.api).await;
    add_ana(&connected.api, &connected.session, &connected.company).await;
    let area = id_of(&created(&connected, "/areas", json!({ "name": "Geral" })).await);
    let mut tasks = Vec::new();
    for (title, responsible) in [("Cotação das câmeras", dora), ("Trocar a lona", ana)] {
        let task = created(
            &connected,
            "/tasks",
            json!({ "title": title, "area_id": area, "responsible_ids": [responsible] }),
        )
        .await;
        tasks.push(id_of(&task));
    }
    let own_request = request_in(&connected, &tasks[0]).await;
    let other_request = request_in(&connected, &tasks[1]).await;
    without_permissions(&connected, dora).await;
    World {
        connected,
        own_task: tasks[0].clone(),
        own_request,
        other_task: tasks[1].clone(),
        other_request,
    }
}

impl World {
    async fn read(&self, path: &str) -> (StatusCode, Value) {
        mcp_get(
            &self.connected.api.router,
            path,
            &self.connected.access,
            Some(MCP_SECRET),
        )
        .await
    }

    async fn assert_reads(&self) {
        let (status, request) = self
            .read(&format!("/purchase-requests/{}", self.own_request))
            .await;
        assert_eq!(status, StatusCode::OK, "{request}");
        assert_eq!(request["data"]["quotes"][0]["total"], 200_000);
        assert_eq!(request["data"]["task"]["title"], "Cotação das câmeras");
        let (status, listed) = self
            .read(&format!("/purchase-requests?task_id={}", self.own_task))
            .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        assert_eq!(listed["data"][0]["lowest_total"], 200_000);
        assert_eq!(listed["data"][0]["quotes"][0]["store_name"], "Loja A");
        for path in [
            "/purchase-requests".to_string(),
            format!("/purchase-requests/{}", self.other_request),
            format!("/purchase-requests?task_id={}", self.other_task),
        ] {
            let (status, answer) = self.read(&path).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path} {answer}");
        }
    }

    async fn quotes(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM procurement.quotes")
            .fetch_one(&self.connected.api.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test]
async fn a_read_connection_of_a_responsible_sees_the_prices_of_his_task_and_writes_nothing(
    pool: PgPool,
) {
    let world = world(pool, "read").await;
    world.assert_reads().await;

    let own = format!("/purchase-requests/{}", world.own_request);
    let (_, request) = world.read(&own).await;
    let quote_id = request["data"]["quotes"][0]["id"].as_str().unwrap();
    for (method, path, body) in [
        ("POST", format!("{own}/quotes"), quote("Loja B")),
        (
            "PATCH",
            format!("{own}/quotes/{quote_id}"),
            json!({ "freight": 8_000 }),
        ),
        (
            "POST",
            format!("{own}/mark"),
            json!({ "quote_id": quote_id }),
        ),
        ("POST", format!("{own}/unmark"), json!({})),
        (
            "POST",
            "/purchase-requests".to_string(),
            json!({
                "task_id": world.own_task, "item": "Cabo", "quantity": "1", "unit": "roll",
                "requested_by": "Dora", "quote": quote("Loja B"),
            }),
        ),
    ] {
        let Connected { api, access, .. } = &world.connected;
        let (status, answer) = mcp_send(
            &api.router,
            "POST",
            "/assistant/confirmations",
            access,
            None,
            &json!({ "tool": "preview_write", "items": [{ "method": method, "path": path, "body": body }] }),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path} {answer}");
        let (status, answer) = mcp_send(&api.router, method, &path, access, None, &body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path} {answer}");
    }
    assert_eq!(world.quotes().await, 2);
}

#[sqlx::test]
async fn a_full_connection_of_a_responsible_quotes_in_his_task_only(pool: PgPool) {
    let world = world(pool, "full").await;
    world.assert_reads().await;
    let Connected { api, access, .. } = &world.connected;

    for (request, expected) in [
        (&world.own_request, StatusCode::CREATED),
        (&world.other_request, StatusCode::FORBIDDEN),
    ] {
        let path = format!("/purchase-requests/{request}/quotes");
        let (status, answer) = confirmed_send(api, access, "POST", &path, quote("Loja B")).await;
        assert_eq!(status, expected, "{answer}");
    }
    assert_eq!(world.quotes().await, 3);
}

#[sqlx::test]
async fn an_employee_with_an_account_sees_the_prices_while_his_record_is_current(pool: PgPool) {
    let connected = connect_assistant_with(pool, "read").await;
    let Connected {
        api,
        session,
        company,
        ..
    } = &connected;
    let dora = dora(&api.pool).await;
    let partner = id_of(
        &created(
            &connected,
            "/partners",
            json!({
                "name": "Dora", "phone": "(14) 98888-7777",
                "document": "111.444.777-35", "types": ["employee"],
            }),
        )
        .await,
    );
    sqlx::query(
        "INSERT INTO staff.employees
           (id, company_id, partner_id, kind, user_id, job_title, admitted_on, version, created_at)
         VALUES ($1, $2::uuid, $3::uuid, 'registered', $4, 'Operadora', '2025-01-01', 1, now())",
    )
    .bind(Uuid::now_v7())
    .bind(company)
    .bind(&partner)
    .bind(dora)
    .execute(&api.pool)
    .await
    .unwrap();
    let area = id_of(&created(&connected, "/areas", json!({ "name": "Geral" })).await);
    let task = created(
        &connected,
        "/tasks",
        json!({
            "title": "Cotação das câmeras",
            "area_id": area,
            "responsibles": [{ "kind": "employee", "id": partner }],
        }),
    )
    .await;
    let path = format!(
        "/purchase-requests/{}",
        request_in(&connected, &id_of(&task)).await
    );
    without_permissions(&connected, dora).await;

    let (status, _, request) = api
        .call("GET", &path, Some(session), Some(company), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{request}");
    assert_eq!(request["data"]["quotes"][0]["total"], 200_000);

    sqlx::query("UPDATE staff.employees SET terminated_on = '2025-06-01'")
        .execute(&api.pool)
        .await
        .unwrap();
    let (status, _, refused) = api
        .call("GET", &path, Some(session), Some(company), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
}

#[sqlx::test]
async fn an_integration_key_never_has_the_right_of_a_responsible(pool: PgPool) {
    let connected = connect_assistant_with(pool, "read").await;
    let dora = dora(&connected.api.pool).await;
    let area = id_of(&created(&connected, "/areas", json!({ "name": "Geral" })).await);
    let task = id_of(
        &created(
            &connected,
            "/tasks",
            json!({ "title": "Cotação das câmeras", "area_id": area, "responsible_ids": [dora] }),
        )
        .await,
    );
    let request = request_in(&connected, &task).await;
    let bearer = integration_key(
        &connected.api,
        &connected.session,
        &connected.company,
        &["task:read"],
    )
    .await;

    for path in [
        format!("/purchase-requests/{request}"),
        format!("/purchase-requests?task_id={task}"),
    ] {
        let (status, _, answer) = connected
            .api
            .call("GET", &path, Some(&bearer), None, None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    }
}

#[sqlx::test]
async fn a_changed_responsible_loses_and_gains_the_right_with_the_task(pool: PgPool) {
    let connected = connect_assistant_with(pool, "read").await;
    let Connected {
        api,
        session,
        company,
        ..
    } = &connected;
    let dora = dora(&api.pool).await;
    let ana = confirmed_user_ana(api).await;
    add_ana(api, session, company).await;
    let ana_session = session_of(&api.pool, ana).await;
    let area = id_of(&created(&connected, "/areas", json!({ "name": "Geral" })).await);
    let task = created(
        &connected,
        "/tasks",
        json!({ "title": "Cotação das câmeras", "area_id": area, "responsible_ids": [ana] }),
    )
    .await;
    let task = format!("/tasks/{}", id_of(&task));
    let request = request_in(&connected, task.trim_start_matches("/tasks/")).await;
    let request = format!("/purchase-requests/{request}");

    for (responsible, read, quoted) in [
        (None, StatusCode::OK, StatusCode::CREATED),
        (Some(dora), StatusCode::FORBIDDEN, StatusCode::FORBIDDEN),
        (Some(ana), StatusCode::OK, StatusCode::CREATED),
    ] {
        if let Some(responsible) = responsible {
            let (status, _, answer) = api
                .call(
                    "PATCH",
                    &task,
                    Some(session),
                    Some(company),
                    Some(json!({ "responsible_ids": [responsible] })),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{answer}");
        }
        let (status, _, answer) = api
            .call("GET", &request, Some(&ana_session), Some(company), None)
            .await;
        assert_eq!(status, read, "{answer}");
        let (status, _, answer) = api
            .call(
                "POST",
                &format!("{request}/quotes"),
                Some(&ana_session),
                Some(company),
                Some(quote("Loja B")),
            )
            .await;
        assert_eq!(status, quoted, "{answer}");
    }
}

struct AssistantRequest {
    connected: Connected,
    path: String,
    quote_id: String,
}

impl AssistantRequest {
    async fn new(pool: PgPool) -> Self {
        let connected = connect_assistant_with(pool, "full").await;
        let dora = dora(&connected.api.pool).await;
        let area = id_of(&created(&connected, "/areas", json!({ "name": "Geral" })).await);
        let task = created(
            &connected,
            "/tasks",
            json!({ "title": "Cotação das câmeras", "area_id": area, "responsible_ids": [dora] }),
        )
        .await;
        let path = format!(
            "/purchase-requests/{}",
            request_in(&connected, &id_of(&task)).await
        );
        let mut request = Self {
            connected,
            path,
            quote_id: String::new(),
        };
        let read = request.read().await;
        assert_eq!(read["task"]["title"], "Cotação das câmeras");
        request.quote_id = id_of(&read["quotes"][0]);
        request
    }

    async fn read(&self) -> Value {
        let Connected { api, access, .. } = &self.connected;
        let (status, mut answer) = mcp_get(&api.router, &self.path, access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["data"].take()
    }

    async fn confirm(&self, step: &str, body: Value) -> (StatusCode, Value) {
        let Connected { api, access, .. } = &self.connected;
        let path = format!("{}/{step}", self.path);
        confirmed_send(api, access, "POST", &path, body).await
    }

    async fn confirm_at_the_version_read(&self, step: &str, mut body: Value) -> Value {
        body["version"] = self.read().await["version"].clone();
        let (status, answer) = self.confirm(step, body).await;
        assert_eq!(status, StatusCode::OK, "{step} {answer}");
        self.read().await
    }

    async fn require_approval(&self) {
        let Connected {
            api,
            session,
            company,
            ..
        } = &self.connected;
        let (status, _, answer) = api
            .call(
                "PATCH",
                "/procurement/settings",
                Some(session),
                Some(company),
                Some(json!({ "approval_required": true })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }
}

#[sqlx::test]
async fn a_confirmed_buy_of_a_request_of_a_task_needs_its_version(pool: PgPool) {
    let request = AssistantRequest::new(pool).await;
    let purchase = json!({ "quote_id": request.quote_id, "bought_by": "Marquinho" });

    let (status, refused) = request.confirm("buy", purchase.clone()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["field"], "version");

    let bought = request.confirm_at_the_version_read("buy", purchase).await;
    assert_eq!(bought["status"], "bought");
    assert_eq!(bought["bought"]["bought_by"], "Marquinho");
    assert_eq!(bought["choice"]["amount"], 200_000);
}

#[sqlx::test]
async fn a_confirmed_choice_on_a_request_of_a_task_needs_its_version(pool: PgPool) {
    let request = AssistantRequest::new(pool).await;
    request.require_approval().await;
    let choice = json!({ "quote_id": request.quote_id });

    let (status, refused) = request.confirm("choose", choice.clone()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["field"], "version");

    let chosen = request.confirm_at_the_version_read("choose", choice).await;
    assert_eq!(chosen["status"], "awaiting_approval");
    assert_eq!(chosen["choice"]["amount"], 200_000);
}

#[sqlx::test]
async fn the_assistant_unmarks_a_quote_of_a_request_of_a_task(pool: PgPool) {
    let request = AssistantRequest::new(pool).await;
    let before = request.read().await["version"].clone();
    let marked = request
        .confirm_at_the_version_read("mark", json!({ "quote_id": request.quote_id }))
        .await;
    assert_eq!(marked["mark"]["quote_id"], request.quote_id);

    let (status, stale) = request
        .confirm("unmark", json!({ "version": before }))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{stale}");

    let unmarked = request
        .confirm_at_the_version_read("unmark", json!({}))
        .await;
    assert_eq!(unmarked["mark"], Value::Null);
}

#[sqlx::test]
async fn the_history_hides_a_removed_quote_s_files_from_who_does_not_see_the_price(pool: PgPool) {
    let connected = connect_assistant_with(pool, "read").await;
    let Connected {
        api,
        session,
        company,
        ..
    } = &connected;
    let request = created(
        &connected,
        "/purchase-requests",
        json!({
            "item": "Câmera externa", "quantity": "8", "unit": "unit",
            "requested_by": "Ana", "quote": quote("Loja A"),
        }),
    )
    .await;
    let quote_id = id_of(&request["quotes"][0]);
    sqlx::query(
        "INSERT INTO procurement.quote_files
           (id, company_id, quote_id, kind, content_type, size_bytes, sha256, original_name,
            uploaded_by, uploaded_at)
         VALUES ($1, $2::uuid, $3::uuid, 'pdf', 'application/pdf', 9, repeat('a', 64),
                 'orcamento.pdf', $1, now())",
    )
    .bind(Uuid::now_v7())
    .bind(company)
    .bind(&quote_id)
    .execute(&api.pool)
    .await
    .unwrap();
    let path = format!("/purchase-requests/{}/quotes/{quote_id}", id_of(&request));
    let call = |method: &'static str, path: String| async move {
        let (status, _, body) = api
            .call(method, &path, Some(session), Some(company), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{path} {body}");
        body
    };
    call("DELETE", path).await;
    api.dispatcher.deliver_pending().await;
    let history = "/change-records?action=procurement.quote.remove".to_string();
    let file = |body: &Value| body["data"][0]["before"]["files"][0].clone();

    let seen = call("GET", history.clone()).await;
    assert_eq!(file(&seen)["original_name"], "orcamento.pdf", "{seen}");

    without_permissions(&connected, dora(&api.pool).await).await;
    sqlx::query(
        "INSERT INTO party.member_permissions (member_id, permission)
         SELECT id, 'change_record:read' FROM party.members",
    )
    .execute(&api.pool)
    .await
    .unwrap();
    let hidden = call("GET", history).await;
    assert_eq!(file(&hidden)["original_name"], "[restricted]", "{hidden}");
    assert!(!hidden.to_string().contains("orcamento.pdf"));
}
