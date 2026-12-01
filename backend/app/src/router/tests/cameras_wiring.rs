#![allow(clippy::unwrap_used)]

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::*;
use crate::config::MediaConfig;

const AUTH_SECRET: &str = "a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4";

fn media_config() -> MediaConfig {
    MediaConfig {
        internal_bind_address: "127.0.0.1:0".parse().unwrap(),
        auth_secret: AUTH_SECRET.to_string(),
        settings: monitoring::MediaSettings::new(
            "https://media.example.com",
            "rtmp://media.example.com:1935",
            &"c".repeat(64),
            &"b".repeat(64),
            false,
            None,
        )
        .unwrap(),
        api_url: "http://100.64.0.1:9997".to_string(),
        proxy_url: None,
        alert_url: None,
        auth_alert_per_minute: 600,
    }
}

pub(super) fn cameras_on() -> (Config, Gateways) {
    let config = Config {
        cameras_enabled: true,
        media: Some(media_config()),
        ..config(Environment::Production)
    };
    let gateways = Gateways {
        media_server: Some(Arc::new(
            monitoring::MediaMtxGateway::new("http://100.64.0.1:9997", None).unwrap(),
        )),
        ..gateways()
    };
    (config, gateways)
}

async fn farm_of(api: &Running, token: &str) -> String {
    let (status, _, body) = api
        .call(
            "POST",
            "/companies",
            Some(token),
            None,
            Some(json!({
                "name": "Fazenda Santa Rita",
                "document": "11.444.777/0001-61",
                "kind": "farm"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["data"]["id"].as_str().unwrap().to_string()
}

async fn request_records(pool: &PgPool, route: &str) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT payload->'payload' FROM outbox.events
         WHERE event_type = 'RequestHandled' AND payload->'payload'->>'route' = $1
         ORDER BY created_at, id",
    )
    .bind(route)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn basic(password: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("mediamtx:{password}")))
}

async fn ask(router: &Router, authorization: Option<&str>, body: Body) -> (StatusCode, Vec<u8>) {
    let mut builder =
        Request::post(monitoring::MEDIA_AUTH_PATH).header("content-type", "application/json");
    if let Some(authorization) = authorization {
        builder = builder.header("authorization", authorization);
    }
    let response = router
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, bytes.to_vec())
}

#[sqlx::test]
async fn the_camera_routes_are_not_mounted_when_the_cameras_are_off(pool: PgPool) {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;

    let (status, _, body) = api
        .call("GET", "/cameras", Some(&token), Some(&company), None)
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "route_not_found");
}

fn cameras_flag_off() -> (Config, Gateways) {
    let (config, gateways) = cameras_on();
    (
        Config {
            cameras_enabled: false,
            ..config
        },
        gateways,
    )
}

#[sqlx::test]
async fn the_monitoring_routes_are_not_served_while_the_cameras_flag_is_off(pool: PgPool) {
    let (config, gateways) = cameras_flag_off();
    let api = Running::start_with_gateways(pool, config, gateways).await;
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    let camera = "/cameras/0196f0a0-0000-7000-8000-000000000000";

    for (method, path, body) in [
        ("GET", "/cameras".to_string(), None),
        (
            "POST",
            "/cameras".to_string(),
            Some(json!({ "name": "Portaria" })),
        ),
        ("GET", camera.to_string(), None),
        (
            "PATCH",
            camera.to_string(),
            Some(json!({ "name": "Pátio" })),
        ),
        ("DELETE", camera.to_string(), None),
        ("POST", format!("{camera}/rotate-key"), None),
        ("POST", format!("{camera}/viewer-tokens"), None),
    ] {
        let (status, _, answer) = api
            .call(method, &path, Some(&token), Some(&company), body)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
        assert_eq!(
            answer["error"]["code"], "route_not_found",
            "{method} {path}"
        );
    }
}

#[sqlx::test]
async fn the_monitoring_routes_are_served_while_the_cameras_flag_is_on(pool: PgPool) {
    let (config, gateways) = cameras_on();
    let api = Running::start_with_gateways(pool, config, gateways).await;
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;

    let (status, _, body) = api
        .call("GET", "/cameras", Some(&token), Some(&company), None)
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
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
async fn the_permission_catalog_lists_no_camera_permission_while_the_cameras_flag_is_off(
    pool: PgPool,
) {
    let (config, gateways) = cameras_flag_off();
    let api = Running::start_with_gateways(pool, config, gateways).await;

    let permissions = served_permissions(&api).await;

    assert!(!permissions.is_empty());
    assert!(
        permissions
            .iter()
            .all(|permission| !monitoring::PERMISSIONS.contains(&permission.as_str())),
        "{permissions:?}"
    );
}

#[sqlx::test]
async fn the_permission_catalog_lists_the_camera_permissions_while_the_cameras_flag_is_on(
    pool: PgPool,
) {
    let (config, gateways) = cameras_on();
    let api = Running::start_with_gateways(pool, config, gateways).await;

    let permissions = served_permissions(&api).await;

    for permission in monitoring::PERMISSIONS {
        assert!(
            permissions.iter().any(|served| served == permission),
            "{permission}"
        );
    }
}

#[sqlx::test]
async fn a_member_cannot_be_given_a_camera_permission_while_the_cameras_flag_is_off(pool: PgPool) {
    let (config, gateways) = cameras_flag_off();
    let api = Running::start_with_gateways(pool, config, gateways).await;
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;

    let (status, _, body) = api
        .call(
            "POST",
            "/members",
            Some(&token),
            Some(&company),
            Some(json!({
                "contact": "ana@example.com",
                "role": "restricted",
                "permissions": ["camera:watch"]
            })),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
}

#[sqlx::test]
async fn the_camera_routes_serve_farms_and_grain_merchants_when_the_cameras_are_on(pool: PgPool) {
    let (config, gateways) = cameras_on();
    let api = Running::start_with_gateways(pool, config, gateways).await;
    let token = api.sign_up_and_log_in().await;
    let grain_merchant = api.company_of(&token).await;
    let farm = farm_of(&api, &token).await;

    for company in [&grain_merchant, &farm] {
        let (status, _, body) = api
            .call(
                "POST",
                "/cameras",
                Some(&token),
                Some(company),
                Some(json!({ "name": "Portaria" })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let (status, _, body) = api
            .call("GET", "/cameras", Some(&token), Some(company), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["data"].as_array().unwrap().len(), 1);
    }
    let (status, _, _) = api.call("GET", "/cameras", None, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn a_view_start_is_recorded_and_its_token_opens_the_camera_through_the_internal_route(
    pool: PgPool,
) {
    let (config, gateways) = cameras_on();
    let api = Running::start_with_gateways(pool.clone(), config, gateways).await;
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    let (_, _, registered) = api
        .call(
            "POST",
            "/cameras",
            Some(&token),
            Some(&company),
            Some(json!({ "name": "Portaria" })),
        )
        .await;
    let camera = registered["data"]["id"].as_str().unwrap().to_string();

    let (status, _, issued) = api
        .call(
            "POST",
            &format!("/cameras/{camera}/viewer-tokens"),
            Some(&token),
            Some(&company),
            Some(json!({ "action": "read" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{issued}");
    let viewer_token = issued["data"]["token"].as_str().unwrap().to_string();
    let records = request_records(&pool, crate::middleware::VIEW_START_ROUTE).await;
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["params"]["path"]["id"], camera);
    assert!(!records[0].to_string().contains(&viewer_token));

    let internal = build_internal(pool.clone(), &media_config()).unwrap();
    let (status, body) = ask(
        &internal,
        Some(&basic(AUTH_SECRET)),
        Body::from(
            json!({
                "action": "read",
                "protocol": "webrtc",
                "path": format!("cam/{camera}"),
                "token": viewer_token,
                "ip": "203.0.113.9"
            })
            .to_string(),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let answer: Value = serde_json::from_slice(&body).unwrap();
    assert!(answer["expireAt"].as_str().unwrap().ends_with('Z'));
    let records = request_records(&pool, monitoring::MEDIA_AUTH_PATH).await;
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["actor"], json!({ "kind": "anonymous" }));
    assert_eq!(records[0]["company_id"], Value::Null);
    assert_eq!(records[0]["ip"], Value::Null);
    assert_eq!(records[0]["status"], 200);
    for secret in [AUTH_SECRET, viewer_token.as_str(), "203.0.113.9"] {
        assert!(!records[0].to_string().contains(secret), "{secret}");
    }
}

#[sqlx::test]
async fn the_internal_route_answers_401_with_no_body_without_the_media_password(pool: PgPool) {
    monitoring::migrate(&pool).await.unwrap();
    let internal = build_internal(pool.clone(), &media_config()).unwrap();
    let body = || Body::from(json!({ "action": "publish", "protocol": "rtmp" }).to_string());

    for authorization in [
        None,
        Some(basic("wrong")),
        Some(format!(
            "Basic {}",
            STANDARD.encode(format!("remux:{AUTH_SECRET}"))
        )),
        Some(format!("Bearer {AUTH_SECRET}")),
    ] {
        let (status, answer) = ask(&internal, authorization.as_deref(), body()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{authorization:?}");
        assert!(answer.is_empty());
    }
    let records = request_records(&pool, monitoring::MEDIA_AUTH_PATH).await;
    assert_eq!(records.len(), 4);
    assert!(records.iter().all(|record| record["status"] == 401));
}

#[sqlx::test]
async fn the_internal_route_denies_by_default_with_an_empty_403(pool: PgPool) {
    monitoring::migrate(&pool).await.unwrap();
    let internal = build_internal(pool, &media_config()).unwrap();

    let (status, answer) = ask(
        &internal,
        Some(&basic(AUTH_SECRET)),
        Body::from(
            json!({
                "action": "publish",
                "protocol": "rtmp",
                "path": format!("in/{}", Uuid::now_v7()),
                "password": "x"
            })
            .to_string(),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(answer.is_empty());
}

#[sqlx::test]
async fn the_internal_route_refuses_a_body_over_16_kib(pool: PgPool) {
    monitoring::migrate(&pool).await.unwrap();
    let internal = build_internal(pool, &media_config()).unwrap();
    let body = |size: usize| {
        let empty = json!({ "action": "read", "userAgent": "" }).to_string();
        let padding = "a".repeat(size - empty.len());
        Body::from(json!({ "action": "read", "userAgent": padding }).to_string())
    };

    let (within, _) = ask(&internal, Some(&basic(AUTH_SECRET)), body(16 * 1024)).await;
    let (over, _) = ask(&internal, Some(&basic(AUTH_SECRET)), body(16 * 1024 + 1)).await;

    assert_eq!(within, StatusCode::FORBIDDEN);
    assert_eq!(over, StatusCode::BAD_REQUEST);
}

#[sqlx::test]
async fn the_public_api_never_mounts_the_internal_route(pool: PgPool) {
    let (config, gateways) = cameras_on();
    let api = Running::start_with_gateways(pool, config, gateways).await;

    let (status, _, _) = api
        .call(
            "POST",
            monitoring::MEDIA_AUTH_PATH,
            None,
            None,
            Some(json!({})),
        )
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[test]
fn the_spec_documents_the_view_start_route_and_not_the_internal_one() {
    let spec = serde_json::to_value(openapi::spec()).unwrap();

    assert!(spec["paths"][crate::middleware::VIEW_START_ROUTE]["post"].is_object());
    assert!(spec["paths"][monitoring::MEDIA_AUTH_PATH].is_null());
    assert_eq!(
        spec["paths"]["/cameras"]["get"]["parameters"][0]["$ref"],
        "#/components/parameters/XCompanyId"
    );
}

pub(super) fn internal_router_for_tests(pool: PgPool) -> Router {
    build_internal(pool, &media_config()).unwrap()
}

pub(super) fn basic_for_tests() -> String {
    basic(AUTH_SECRET)
}
