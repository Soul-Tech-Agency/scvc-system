//! #84 under the user's condition U-3: `FEATURE_SERVICE_CONTRACTS` off (the default) leaves the
//! service contracts inert, with no route served and no permission offered; on, they are served.

use super::*;

const PATHS: [&str; 3] = [
    "/service-contracts",
    "/service-contracts/next-number",
    "/service-statements",
];

fn with_flag(enabled: bool) -> Config {
    Config {
        service_contracts_enabled: enabled,
        ..config(Environment::Production)
    }
}

async fn statuses(api: &Running) -> Vec<(String, StatusCode, Value)> {
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    let mut answers = Vec::new();
    for path in PATHS {
        let (status, _, body) = api
            .call("GET", path, Some(&token), Some(&company), None)
            .await;
        answers.push((format!("GET {path}"), status, body));
    }
    let (status, _, body) = api
        .call(
            "POST",
            "/service-statements/preview",
            Some(&token),
            Some(&company),
            Some(json!({})),
        )
        .await;
    answers.push(("POST /service-statements/preview".to_owned(), status, body));
    answers
}

async fn served_permissions(api: &Running) -> Vec<String> {
    let token = api.sign_up_and_log_in().await;
    let (status, _, body) = api
        .call("GET", "/permissions", Some(&token), None, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    serde_json::from_value(body["data"].clone()).unwrap()
}

#[sqlx::test]
async fn the_service_contract_routes_are_not_served_while_the_flag_is_off(pool: PgPool) {
    let api = Running::start_with(pool, with_flag(false)).await;

    for (route, status, body) in statuses(&api).await {
        assert_eq!(status, StatusCode::NOT_FOUND, "{route}: {body}");
    }
}

#[sqlx::test]
async fn the_service_contract_routes_are_served_while_the_flag_is_on(pool: PgPool) {
    let api = Running::start_with(pool, with_flag(true)).await;

    for (route, status, body) in statuses(&api).await {
        assert_ne!(status, StatusCode::NOT_FOUND, "{route}: {body}");
    }
}

#[sqlx::test]
async fn no_service_contract_permission_is_offered_while_the_flag_is_off(pool: PgPool) {
    let api = Running::start_with(pool, with_flag(false)).await;

    let permissions = served_permissions(&api).await;

    assert!(
        !permissions.iter().any(|permission| {
            permission.starts_with("service_contract:")
                || permission.starts_with("service_statement:")
        }),
        "{permissions:?}"
    );
    assert!(permissions.contains(&"contract:read".to_owned()));
}

#[sqlx::test]
async fn the_service_contract_permissions_are_offered_while_the_flag_is_on(pool: PgPool) {
    let api = Running::start_with(pool, with_flag(true)).await;

    let permissions = served_permissions(&api).await;

    assert!(permissions.contains(&"service_contract:read".to_owned()));
    assert!(permissions.contains(&"service_statement:create".to_owned()));
}
