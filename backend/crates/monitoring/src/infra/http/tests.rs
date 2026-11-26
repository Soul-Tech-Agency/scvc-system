use std::collections::BTreeSet;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};
use shared_kernel::{Actor, Caller, CallerKind};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::gateways::fakes::media_server::FakeMediaServer;
use crate::application::usecases::fixtures::REMUX_SECRET;
use crate::application::usecases::viewer_token::{ViewerClaims, ViewerKey};
use crate::infra::database::testing::migrate;
use crate::infra::testing::{VIEWER_SECRET, settings};

const IP: &str = "198.51.100.20";

enum As {
    Owner(Uuid),
    Member(Uuid, &'static [&'static str]),
    Key(Uuid, &'static [&'static str]),
}

async fn call(
    router: &Router,
    who: As,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value, String) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
        .unwrap();
    let user_id = Uuid::now_v7();
    let granted = |values: &[&str]| -> BTreeSet<String> {
        values.iter().map(|value| value.to_string()).collect()
    };
    let (caller, actor) = match who {
        As::Owner(company_id) => (
            Caller::new(None, CallerKind::User(user_id)),
            Actor::user(None, user_id, company_id, true, BTreeSet::new()),
        ),
        As::Member(company_id, permissions) => (
            Caller::new(None, CallerKind::User(user_id)),
            Actor::user(None, user_id, company_id, false, granted(permissions)),
        ),
        As::Key(company_id, permissions) => (
            Caller::new(None, CallerKind::Integration(user_id)),
            Actor::integration(None, user_id, company_id, granted(permissions)),
        ),
    };
    request.extensions_mut().insert(caller);
    request.extensions_mut().insert(actor);
    send(router, request).await
}

async fn send(router: &Router, request: Request<Body>) -> (StatusCode, Value, String) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let cache = response
        .headers()
        .get("cache-control")
        .map(|value| value.to_str().unwrap().to_string())
        .unwrap_or_default();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, body, cache)
}

async fn api(pool: &PgPool) -> Router {
    migrate(pool).await;
    router(
        pool.clone(),
        settings(),
        std::sync::Arc::new(FakeMediaServer::default()),
    )
}

async fn registered(router: &Router, company_id: Uuid, name: &str) -> (Uuid, String) {
    let (status, body, _) = call(
        router,
        As::Owner(company_id),
        Method::POST,
        "/cameras",
        Some(json!({ "name": name })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let id = body["data"]["id"].as_str().unwrap().parse().unwrap();
    let url = body["publish"]["url"].as_str().unwrap();
    (id, url.rsplit_once("pass=").unwrap().1.to_string())
}

#[sqlx::test(migrations = false)]
async fn register_shows_both_urls_once_and_no_response_carries_the_hash_or_an_ip(pool: PgPool) {
    let router = api(&pool).await;
    let company_id = Uuid::now_v7();

    let (status, body, cache) = call(
        &router,
        As::Member(company_id, &["camera:create"]),
        Method::POST,
        "/cameras",
        Some(json!({ "name": "Portaria", "location": "Silo 2", "retention_days": 10 })),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(cache, "no-store");
    let id = body["data"]["id"].as_str().unwrap().to_string();
    let secret = body["publish"]["url"]
        .as_str()
        .unwrap()
        .rsplit_once("pass=")
        .unwrap()
        .1
        .to_string();
    assert_eq!(
        body["publish"]["path_form_url"],
        format!("rtmp://media.exemplo.com.br:1935/in/{id}/{secret}")
    );
    assert_eq!(
        body["data"]["status"],
        json!({ "state": "offline", "since": null, "codec": null })
    );
    assert_eq!(body["data"]["last_rejection"], Value::Null);
    assert_eq!(body["data"]["audio_detected"], false);
    assert_eq!(body["data"]["retention_days"], 10);
    let hash: String = sqlx::query_scalar("SELECT publish_secret_hash FROM monitoring.cameras")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!body.to_string().contains(&hash));
    assert!(!body["data"].to_string().contains(&secret));

    sqlx::query(
        "INSERT INTO monitoring.camera_stream_events (id, company_id, camera_id, kind, has_audio, codec, remote_ip, occurred_at)
         VALUES ($1, $2, $3::uuid, 'publish_started', true, 'H264', $4, now())",
    )
    .bind(Uuid::now_v7())
    .bind(company_id)
    .bind(&id)
    .bind(IP)
    .execute(&pool)
    .await
    .unwrap();
    for uri in ["/cameras".to_string(), format!("/cameras/{id}")] {
        let (status, body, _) = call(
            &router,
            As::Member(company_id, &["camera:read"]),
            Method::GET,
            &uri,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let text = body.to_string();
        for forbidden in [
            hash.as_str(),
            secret.as_str(),
            IP,
            "remote_ip",
            "publish_secret",
        ] {
            assert!(!text.contains(forbidden), "{uri}: {forbidden}");
        }
    }
    let (_, body, _) = call(
        &router,
        As::Owner(company_id),
        Method::GET,
        &format!("/cameras/{id}"),
        None,
    )
    .await;
    assert_eq!(body["data"]["status"]["state"], "online");
    assert_eq!(body["data"]["audio_detected"], true);
}

#[sqlx::test(migrations = false)]
async fn a_camera_of_another_company_is_not_found_on_every_route(pool: PgPool) {
    let router = api(&pool).await;
    let (id, _) = registered(&router, Uuid::now_v7(), "Portaria").await;
    let other = Uuid::now_v7();

    let (_, list, _) = call(&router, As::Owner(other), Method::GET, "/cameras", None).await;
    assert_eq!(list["meta"]["total"], 0);
    for (method, uri, body) in [
        (Method::GET, format!("/cameras/{id}"), None),
        (
            Method::PATCH,
            format!("/cameras/{id}"),
            Some(json!({ "name": "X" })),
        ),
        (Method::POST, format!("/cameras/{id}/rotate-key"), None),
        (Method::DELETE, format!("/cameras/{id}"), None),
        (
            Method::POST,
            format!("/cameras/{id}/viewer-tokens"),
            Some(json!({ "action": "read" })),
        ),
    ] {
        let (status, body, _) = call(&router, As::Owner(other), method.clone(), &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
        assert_eq!(body["error"]["code"], "not_found");
    }
}

#[sqlx::test(migrations = false)]
async fn an_integration_key_reaches_no_camera_route(pool: PgPool) {
    let router = api(&pool).await;
    let company_id = Uuid::now_v7();
    let (id, _) = registered(&router, company_id, "Portaria").await;
    const ALL: &[&str] = &[
        "camera:create",
        "camera:read",
        "camera:update",
        "camera:delete",
        "camera:watch",
    ];

    for (method, uri, body) in [
        (
            Method::POST,
            "/cameras".to_string(),
            Some(json!({ "name": "Silo" })),
        ),
        (Method::GET, "/cameras".to_string(), None),
        (Method::GET, format!("/cameras/{id}"), None),
        (
            Method::PATCH,
            format!("/cameras/{id}"),
            Some(json!({ "name": "X" })),
        ),
        (Method::POST, format!("/cameras/{id}/rotate-key"), None),
        (Method::DELETE, format!("/cameras/{id}"), None),
        (
            Method::POST,
            format!("/cameras/{id}/viewer-tokens"),
            Some(json!({ "action": "read" })),
        ),
    ] {
        let (status, _, _) = call(
            &router,
            As::Key(company_id, ALL),
            method.clone(),
            &uri,
            body,
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
}

#[sqlx::test(migrations = false)]
async fn viewer_tokens_validate_the_action(pool: PgPool) {
    let router = api(&pool).await;
    let company_id = Uuid::now_v7();
    let (id, _) = registered(&router, company_id, "Portaria").await;
    let uri = format!("/cameras/{id}/viewer-tokens");
    let watcher = || As::Member(company_id, &["camera:watch"]);

    for body in [
        json!({}),
        json!({ "action": 1 }),
        json!({ "action": "read", "start": "x" }),
    ] {
        let (status, _, _) = call(&router, watcher(), Method::POST, &uri, Some(body.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    for action in ["playback", "anything"] {
        let (status, body, _) = call(
            &router,
            watcher(),
            Method::POST,
            &uri,
            Some(json!({ "action": action })),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            body["error"],
            json!({ "code": "invalid", "field": "action", "message": "Ação inválida." })
        );
    }
    let (status, body, cache) = call(
        &router,
        watcher(),
        Method::POST,
        &uri,
        Some(json!({ "action": "read" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache, "no-store");
    assert_eq!(body["data"]["session_seconds"], 900);
    assert_eq!(
        body["data"]["whep_url"],
        format!("https://media.exemplo.com.br/cam/{id}/whep")
    );
    assert_eq!(
        body["data"]["hls_url"],
        format!("https://media.exemplo.com.br/cam/{id}/index.m3u8")
    );
    assert!(body["data"]["token"].as_str().unwrap().starts_with("v1."));
}

#[sqlx::test(migrations = false)]
async fn bodies_refuse_unknown_fields(pool: PgPool) {
    let router = api(&pool).await;
    let company_id = Uuid::now_v7();
    let (id, _) = registered(&router, company_id, "Portaria").await;

    let (status, _, _) = call(
        &router,
        As::Owner(company_id),
        Method::POST,
        "/cameras",
        Some(json!({ "name": "A", "codec": "H264" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = call(
        &router,
        As::Owner(company_id),
        Method::PATCH,
        &format!("/cameras/{id}"),
        Some(json!({ "codec": "H264" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn a_name_in_use_is_409_camera_name_in_use(pool: PgPool) {
    let router = api(&pool).await;
    let company_id = Uuid::now_v7();
    registered(&router, company_id, "Portaria").await;

    let (status, body, _) = call(
        &router,
        As::Owner(company_id),
        Method::POST,
        "/cameras",
        Some(json!({ "name": "Portaria" })),
    )
    .await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "camera_name_in_use");
    assert_eq!(
        body["error"]["message"],
        "Já existe uma câmera com este nome nesta companhia."
    );
}

async fn internal(pool: &PgPool, body: Value) -> (StatusCode, Value, String) {
    let router = internal_router(pool.clone(), settings());
    let mut request = Request::builder()
        .method(Method::POST)
        .uri(MEDIA_AUTH_PATH)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    request
        .extensions_mut()
        .insert(Caller::new(Some(Uuid::now_v7()), CallerKind::Anonymous));
    send(&router, request).await
}

#[sqlx::test(migrations = false)]
async fn the_internal_route_answers_read_with_a_go_rfc3339_expiry_15_minutes_later(pool: PgPool) {
    let router = api(&pool).await;
    let company_id = Uuid::now_v7();
    let (id, secret) = registered(&router, company_id, "Portaria").await;
    let token = ViewerKey::new(VIEWER_SECRET.as_bytes())
        .unwrap()
        .sign(&ViewerClaims::read(
            id,
            company_id,
            Uuid::now_v7(),
            shared_kernel::now(),
        ));
    let before = shared_kernel::now();

    let (status, body, _) = internal(&pool, json!({
        "user": "", "password": "", "token": token, "ip": "203.0.113.7", "action": "read",
        "path": format!("cam/{id}"), "protocol": "webrtc", "id": "", "query": "", "userAgent": "Mozilla/5.0", "extra": 1
    })).await;

    assert_eq!(status, StatusCode::OK);
    let expire_at = body["expireAt"].as_str().unwrap();
    assert_eq!(expire_at.len(), 20);
    assert!(expire_at.ends_with('Z'));
    assert!(!expire_at.contains('.'));
    let parsed: DateTime<Utc> = expire_at.parse().unwrap();
    let delta = parsed - before;
    assert!(
        delta >= TimeDelta::seconds(899) && delta <= TimeDelta::seconds(901),
        "{delta}"
    );

    let (status, body, _) = internal(&pool, json!({
        "user": "scvc", "password": secret, "ip": IP, "action": "publish",
        "path": format!("in/{id}"), "protocol": "rtmp", "query": format!("user=scvc&pass={secret}")
    })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({}));
}

#[sqlx::test(migrations = false)]
async fn the_internal_route_denies_with_empty_bodies(pool: PgPool) {
    let router = api(&pool).await;
    let (id, _) = registered(&router, Uuid::now_v7(), "Portaria").await;

    let (status, body, _) = internal(
        &pool,
        json!({ "action": "read", "path": format!("cam/{id}"), "protocol": "webrtc" }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, Value::Null);

    let (status, body, _) = internal(&pool, json!({ "action": "read", "path": format!("in/{id}"), "protocol": "rtsp", "ip": "127.0.0.1" })).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, Value::Null);

    let (status, _, _) = internal(
        &pool,
        json!({
            "user": "remux", "password": REMUX_SECRET, "ip": "127.0.0.1", "action": "read",
            "path": format!("in/{id}"), "protocol": "rtsp"
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, _) = internal(&pool, json!({ "action": "api" })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[test]
fn the_public_router_has_no_internal_route_nor_spec_entry() {
    let spec = ApiDoc::openapi();
    assert!(
        !spec
            .paths
            .paths
            .keys()
            .any(|path| path.starts_with("/internal"))
    );
    let ids: Vec<String> = spec
        .paths
        .paths
        .values()
        .flat_map(|item| {
            [&item.get, &item.post, &item.patch, &item.delete]
                .into_iter()
                .flatten()
                .filter_map(|operation| operation.operation_id.clone())
                .collect::<Vec<_>>()
        })
        .collect();
    for id in [
        "monitoring_camera_register",
        "monitoring_camera_list",
        "monitoring_camera_get",
        "monitoring_camera_update",
        "monitoring_camera_rotate_key",
        "monitoring_camera_remove",
        "monitoring_camera_issue_viewer_token",
    ] {
        assert!(ids.iter().any(|value| value == id), "{id}");
    }
}

#[test]
fn debug_of_the_auth_body_hides_its_secrets() {
    let body: internal::MediaAuthBody = serde_json::from_value(json!({
        "password": "p4ssw0rd-value", "token": "v1.token-value.sig", "path": "in/x/secret-path-value", "query": "pass=query-value", "ip": "198.51.100.20"
    }))
    .unwrap();
    let debug = format!("{body:?}");
    for secret in [
        "p4ssw0rd-value",
        "token-value",
        "secret-path-value",
        "query-value",
        "198.51.100.20",
    ] {
        assert!(!debug.contains(secret), "{secret}");
    }
}

#[sqlx::test(migrations = false)]
async fn rotating_over_http_cuts_the_old_secret_records_the_rejection_and_leaks_nothing(
    pool: PgPool,
) {
    migrate(&pool).await;
    let media = std::sync::Arc::new(FakeMediaServer::default());
    let router = router(pool.clone(), settings(), media.clone());
    let company_id = Uuid::now_v7();
    let (id, old_secret) = registered(&router, company_id, "Portaria").await;

    let (status, body, cache) = call(
        &router,
        As::Member(company_id, &["camera:update"]),
        Method::POST,
        &format!("/cameras/{id}/rotate-key"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache, "no-store");
    let new_secret = body["publish"]["url"]
        .as_str()
        .unwrap()
        .rsplit_once("pass=")
        .unwrap()
        .1
        .to_string();
    assert_ne!(new_secret, old_secret);
    assert_eq!(media.kicked(), vec![id]);

    let publish = |secret: &str| {
        json!({
            "user": "scvc", "password": secret, "ip": IP, "action": "publish",
            "path": format!("in/{id}"), "protocol": "rtmp", "query": format!("user=scvc&pass={secret}")
        })
    };
    let (status, _, _) = internal(&pool, publish(&old_secret)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = internal(&pool, publish(&old_secret)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body, _) = internal(&pool, publish(&new_secret)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({}));

    let rows: Vec<(String, Option<String>, Uuid)> = sqlx::query_as(
        "SELECT reason, remote_ip, company_id FROM monitoring.camera_stream_events
         WHERE kind = 'publish_rejected'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![(
            "invalid_credential".to_string(),
            Some(IP.to_string()),
            company_id
        )]
    );

    let (_, body, _) = call(
        &router,
        As::Member(company_id, &["camera:read"]),
        Method::GET,
        &format!("/cameras/{id}"),
        None,
    )
    .await;
    assert_eq!(
        body["data"]["last_rejection"]["reason"],
        "invalid_credential"
    );

    let hashes: Vec<String> =
        sqlx::query_scalar("SELECT publish_secret_hash FROM monitoring.cameras")
            .fetch_all(&pool)
            .await
            .unwrap();
    let payloads: Vec<String> = sqlx::query_scalar("SELECT payload::text FROM outbox.events")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(!payloads.is_empty());
    for payload in &payloads {
        for leaked in [
            old_secret.as_str(),
            new_secret.as_str(),
            hashes[0].as_str(),
            IP,
        ] {
            assert!(!payload.contains(leaked), "{leaked}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_viewer_token_over_http_opens_the_internal_route_only_for_its_camera(pool: PgPool) {
    let router = api(&pool).await;
    let company_id = Uuid::now_v7();
    let (id, _) = registered(&router, company_id, "Portaria").await;
    let (other_id, _) = registered(&router, Uuid::now_v7(), "Silo").await;

    let (status, body, cache) = call(
        &router,
        As::Member(company_id, &["camera:watch"]),
        Method::POST,
        &format!("/cameras/{id}/viewer-tokens"),
        Some(json!({ "action": "read" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(cache, "no-store");
    let token = body["data"]["token"].as_str().unwrap().to_string();

    let read = |camera: Uuid| {
        json!({
            "token": token, "ip": "203.0.113.7", "action": "read",
            "path": format!("cam/{camera}"), "protocol": "hls"
        })
    };
    let (status, _, _) = internal(&pool, read(id)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = internal(&pool, read(other_id)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    sqlx::query("UPDATE monitoring.cameras SET deleted_at = now() WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let (status, _, _) = internal(&pool, read(id)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
