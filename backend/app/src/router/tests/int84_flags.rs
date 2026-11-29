#![allow(clippy::unwrap_used)]

use super::cameras_wiring::cameras_on;
use super::*;

async fn start(pool: PgPool, service_contracts: bool, cameras: bool) -> Running {
    let (config, gateways) = cameras_on();
    let config = Config {
        service_contracts_enabled: service_contracts,
        cameras_enabled: cameras,
        ..config
    };
    Running::start_with_gateways(pool, config, gateways).await
}

async fn is_served(api: &Running, token: &str, company: &str, path: &str) -> bool {
    let (status, _, _) = api
        .call("GET", path, Some(token), Some(company), None)
        .await;
    status != StatusCode::NOT_FOUND
}

async fn surface(api: &Running) -> (bool, bool, Vec<String>) {
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    let contracts = is_served(api, &token, &company, "/service-contracts").await;
    let statements = is_served(api, &token, &company, "/service-statements").await;
    assert_eq!(contracts, statements);
    let cameras = is_served(api, &token, &company, "/cameras").await;
    let (status, _, body) = api
        .call("GET", "/permissions", Some(&token), None, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let permissions: Vec<String> = serde_json::from_value(body["data"].clone()).unwrap();
    (contracts, cameras, permissions)
}

fn offers_service_contracts(permissions: &[String]) -> bool {
    permissions.contains(&"service_contract:read".to_owned())
        && permissions.contains(&"service_statement:create".to_owned())
}

fn offers_cameras(permissions: &[String]) -> bool {
    monitoring::PERMISSIONS
        .iter()
        .all(|permission| permissions.iter().any(|offered| offered == permission))
}

fn offers_no_service_contracts(permissions: &[String]) -> bool {
    !permissions.iter().any(|permission| {
        permission.starts_with("service_contract:") || permission.starts_with("service_statement:")
    })
}

fn offers_no_cameras(permissions: &[String]) -> bool {
    !permissions
        .iter()
        .any(|permission| monitoring::PERMISSIONS.contains(&permission.as_str()))
}

#[sqlx::test]
async fn with_both_flags_off_neither_feature_has_a_route_or_a_permission(pool: PgPool) {
    let api = start(pool, false, false).await;

    let (contracts, cameras, permissions) = surface(&api).await;

    assert!(!contracts && !cameras);
    assert!(offers_no_service_contracts(&permissions) && offers_no_cameras(&permissions));
    assert!(permissions.contains(&"contract:read".to_owned()));
}

#[sqlx::test]
async fn only_the_service_contracts_flag_serves_service_contracts_and_no_camera(pool: PgPool) {
    let api = start(pool, true, false).await;

    let (contracts, cameras, permissions) = surface(&api).await;

    assert!(contracts && !cameras);
    assert!(offers_service_contracts(&permissions) && offers_no_cameras(&permissions));
}

#[sqlx::test]
async fn only_the_cameras_flag_serves_cameras_and_no_service_contract(pool: PgPool) {
    let api = start(pool, false, true).await;

    let (contracts, cameras, permissions) = surface(&api).await;

    assert!(!contracts && cameras);
    assert!(offers_no_service_contracts(&permissions) && offers_cameras(&permissions));
}

#[sqlx::test]
async fn with_both_flags_on_both_features_have_their_routes_and_permissions(pool: PgPool) {
    let api = start(pool, true, true).await;

    let (contracts, cameras, permissions) = surface(&api).await;

    assert!(contracts && cameras);
    assert!(offers_service_contracts(&permissions) && offers_cameras(&permissions));
}
