//! Independent QA (Gabarito) of ADR 0021 Erratum 2 / E4: sector caretakers (0..3), the legacy
//! `caretaker_ids`, other-company references and the finding default (active caretakers only).
#![allow(clippy::unwrap_used)]

use super::*;

fn refs(sector: &Value) -> Vec<(String, String)> {
    sector["caretakers"]
        .as_array()
        .unwrap()
        .iter()
        .map(person_ref)
        .collect()
}

async fn rows(pool: &PgPool, sector: &Value) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM tasks.sector_caretakers WHERE sector_id = $1")
        .bind(sector["id"].as_str().unwrap().parse::<Uuid>().unwrap())
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn qa_zero_one_two_and_three_caretakers_are_stored_in_order_and_replaced_whole(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Barracão").await;
    let (p1, p2) = (api.hire("Peão 1", None), api.hire("Peão 2", None));

    let (s, zero) = api
        .sector_with(&area, "Zero", json!({ "caretakers": [] }))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{zero}");
    assert!(refs(&zero["data"]).is_empty());
    assert_eq!(rows(&pool, &zero["data"]).await, 0);

    let (s, none_sent) = api.sector_with(&area, "Omitido", json!({})).await;
    assert_eq!(s, StatusCode::CREATED, "{none_sent}");
    assert!(refs(&none_sent["data"]).is_empty());

    let three = json!({ "caretakers": [
        { "kind": "employee", "id": p2 },
        { "kind": "member", "id": api.joao },
        { "kind": "employee", "id": p1 }
    ] });
    let (s, made) = api.sector_with(&area, "Três", three).await;
    assert_eq!(s, StatusCode::CREATED, "{made}");
    let expected = vec![employee(p2), member(api.joao), employee(p1)];
    assert_eq!(refs(&made["data"]), expected, "stored order, as sent");
    assert_eq!(
        api.stored_caretakers(&made["data"])
            .await
            .iter()
            .map(person_ref)
            .collect::<Vec<_>>(),
        expected
    );
    assert_eq!(rows(&pool, &made["data"]).await, 3);
    let (_, listed) = api.owner(Method::GET, "/sectors", None).await;
    let listed_refs = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == made["data"]["id"])
        .map(refs)
        .unwrap();
    assert_eq!(listed_refs, expected, "the list reads the same");

    // PATCH replaces the whole list: two people, other order
    let (s, patched) = api
        .patch_sector(
            &made["data"],
            json!({ "caretakers": [
        { "kind": "member", "id": api.joao }, { "kind": "employee", "id": p1 }
    ] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{patched}");
    assert_eq!(refs(&patched["data"]), vec![member(api.joao), employee(p1)]);
    assert_eq!(rows(&pool, &made["data"]).await, 2);

    // an empty list clears; omitting the field keeps
    let (s, kept) = api
        .patch_sector(&made["data"], json!({ "frequency_days": 9 }))
        .await;
    assert_eq!(s, StatusCode::OK, "{kept}");
    assert_eq!(refs(&kept["data"]).len(), 2, "omitted = untouched");
    let (s, cleared) = api
        .patch_sector(&made["data"], json!({ "caretakers": [] }))
        .await;
    assert_eq!(s, StatusCode::OK, "{cleared}");
    assert!(refs(&cleared["data"]).is_empty());
    assert_eq!(rows(&pool, &made["data"]).await, 0);
}

#[sqlx::test(migrations = false)]
async fn qa_a_repeated_person_is_stored_once_keeping_the_first_position(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Barracão").await;
    let p = api.hire("Peão", None);
    let (s, made) = api
        .sector_with(
            &area,
            "Rep",
            json!({ "caretakers": [
        { "kind": "employee", "id": p },
        { "kind": "member", "id": api.joao },
        { "kind": "employee", "id": p },
        { "kind": "member", "id": api.joao }
    ] }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{made}");
    assert_eq!(refs(&made["data"]), vec![employee(p), member(api.joao)]);
    assert_eq!(rows(&pool, &made["data"]).await, 2);
}

#[sqlx::test(migrations = false)]
async fn qa_the_legacy_caretaker_ids_still_work_on_create_and_update(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Barracão").await;
    let (s, made) = api
        .sector_with(
            &area,
            "Legado",
            json!({ "caretaker_ids": [api.joao, api.pedro] }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{made}");
    assert_eq!(
        refs(&made["data"]),
        vec![member(api.joao), member(api.pedro)]
    );
    let (s, patched) = api
        .patch_sector(&made["data"], json!({ "caretaker_ids": [api.pedro] }))
        .await;
    assert_eq!(s, StatusCode::OK, "{patched}");
    assert_eq!(refs(&patched["data"]), vec![member(api.pedro)]);
    let (s, cleared) = api
        .patch_sector(&made["data"], json!({ "caretaker_ids": [] }))
        .await;
    assert_eq!(s, StatusCode::OK, "{cleared}");
    assert!(refs(&cleared["data"]).is_empty());
    // a member of another company is still refused through the legacy field
    let stranger = Uuid::now_v7();
    let (s, refused) = api
        .sector_with(&area, "Fora", json!({ "caretaker_ids": [stranger] }))
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    let (_, all) = api.owner(Method::GET, "/sectors", None).await;
    assert_eq!(
        all["data"].as_array().unwrap().len(),
        1,
        "the refused one was not created"
    );
}

#[sqlx::test(migrations = false)]
async fn qa_a_foreign_reference_in_a_replacement_refuses_the_whole_update_and_keeps_the_old_list(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let area = api.area("Barracão").await;
    let mine = api.hire("Peão", None);
    let (_, sector) = api
        .sector_with(
            &area,
            "Oficina",
            json!({ "caretakers": [
        { "kind": "employee", "id": mine }, { "kind": "member", "id": api.joao }
    ] }),
        )
        .await;
    let foreign_partner = Uuid::now_v7();
    api.employees
        .hire(Uuid::now_v7(), foreign_partner, "De Fora", day(-30), None);
    let foreign_member = Uuid::now_v7();
    let before = refs(&sector["data"]);

    for foreign in [
        json!({ "kind": "employee", "id": foreign_partner }),
        json!({ "kind": "member", "id": foreign_member }),
        json!({ "kind": "employee", "id": Uuid::now_v7() }),
    ] {
        let (s, body) = api
            .patch_sector(
                &sector["data"],
                json!({ "caretakers": [
            { "kind": "member", "id": api.pedro }, foreign
        ] }),
            )
            .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["field"], "caretakers");
        assert_eq!(
            api.stored_caretakers(&sector["data"])
                .await
                .iter()
                .map(person_ref)
                .collect::<Vec<_>>(),
            before,
            "old list intact"
        );
        assert_eq!(rows(&pool, &sector["data"]).await, 2);
    }
    let foreign_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks.sector_caretakers WHERE partner_id = $1 OR user_id = $2",
    )
    .bind(foreign_partner)
    .bind(foreign_member)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(foreign_rows, 0);
}

#[sqlx::test(migrations = false)]
async fn qa_another_company_cannot_read_the_sectors_caretakers(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Barracão").await;
    let p = api.hire("Peão", None);
    let (_, sector) = api
        .sector_with(
            &area,
            "Oficina",
            json!({ "caretakers": [{ "kind": "employee", "id": p }] }),
        )
        .await;
    let uri = format!("/sectors/{}", sector["data"]["id"].as_str().unwrap());
    let (s, _) = api.call(As::Stranger, Method::GET, &uri, None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (_, list) = api.call(As::Stranger, Method::GET, "/sectors", None).await;
    assert!(list["data"].as_array().unwrap().is_empty());
}

#[sqlx::test(migrations = false)]
async fn qa_the_findings_default_keeps_only_active_caretakers_and_explicit_ones_win(pool: PgPool) {
    let api = Api::new(&pool).await;
    let area = api.area("Silos").await;
    let left = Uuid::now_v7();
    api.members.add(api.company_id, left, "Saiu");
    let gone = api.hire("Desligado", None);
    let active = api.hire("Ativo", None);
    let (_, silo) = api
        .sector_with(
            &area,
            "Silo",
            json!({ "caretakers": [
        { "kind": "member", "id": left },
        { "kind": "employee", "id": gone },
        { "kind": "employee", "id": active }
    ] }),
        )
        .await;
    api.members.leave(api.company_id, left);
    api.employees.terminate(api.company_id, gone, day(-1));

    let observation = api
        .observe(&silo["data"], "severe", Some(json!({ "title": "Fixar" })))
        .await;
    let got: Vec<_> = observation["opened_task"]["responsibles"]
        .as_array()
        .unwrap()
        .iter()
        .map(person_ref)
        .collect();
    assert_eq!(
        got,
        vec![employee(active)],
        "member who left and terminated employee are dropped"
    );
    assert!(
        observation["opened_task"]["responsibles"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["status"] == "active")
    );

    // explicit responsibles are used as sent, the caretakers do not leak in
    let explicit = api.observe(&silo["data"], "severe", Some(json!({ "title": "Outro", "responsibles": [{ "kind": "member", "id": api.pedro }] }))).await;
    let got: Vec<_> = explicit["opened_task"]["responsibles"]
        .as_array()
        .unwrap()
        .iter()
        .map(person_ref)
        .collect();
    assert_eq!(got, vec![member(api.pedro)]);

    // a sector with 0 caretakers and no responsibles sent: 422 on action.responsibles, nothing opened
    let (_, empty) = api.sector_with(&area, "Vazio", json!({})).await;
    let (s, refused) = api.owner(Method::POST, "/observations", Some(json!({
        "sector_id": empty["data"]["id"], "text": "x", "situation": "severe", "action": { "title": "Fixar" }
    }))).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["field"], "action.responsibles");
    let (_, tasks) = api.owner(Method::GET, "/tasks", None).await;
    assert_eq!(
        tasks["data"].as_array().unwrap().len(),
        2,
        "only the two accepted findings opened a task"
    );

    // no action requested: the caretakers are irrelevant and nothing is refused
    let plain = api.observe(&empty["data"], "minor", None).await;
    assert!(plain["opened_task"].is_null());
}
