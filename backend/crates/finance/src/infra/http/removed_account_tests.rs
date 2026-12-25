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
