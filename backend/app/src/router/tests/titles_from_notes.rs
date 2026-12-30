//! "Criar conta a pagar a partir das duplicatas" through the real router, the real fiscal and
//! party reads and a real database (ADR 0018 Decision 9). The defect this guards:
//! `finance::fiscal_note_titles_router` was never merged, so both routes answered 404.
#![allow(clippy::unwrap_used)]

use super::fix_invoice_detail_matching::{World, access_key, note_xml_of};
use super::qa_78_s1a::{Person, person};
use super::*;

const CREATE: &str = "/titles/from-fiscal-note";
const ANA: [&str; 4] = [
    "Ana",
    "ana@example.com",
    "(14) 99999-9999",
    "529.982.247-25",
];
const BIA: [&str; 4] = [
    "Bia",
    "bia@example.com",
    "(14) 97777-7777",
    "111.444.777-35",
];

fn draft_of(note: &str) -> String {
    format!("/fiscal-notes/{note}/title-draft")
}

/// Imports the supplier's note of R$ 10.000,00, in two duplicatas of R$ 5.000,00.
async fn import(world: &World) -> String {
    let key = access_key(81);
    let xml = note_xml_of(
        &key,
        "10000.00",
        "<cobr><dup><nDup>001</nDup><dVenc>2026-11-15</dVenc><vDup>5000.00</vDup></dup><dup><nDup>002</nDup><dVenc>2026-12-15</dVenc><vDup>5000.00</vDup></dup></cobr>",
    );
    world.import(&key, &xml).await
}

async fn start(pool: PgPool) -> (World, String) {
    let world = World::start(pool).await;
    world.supplier().await;
    let note = import(&world).await;
    (world, note)
}

/// What the screen sends once the owner has seen the preview.
async fn confirmation(world: &World, note: &str) -> Value {
    let (status, draft) = world.call("GET", &draft_of(note), None).await;
    assert_eq!(status, StatusCode::OK, "{draft}");
    let category = qa_category(&world.api, &world.token, &world.company, "Energia").await;
    json!({
        "invoice_id": note,
        "category_id": category,
        "draft_sha256": draft["data"]["draft_sha256"]
    })
}

/// A restricted member of the company with exactly these permissions.
async fn member(world: &World, who: [&str; 4], permissions: &[&str]) -> Person {
    let [name, email, phone, document] = who;
    let member = person(&world.api, name, email, phone, document).await;
    let (status, body) = world
        .call(
            "POST",
            "/members",
            Some(json!({ "contact": email, "role": "restricted", "permissions": permissions })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    member
}

/// Both routes refuse this credential with 403 `forbidden`.
async fn refused_on_both_routes(
    world: &World,
    credential: &str,
    company: Option<&str>,
    note: &str,
    confirmation: &Value,
) {
    for (method, path, body) in [
        ("GET", draft_of(note), None),
        ("POST", CREATE.to_string(), Some(confirmation.clone())),
    ] {
        let (status, _, answer) = world
            .api
            .call(method, &path, Some(credential), company, body)
            .await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {answer}");
        assert_eq!(answer["error"]["code"], "forbidden", "{method} {path}");
    }
}

#[sqlx::test]
async fn both_routes_answer_401_to_an_anonymous_request_never_404(pool: PgPool) {
    let api = Running::start(pool).await;

    for (method, path) in [
        ("GET", draft_of("0192f1c2-7a3b-7c4d-8e5f-60718293a4b5")),
        ("POST", CREATE.to_string()),
    ] {
        let (status, _, body) = api.call(method, &path, None, None, None).await;

        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
        assert_eq!(body["error"]["code"], "unauthenticated", "{method} {path}");
    }
}

#[sqlx::test]
async fn the_preview_shows_the_account_the_duplicatas_would_make(pool: PgPool) {
    let (world, note) = start(pool).await;

    let (status, draft) = world.call("GET", &draft_of(&note), None).await;

    assert_eq!(status, StatusCode::OK, "{draft}");
    let draft = &draft["data"];
    assert_eq!(draft["invoice_id"], note.as_str());
    assert_eq!(draft["kind"], "payable");
    assert_eq!(draft["partner"]["name"], "Agropecuária São João");
    assert_eq!(draft["partner_missing"], false);
    assert_eq!(
        draft["installments"],
        json!([
            { "number": 1, "due_on": "2026-11-15", "amount": 500_000 },
            { "number": 2, "due_on": "2026-12-15", "amount": 500_000 }
        ])
    );
    assert_eq!(draft["total"], 1_000_000);
    assert_eq!(draft["note_total"], 1_000_000);
    assert_eq!(draft["description"], "NF-e 81 – Agropecuária São João");
    assert_eq!(draft["note_mark"], "signature_not_verified");
    assert_eq!(draft["warnings"]["total_differs"], false);
    assert!(draft["existing_title"].is_null(), "{draft}");
}

#[sqlx::test]
async fn confirming_twice_keeps_one_account_and_the_notes_page_shows_it(pool: PgPool) {
    let (world, note) = start(pool).await;
    let confirmation = confirmation(&world, &note).await;

    let (first, created) = world.call("POST", CREATE, Some(confirmation.clone())).await;
    let (second, repeated) = world.call("POST", CREATE, Some(confirmation)).await;
    let (_, titles) = world.call("GET", "/titles", None).await;
    let (_, page) = world.call("GET", &format!("/invoices/{note}"), None).await;
    let (_, draft) = world.call("GET", &draft_of(&note), None).await;

    assert_eq!(first, StatusCode::CREATED, "{created}");
    assert_eq!(created["created"], true);
    assert_eq!(created["data"]["amount"], 1_000_000, "{created}");
    assert_eq!(created["data"]["installments"][0]["due_on"], "2026-11-15");
    assert_eq!(created["data"]["installments"][1]["due_on"], "2026-12-15");
    assert_eq!(second, StatusCode::OK, "{repeated}");
    assert_eq!(repeated["created"], false);
    assert_eq!(repeated["data"]["id"], created["data"]["id"]);
    assert_eq!(titles["meta"]["total"], 1, "{titles}");
    let account = json!({
        "id": created["data"]["id"],
        "kind": "payable",
        "description": "NF-e 81 – Agropecuária São João"
    });
    assert_eq!(page["data"]["title"], account, "{page}");
    assert_eq!(draft["data"]["existing_title"], account, "{draft}");
}

#[sqlx::test]
async fn a_supplier_not_registered_yet_comes_first_and_changes_the_preview(pool: PgPool) {
    let world = World::start(pool).await;
    let note = import(&world).await;
    let before = confirmation(&world, &note).await;

    let (missing, refused) = world.call("POST", CREATE, Some(before.clone())).await;
    world.supplier().await;
    let (changed, stale) = world.call("POST", CREATE, Some(before)).await;
    let after = confirmation(&world, &note).await;
    let (status, created) = world.call("POST", CREATE, Some(after)).await;

    assert_eq!(missing, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "partner_missing");
    assert_eq!(changed, StatusCode::CONFLICT, "{stale}");
    assert_eq!(stale["error"]["code"], "fiscal_note_draft_changed");
    assert_eq!(status, StatusCode::CREATED, "{created}");
}

#[sqlx::test]
async fn another_companys_note_is_not_found_on_both_routes(pool: PgPool) {
    let (world, note) = start(pool).await;
    let mut confirmation = confirmation(&world, &note).await;
    let (status, other) = world
        .call(
            "POST",
            "/companies",
            Some(json!({ "name": "Outra Cerealista", "document": "11.444.777/0001-61", "kind": "grain_merchant" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{other}");
    let other = other["data"]["id"].as_str().unwrap();
    confirmation["category_id"] = qa_category(&world.api, &world.token, other, "Energia").await;

    let (draft_status, draft) = world.call_as(other, "GET", &draft_of(&note), None).await;
    let (create_status, created) = world
        .call_as(other, "POST", CREATE, Some(confirmation))
        .await;

    assert_eq!(draft_status, StatusCode::NOT_FOUND, "{draft}");
    assert_eq!(draft["error"]["code"], "not_found");
    assert_eq!(create_status, StatusCode::NOT_FOUND, "{created}");
    assert_eq!(created["error"]["code"], "not_found");
}

#[sqlx::test]
async fn a_member_needs_both_title_create_and_invoice_read(pool: PgPool) {
    let (world, note) = start(pool).await;
    let confirmation = confirmation(&world, &note).await;

    for (who, permission) in [(ANA, "title:create"), (BIA, "invoice:read")] {
        let member = member(&world, who, &[permission]).await;

        refused_on_both_routes(
            &world,
            &member.token,
            Some(&world.company),
            &note,
            &confirmation,
        )
        .await;
    }
}

#[sqlx::test]
async fn an_integration_key_needs_both_permissions_and_only_sees_what_it_may_read(pool: PgPool) {
    let (world, note) = start(pool).await;
    let confirmation = confirmation(&world, &note).await;
    for permission in ["title:create", "invoice:read"] {
        let key = world.key(&[permission]).await;
        refused_on_both_routes(&world, &key, None, &note, &confirmation).await;
    }
    let key = world.key(&["title:create", "invoice:read"]).await;

    let (previewed, _, draft) = world
        .api
        .call("GET", &draft_of(&note), Some(&key), None, None)
        .await;
    let (first, _, created) = world
        .api
        .call("POST", CREATE, Some(&key), None, Some(confirmation.clone()))
        .await;
    let (second, _, repeated) = world
        .api
        .call("POST", CREATE, Some(&key), None, Some(confirmation))
        .await;

    assert_eq!(previewed, StatusCode::OK, "{draft}");
    assert_eq!(first, StatusCode::CREATED, "{created}");
    assert_eq!(second, StatusCode::OK, "{repeated}");
    assert_eq!(repeated, json!({ "created": false, "data": null }));
}

#[sqlx::test]
async fn a_closed_month_is_refused_as_the_same_account_typed_by_hand(pool: PgPool) {
    let (world, note) = start(pool).await;
    let confirmation = confirmation(&world, &note).await;
    let (_, draft) = world.call("GET", &draft_of(&note), None).await;
    let typed = json!({
        "kind": "payable",
        "partner_id": draft["data"]["partner"]["id"],
        "description": "Adubo",
        "category_id": confirmation["category_id"],
        "installments": [
            { "due_on": "2026-11-15", "amount": 500_000 },
            { "due_on": "2026-12-15", "amount": 500_000 }
        ]
    });
    sqlx::query(
        "INSERT INTO finance.month_closes (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES (gen_random_uuid(), $1, DATE '2026-11-01', gen_random_uuid(), now(), 'manual')",
    )
    .bind(world.company_id())
    .execute(&world.api.pool)
    .await
    .unwrap();

    let from_note = world.call("POST", CREATE, Some(confirmation)).await;
    let by_hand = world.call("POST", "/titles", Some(typed)).await;

    assert_eq!(
        from_note.1["error"]["code"], "period_closed",
        "{from_note:?}"
    );
    assert_eq!(from_note, by_hand);
}

#[sqlx::test]
async fn the_history_names_the_member_who_made_the_account_from_the_note(pool: PgPool) {
    let (world, note) = start(pool).await;
    let confirmation = confirmation(&world, &note).await;
    let ana = member(&world, ANA, &["title:create", "invoice:read"]).await;

    let (status, _, created) = world
        .api
        .call(
            "POST",
            CREATE,
            Some(&ana.token),
            Some(&world.company),
            Some(confirmation),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    world.api.dispatcher.deliver_pending().await;
    let id = created["data"]["id"].as_str().unwrap();
    let (_, history) = world
        .call("GET", &format!("/change-records?entity_id={id}"), None)
        .await;

    assert_eq!(history["meta"]["total"], 1, "{history}");
    let record = &history["data"][0];
    assert_eq!(record["action"], "finance.title.register");
    assert_eq!(record["actor_id"], ana.id.to_string());
    assert_eq!(record["actor_name"], "Ana");
    assert_eq!(record["after"]["fiscal_invoice_id"], note.as_str());
}
