//! #84: the service contracts are always served (the user removed `FEATURE_SERVICE_CONTRACTS` on
//! 2026-12-01), with their routes mounted and their permissions offered.

use super::*;

const PATHS: [&str; 3] = [
    "/service-contracts",
    "/service-contracts/next-number",
    "/service-statements",
];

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
async fn the_service_contract_routes_are_always_served(pool: PgPool) {
    let api = Running::start_with(pool, config(Environment::Production)).await;

    for (route, status, body) in statuses(&api).await {
        assert_ne!(status, StatusCode::NOT_FOUND, "{route}: {body}");
    }
}

#[sqlx::test]
async fn the_service_contract_permissions_are_always_offered(pool: PgPool) {
    let api = Running::start_with(pool, config(Environment::Production)).await;

    let permissions = served_permissions(&api).await;

    assert!(permissions.contains(&"service_contract:read".to_owned()));
    assert!(permissions.contains(&"service_statement:create".to_owned()));
}
