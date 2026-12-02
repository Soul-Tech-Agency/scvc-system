#![allow(clippy::unwrap_used)]

use super::cameras_wiring::{cameras_on, internal_router_for_tests};
use super::qa_78_s1a::{Person, add_member, company, person};
use super::*;

struct Cameras {
    api: Running,
    owner: Person,
    company: String,
    camera: String,
}

async fn world(pool: PgPool) -> Cameras {
    let (config, gateways) = cameras_on();
    let api = Running::start_with_gateways(pool, config, gateways).await;
    let owner = person(
        &api,
        "Dora",
        "dora@example.com",
        "(14) 95555-5555",
        "390.533.447-05",
    )
    .await;
    let company = company(&api, &owner, "Cerealista Boa Safra", "11.222.333/0001-81").await;
    let (status, _, body) = api
        .call(
            "POST",
            "/cameras",
            Some(&owner.token),
            Some(&company),
            Some(json!({ "name": "Portaria" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let camera = body["data"]["id"].as_str().unwrap().to_string();
    Cameras {
        api,
        owner,
        company,
        camera,
    }
}

async fn member(world: &Cameras, email: &str, permissions: &[&str]) -> Person {
    let ana = person(
        &world.api,
        "Ana",
        email,
        "(14) 99999-9999",
        "529.982.247-25",
    )
    .await;
    let (status, body) = add_member(
        &world.api,
        &world.owner,
        &world.company,
        email,
        "restricted",
        permissions,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    ana
}

async fn status_of(world: &Cameras, who: &Person, method: &str, path: &str) -> (StatusCode, Value) {
    let body = if path.ends_with("/viewer-tokens") {
        Some(json!({ "action": "read" }))
    } else if method == "POST" && path == "/cameras" || method == "PATCH" {
        Some(json!({ "name": "Nova" }))
    } else {
        None
    };
    let (status, _, body) = world
        .api
        .call(method, path, Some(&who.token), Some(&world.company), body)
        .await;
    (status, body)
}

#[sqlx::test]
async fn a_member_with_only_camera_read_lists_and_reads_but_cannot_write_or_watch(pool: PgPool) {
    let world = world(pool).await;
    let ana = member(&world, "ana@example.com", &["camera:read"]).await;
    let one = format!("/cameras/{}", world.camera);

    assert_eq!(
        status_of(&world, &ana, "GET", "/cameras").await.0,
        StatusCode::OK
    );
    assert_eq!(status_of(&world, &ana, "GET", &one).await.0, StatusCode::OK);
    for (method, path) in [
        ("POST", "/cameras".to_string()),
        ("PATCH", one.clone()),
        ("DELETE", one.clone()),
        ("POST", format!("{one}/rotate-key")),
        ("POST", format!("{one}/viewer-tokens")),
    ] {
        let (status, body) = status_of(&world, &ana, method, &path).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {body}");
        assert_eq!(body["error"]["code"], "forbidden");
    }
}

#[sqlx::test]
async fn a_member_with_only_camera_watch_gets_a_viewer_token_and_lists_through_the_implied_read(
    pool: PgPool,
) {
    let world = world(pool).await;
    let ana = member(&world, "ana@example.com", &["camera:watch"]).await;

    let (status, body) = status_of(
        &world,
        &ana,
        "POST",
        &format!("/cameras/{}/viewer-tokens", world.camera),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["data"]["token"].as_str().unwrap().starts_with("v1."));
    let (status, body) = status_of(&world, &ana, "GET", "/cameras").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = status_of(
        &world,
        &ana,
        "DELETE",
        &format!("/cameras/{}", world.camera),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"]["code"], "forbidden");
}

#[sqlx::test]
async fn a_member_without_any_camera_permission_is_forbidden_everywhere(pool: PgPool) {
    let world = world(pool).await;
    let ana = member(&world, "ana@example.com", &["partner:read"]).await;
    let one = format!("/cameras/{}", world.camera);

    for (method, path) in [
        ("GET", "/cameras".to_string()),
        ("GET", one.clone()),
        ("POST", format!("{one}/viewer-tokens")),
    ] {
        let (status, _) = status_of(&world, &ana, method, &path).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
    }
}

#[sqlx::test]
async fn an_integration_key_never_carries_a_camera_permission_nor_reaches_the_routes(pool: PgPool) {
    let world = world(pool).await;

    for permission in ["camera:read", "camera:watch", "camera:create"] {
        let (status, _, body) = world
            .api
            .call(
                "POST",
                "/integration-keys",
                Some(&world.owner.token),
                Some(&world.company),
                Some(json!({ "name": "ERP", "permissions": ["partner:read", permission] })),
            )
            .await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{permission} {body}"
        );
        assert_eq!(body["error"]["field"], "permissions");
    }
    let (status, _, created) = world
        .api
        .call(
            "POST",
            "/integration-keys",
            Some(&world.owner.token),
            Some(&world.company),
            Some(json!({ "name": "ERP", "permissions": ["partner:read"] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let key = format!("Bearer {}", created["key"].as_str().unwrap());
    for (method, path) in [
        ("GET", "/cameras".to_string()),
        ("POST", format!("/cameras/{}/viewer-tokens", world.camera)),
    ] {
        let (status, _, body) = world
            .api
            .call(
                method,
                &path,
                Some(&key),
                Some(&world.company),
                Some(json!({ "action": "read" })),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {body}");
    }
}

#[sqlx::test]
async fn a_camera_of_another_company_is_not_found_and_gets_no_token(pool: PgPool) {
    let world = world(pool).await;
    let outsider = person(
        &world.api,
        "Rui",
        "rui@example.com",
        "(14) 98888-8888",
        "111.444.777-35",
    )
    .await;
    let other = company(
        &world.api,
        &outsider,
        "Outra Cerealista",
        "11.444.777/0001-61",
    )
    .await;
    let one = format!("/cameras/{}", world.camera);

    for (method, path) in [
        ("GET", one.clone()),
        ("PATCH", one.clone()),
        ("DELETE", one.clone()),
        ("POST", format!("{one}/rotate-key")),
        ("POST", format!("{one}/viewer-tokens")),
    ] {
        let (status, _, body) = world
            .api
            .call(
                method,
                &path,
                Some(&outsider.token),
                Some(&other),
                Some(if path.ends_with("/viewer-tokens") {
                    json!({ "action": "read" })
                } else {
                    json!({ "name": "x" })
                }),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path} {body}");
    }
    let (status, _, listed) = world
        .api
        .call("GET", "/cameras", Some(&outsider.token), Some(&other), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(listed["data"].as_array().unwrap().is_empty());
    let (status, _, _) = world
        .api
        .call(
            "GET",
            "/cameras",
            Some(&outsider.token),
            Some(&world.company),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn the_internal_router_serves_no_camera_route(pool: PgPool) {
    let world = world(pool.clone()).await;
    let internal = internal_router_for_tests(pool);

    for path in ["/cameras".to_string(), format!("/cameras/{}", world.camera)] {
        let response = internal
            .clone()
            .oneshot(
                Request::get(path)
                    .header("authorization", super::cameras_wiring::basic_for_tests())
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}

#[sqlx::test]
async fn the_view_start_record_names_the_user_and_the_company_and_never_the_token(pool: PgPool) {
    let world = world(pool.clone()).await;

    let (status, _, issued) = world
        .api
        .call(
            "POST",
            &format!("/cameras/{}/viewer-tokens", world.camera),
            Some(&world.owner.token),
            Some(&world.company),
            Some(json!({ "action": "read" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{issued}");

    let records: Vec<Value> = sqlx::query_scalar(
        "SELECT payload->'payload' FROM outbox.events
         WHERE event_type = 'RequestHandled' AND payload->'payload'->>'route' = $1",
    )
    .bind("/cameras/{id}/viewer-tokens")
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["actor"]["kind"], "user");
    assert_eq!(records[0]["actor"]["id"], world.owner.id.to_string());
    assert_eq!(records[0]["company_id"], world.company);
    assert_eq!(records[0]["status"], 200);
    assert!(
        !records[0]
            .to_string()
            .contains(issued["data"]["token"].as_str().unwrap())
    );
}
