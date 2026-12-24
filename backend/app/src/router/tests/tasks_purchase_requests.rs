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
