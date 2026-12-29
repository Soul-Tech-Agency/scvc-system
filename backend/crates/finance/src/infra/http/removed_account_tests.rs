use super::*;

async fn removed(api: &Api, name: &str) -> Value {
    let account = api
        .created(
            "/accounts",
            json!({ "name": name, "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    api.ok(Method::DELETE, &format!("/accounts/{}", id(&account)), None)
        .await;
    account
}

fn names(list: &Value) -> Vec<&str> {
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|account| account["name"].as_str().unwrap())
        .collect()
}

#[sqlx::test(migrations = false)]
async fn a_removed_account_is_listed_apart_and_comes_back_once(pool: PgPool) {
    let mut api = api(&pool).await;
    let company_id = std::mem::replace(&mut api.company_id, Uuid::now_v7());
    let foreign = removed(&api, "Conta de outra companhia").await;
    api.company_id = company_id;
    removed(&api, "Banco antigo").await;
    let old = removed(&api, "Caixa antigo").await;

    let listed = api.ok(Method::GET, "/accounts/removed", None).await;
    assert_eq!(names(&listed), ["Caixa antigo", "Banco antigo"]);
    assert_eq!(listed["meta"]["total"], 2);
    let row = &listed["data"][0];
    assert_eq!(row["id"], old["id"]);
    assert!(row["deleted_at"].is_string());
    assert_eq!(row["shared"], false);
    let restore = format!("/accounts/{}/restore", id(&old));
    let body = Some(json!({ "version": row["version"] }));
    assert_eq!(
        api.error(
            Method::POST,
            &format!("/accounts/{}/restore", id(&foreign)),
            body.clone()
        )
        .await,
        (StatusCode::NOT_FOUND, "not_found".to_string())
    );

    let back = api.ok(Method::POST, &restore, body.clone()).await;
    assert_eq!(back["data"]["deleted_at"], Value::Null);
    assert_eq!(
        names(&api.ok(Method::GET, "/accounts", None).await),
        ["Caixa antigo"]
    );
    assert_eq!(
        names(&api.ok(Method::GET, "/accounts/removed", None).await),
        ["Banco antigo"]
    );
    assert_eq!(
        api.error(Method::POST, &restore, body).await,
        (StatusCode::NOT_FOUND, "not_found".to_string())
    );
}

#[sqlx::test(migrations = false)]
async fn a_restore_refuses_a_name_in_use_and_an_old_version(pool: PgPool) {
    let api = api(&pool).await;
    let old = removed(&api, "Caixa").await;
    let restore = format!("/accounts/{}/restore", id(&old));
    let listed = api.ok(Method::GET, "/accounts/removed", None).await;
    let version = listed["data"][0]["version"].as_i64().unwrap();

    assert_eq!(
        api.error(
            Method::POST,
            &restore,
            Some(json!({ "version": version - 1 }))
        )
        .await,
        (StatusCode::CONFLICT, "conflict".to_string())
    );
    assert_eq!(
        api.error(Method::POST, &restore, Some(json!({}))).await.0,
        StatusCode::BAD_REQUEST
    );
    api.created(
        "/accounts",
        json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
    )
    .await;
    assert_eq!(
        api.error(Method::POST, &restore, Some(json!({ "version": version })))
            .await,
        (StatusCode::CONFLICT, "account_name_in_use".to_string())
    );
    assert_eq!(
        api.ok(Method::GET, "/accounts/removed", None).await["meta"]["total"],
        1
    );
}

const MONTH_CLOSED: &str = "O mês 03/2026 está fechado no financeiro. Para lançar ou corrigir nesse mês, o dono precisa reabrir o mês.";

async fn close_march(api: &Api, pool: &PgPool) {
    sqlx::query(
        "INSERT INTO finance.month_closes (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES (gen_random_uuid(), $1, '2026-03-01', gen_random_uuid(), now(), 'manual')",
    )
    .bind(api.company_id)
    .execute(pool)
    .await
    .unwrap();
}

async fn restore(api: &Api, account: &Value) {
    let listed = api.ok(Method::GET, "/accounts/removed", None).await;
    let row = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == account["id"])
        .unwrap();
    api.ok(
        Method::POST,
        &format!("/accounts/{}/restore", id(account)),
        Some(json!({ "version": row["version"] })),
    )
    .await;
}

async fn restored_at(pool: &PgPool, account: &Value) -> Option<chrono::DateTime<chrono::Utc>> {
    sqlx::query_scalar("SELECT restored_at FROM finance.accounts WHERE id = $1")
        .bind(Uuid::parse_str(&id(account)).unwrap())
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn figures(pool: &PgPool) -> (i64, i64) {
    sqlx::query_as(
        "SELECT count(*), COALESCE(SUM(CASE WHEN direction = 'in' THEN amount ELSE -amount END), 0)::bigint
         FROM finance.transactions WHERE deleted_at IS NULL",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn cash(api: &Api, name: &str, opening_balance: i64) -> Value {
    api.created(
        "/accounts",
        json!({ "name": name, "kind": "cash", "opening_balance": opening_balance, "opening_on": "2026-01-01" }),
    )
    .await
}

fn light(account: &Value, category: &str, occurred_on: &str) -> Value {
    json!({ "account_id": account["id"], "direction": "out", "amount": 1_000, "occurred_on": occurred_on, "description": "Luz", "category_id": category })
}

/// Every write that reaches a transaction of the account in March, in an order in which each one
/// is valid when nothing refuses it.
async fn march_writes(api: &Api, account: &Value, other: &Value) -> Vec<(Method, String, Value)> {
    let energy = api.category("Energia").await;
    let corrected = api
        .created("/transactions", light(account, &energy, "2026-03-10"))
        .await;
    let moved = api
        .created("/transactions", light(account, &energy, "2026-03-10"))
        .await;
    let undone = api
        .created("/transactions", light(account, &energy, "2026-03-10"))
        .await;
    let transfer = |from: &Value, to: &Value| {
        (
            format!("/accounts/{}/transfer", id(from)),
            json!({ "to_account_id": to["id"], "amount": 1_000, "occurred_on": "2026-03-11", "description": "Depósito" }),
        )
    };
    let (uri, body) = transfer(account, other);
    let sent = api.created(&uri, body).await;
    let outgoing = format!("/transactions/{}", sent["outgoing"]["id"].as_str().unwrap());
    let title = api.payable_to_the_supplier().await;
    let settle = |amount: i64| json!({ "title_id": title["id"], "installment_number": 1, "account_id": account["id"], "amount": amount, "settled_on": "2026-03-12" });
    let settlement = api.created("/settlements", settle(1_000)).await;
    let settlement = format!("/settlements/{}", id(&settlement));
    let (into, into_body) = transfer(other, account);
    let (from, from_body) = transfer(account, other);
    vec![
        (
            Method::POST,
            "/transactions".into(),
            light(account, &energy, "2026-03-15"),
        ),
        (
            Method::PATCH,
            format!("/transactions/{}", id(&corrected)),
            json!({ "version": 0, "amount": 1_500 }),
        ),
        (
            Method::PATCH,
            format!("/transactions/{}", id(&moved)),
            json!({ "version": 0, "occurred_on": "2026-04-02" }),
        ),
        (
            Method::DELETE,
            format!("/transactions/{}", id(&undone)),
            Value::Null,
        ),
        (Method::POST, into, into_body),
        (Method::POST, from, from_body),
        (
            Method::PATCH,
            outgoing.clone(),
            json!({ "version": 0, "amount": 1_500 }),
        ),
        (Method::DELETE, outgoing, Value::Null),
        (Method::POST, "/settlements".into(), settle(2_000)),
        (
            Method::PATCH,
            settlement.clone(),
            json!({ "amount": 1_500 }),
        ),
        (Method::DELETE, settlement, reversal().unwrap()),
    ]
}

async fn send(api: &Api, (method, uri, body): &(Method, String, Value)) -> (StatusCode, Value) {
    api.owner(method.clone(), uri, (!body.is_null()).then(|| body.clone()))
        .await
}

#[sqlx::test(migrations = false)]
async fn a_restored_account_takes_no_write_in_a_closed_month(pool: PgPool) {
    let api = api(&pool).await;
    let account = cash(&api, "Caixa antigo", 5_000).await;
    let other = cash(&api, "Caixa", 0).await;
    let writes = march_writes(&api, &account, &other).await;
    api.ok(Method::DELETE, &format!("/accounts/{}", id(&account)), None)
        .await;
    close_march(&api, &pool).await;
    let before = figures(&pool).await;

    restore(&api, &account).await;

    assert!(restored_at(&pool, &account).await.is_some());
    assert_eq!(restored_at(&pool, &other).await, None);
    assert_eq!(figures(&pool).await, before);
    for write in &writes {
        let (status, body) = send(&api, write).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{write:?}: {body}"
        );
        assert_eq!(
            body["error"],
            json!({ "code": "period_closed", "message": MONTH_CLOSED, "scope": "month", "month": "2026-03" }),
            "{write:?}"
        );
    }
    assert_eq!(figures(&pool).await, before);
    let energy = api.category("Energia").await;
    for (account, occurred_on) in [(&account, "2026-04-05"), (&other, "2026-03-15")] {
        api.created("/transactions", light(account, &energy, occurred_on))
            .await;
    }

    sqlx::query(
        "UPDATE finance.month_closes
         SET reopened_by = gen_random_uuid(), reopened_at = now(),
             reopen_reason = 'Lançamento esquecido', reopen_cause = 'month_reopen'",
    )
    .execute(&pool)
    .await
    .unwrap();
    for write in &writes {
        let (status, body) = send(&api, write).await;
        assert!(status.is_success(), "{write:?}: {status} {body}");
    }
}

#[sqlx::test(migrations = false)]
async fn an_account_never_removed_keeps_taking_writes_in_a_closed_month(pool: PgPool) {
    let api = api(&pool).await;
    let account = cash(&api, "Caixa antigo", 5_000).await;
    let other = cash(&api, "Caixa", 0).await;
    let writes = march_writes(&api, &account, &other).await;
    close_march(&api, &pool).await;

    for write in &writes {
        let (status, body) = send(&api, write).await;
        assert!(status.is_success(), "{write:?}: {status} {body}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_second_removal_and_a_second_restore_keep_the_month_closed(pool: PgPool) {
    let api = api(&pool).await;
    let account = cash(&api, "Caixa antigo", 1_000).await;
    let energy = api.category("Energia").await;
    let fuel = api.category("Combustível").await;
    let entry = api
        .created("/transactions", light(&account, &energy, "2026-03-10"))
        .await;
    let remove = format!("/accounts/{}", id(&account));
    let recategorize = || {
        (
            Method::PATCH,
            format!("/transactions/{}", id(&entry)),
            json!({ "version": 0, "category_id": fuel }),
        )
    };
    let refused = (StatusCode::UNPROCESSABLE_ENTITY, json!(MONTH_CLOSED));
    let answer = |(status, body): (StatusCode, Value)| (status, body["error"]["message"].clone());
    api.ok(Method::DELETE, &remove, None).await;
    close_march(&api, &pool).await;
    assert_eq!(answer(send(&api, &recategorize()).await), refused);

    restore(&api, &account).await;
    let first = restored_at(&pool, &account).await.unwrap();
    assert_eq!(answer(send(&api, &recategorize()).await), refused);

    api.ok(Method::DELETE, &remove, None).await;
    assert_eq!(restored_at(&pool, &account).await, Some(first));
    assert_eq!(answer(send(&api, &recategorize()).await), refused);

    restore(&api, &account).await;
    assert!(restored_at(&pool, &account).await.unwrap() > first);
    assert_eq!(answer(send(&api, &recategorize()).await), refused);
    let undo = (
        Method::DELETE,
        format!("/transactions/{}", id(&entry)),
        Value::Null,
    );
    assert_eq!(answer(send(&api, &undo).await), refused);
}

#[sqlx::test(migrations = false)]
async fn the_category_of_a_title_paid_by_a_restored_account_stays_in_a_closed_month(pool: PgPool) {
    let api = api(&pool).await;
    let account = cash(&api, "Caixa antigo", 1_000).await;
    let title = api.payable_to_the_supplier().await;
    api.created(
        "/settlements",
        json!({ "title_id": title["id"], "installment_number": 1, "account_id": account["id"], "amount": 1_000, "settled_on": "2026-03-12" }),
    )
    .await;
    api.ok(Method::DELETE, &format!("/accounts/{}", id(&account)), None)
        .await;
    close_march(&api, &pool).await;
    restore(&api, &account).await;

    let (status, code) = api
        .error(
            Method::PATCH,
            &format!("/titles/{}", id(&title)),
            Some(json!({ "version": 1, "category_id": api.category("Combustível").await })),
        )
        .await;

    assert_eq!(
        (status, code.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_closed")
    );
}

#[sqlx::test(migrations = false)]
async fn a_removed_account_undoes_nothing_until_it_is_restored(pool: PgPool) {
    let api = api(&pool).await;
    let account = cash(&api, "Caixa antigo", 5_000).await;
    let other = cash(&api, "Caixa novo", 0).await;
    let energy = api.category("Energia").await;
    let title = api.payable_to_the_supplier().await;
    let mut undos = Vec::new();
    for day in ["2026-03-10", "2026-04-10"] {
        let entry = api
            .created("/transactions", light(&account, &energy, day))
            .await;
        let settlement = api
            .created(
                "/settlements",
                json!({ "title_id": title["id"], "installment_number": 1, "account_id": account["id"], "amount": 1_000, "settled_on": day }),
            )
            .await;
        undos.push(vec![
            format!("/transactions/{}", id(&entry)),
            format!("/settlements/{}", id(&settlement)),
        ]);
    }
    let sent = api
        .created(
            &format!("/accounts/{}/transfer", id(&account)),
            json!({ "to_account_id": other["id"], "amount": 1_000, "occurred_on": "2026-04-11", "description": "Depósito" }),
        )
        .await;
    let [outgoing, incoming] = ["outgoing", "incoming"]
        .map(|side| format!("/transactions/{}", sent[side]["id"].as_str().unwrap()));
    undos[1].extend([outgoing, incoming.clone()]);
    api.ok(Method::DELETE, &format!("/accounts/{}", id(&account)), None)
        .await;
    close_march(&api, &pool).await;
    let before = figures(&pool).await;

    for undo in &undos[0] {
        let (status, body) = api.owner(Method::DELETE, undo, reversal()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{undo}: {body}");
        assert_eq!(body["error"]["message"], MONTH_CLOSED, "{undo}");
    }
    for undo in &undos[1] {
        let (status, body) = api.owner(Method::DELETE, undo, reversal()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{undo}: {body}");
        assert_eq!(body["error"]["code"], "invalid", "{undo}");
        assert_eq!(body["error"]["field"], "account_id", "{undo}");
        assert_eq!(
            body["error"]["message"],
            "A conta Caixa antigo foi removida. Para desfazer este lançamento, restaure a conta antes.",
            "{undo}"
        );
    }
    assert_eq!(figures(&pool).await, before);

    restore(&api, &account).await;
    for undo in undos[1].iter().filter(|undo| **undo != incoming) {
        let (status, body) = api.owner(Method::DELETE, undo, reversal()).await;
        assert!(status.is_success(), "{undo}: {status} {body}");
    }
    assert_eq!(figures(&pool).await, (before.0 - 4, before.1 + 2_000));
}
