use super::*;

fn register_body() -> Value {
    json!({
        "title": "Tratar as galinhas",
        "area_id": Uuid::now_v7(),
        "responsibles": [{ "kind": "member", "id": Uuid::now_v7() }],
        "recurrence": { "kind": "weekly", "weekdays": [1, 4] },
        "items": [{ "text": "Ração" }]
    })
}

#[sqlx::test(migrations = false)]
async fn each_route_of_the_routines_asks_for_its_permission(pool: PgPool) {
    let api = Api::new(&pool).await;
    let routine = format!("/routines/{}", Uuid::now_v7());
    let run = format!("/routine-runs/{}", Uuid::now_v7());
    let conclude = format!("{run}/conclude");
    let observation =
        json!({ "routine_run_id": Uuid::now_v7(), "text": "Limpo", "situation": "done" });

    for (method, uri, body, permission) in [
        (
            Method::POST,
            "/routines",
            Some(register_body()),
            &["routine:create"],
        ),
        (Method::GET, "/routines", None, &["routine:read"]),
        (Method::GET, routine.as_str(), None, &["routine:read"]),
        (
            Method::PATCH,
            routine.as_str(),
            Some(json!({ "title": "Tratar" })),
            &["routine:update"],
        ),
        (Method::DELETE, routine.as_str(), None, &["routine:delete"]),
        (Method::GET, "/routine-runs", None, &["routine:read"]),
        (Method::GET, run.as_str(), None, &["routine:read"]),
        (
            Method::POST,
            conclude.as_str(),
            Some(json!({ "checked_item_ids": [] })),
            &["routine:update"],
        ),
        (
            Method::POST,
            "/observations",
            Some(observation),
            &["observation:create"],
        ),
    ] {
        let (without, _) = api
            .call(
                As::Member(api.joao, &["task:read"]),
                method.clone(),
                uri,
                body.clone(),
            )
            .await;
        let (with, answer) = api
            .call(As::Member(api.joao, permission), method.clone(), uri, body)
            .await;

        assert_eq!(without, StatusCode::FORBIDDEN, "{method} {uri}");
        assert!(
            with != StatusCode::FORBIDDEN
                && !with.is_server_error()
                && with != StatusCode::BAD_REQUEST,
            "{method} {uri}: {with} {answer}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn only_a_logged_in_member_has_runs_of_today_and_concludes_one(pool: PgPool) {
    let api = Api::new(&pool).await;
    let conclude = format!("/routine-runs/{}/conclude", Uuid::now_v7());
    let key = As::Key(&["routine:read", "routine:update"]);

    let (mine, answer) = api
        .call(
            As::Member(api.joao, &[]),
            Method::GET,
            "/routine-runs/mine",
            None,
        )
        .await;
    let (key_mine, _) = api.call(key, Method::GET, "/routine-runs/mine", None).await;
    let (key_concludes, _) = api
        .call(
            key,
            Method::POST,
            &conclude,
            Some(json!({ "checked_item_ids": [] })),
        )
        .await;

    assert_eq!((mine, &answer["data"]), (StatusCode::OK, &json!([])));
    assert_eq!(key_mine, StatusCode::FORBIDDEN);
    assert_eq!(key_concludes, StatusCode::FORBIDDEN);
}
