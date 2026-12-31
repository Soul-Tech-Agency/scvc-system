//! "Criar conta a pagar a partir das duplicatas" through the real router, the real fiscal and
//! party reads and a real database (ADR 0018 Decision 9). The defect this guards:
//! `finance::fiscal_note_titles_router` was never merged, so both routes answered 404.
#![allow(clippy::unwrap_used)]

use shared_kernel::nfe::{AccessKey, check_digit};
use sqlx::Postgres;
use sqlx::pool::PoolConnection;

use super::fix_invoice_detail_matching::{World, access_key, note_xml_of};
use super::qa_78_s1a::{Person, person};
use super::qa_fix_invoice_detail::{BOUNDARY, multipart};
use super::*;

const CREATE: &str = "/titles/from-fiscal-note";
const COMPANY_CNPJ: &str = "11222333000181";
const SUPPLIER_CNPJ: &str = "45723174000110";
const DUPLICATAS: &str = "<cobr><dup><nDup>001</nDup><dVenc>2026-11-15</dVenc><vDup>5000.00</vDup></dup><dup><nDup>002</nDup><dVenc>2026-12-15</dVenc><vDup>5000.00</vDup></dup></cobr>";
pub(super) const ANA: [&str; 4] = [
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
    let xml = note_xml_of(&key, "10000.00", DUPLICATAS);
    world.import(&key, &xml).await
}

/// Imports the same note as an entry (`tpNF` 0) that `issuer` issued for what it bought from
/// `seller`.
async fn import_entry(world: &World, issuer: &str, seller: &str) -> String {
    let body = format!("412610{issuer}55001{:09}1{:08}", 82, 82);
    let digit = check_digit(body.as_bytes());
    let key = AccessKey::new(&format!("{body}{digit}")).unwrap();
    let xml = String::from_utf8(note_xml_of(&key, "10000.00", DUPLICATAS))
        .unwrap()
        .replace("<tpNF>1</tpNF>", "<tpNF>0</tpNF>")
        .replace(
            &format!("<emit><CNPJ>{SUPPLIER_CNPJ}"),
            &format!("<emit><CNPJ>{issuer}"),
        )
        .replace(
            &format!("<dest><CNPJ>{COMPANY_CNPJ}"),
            &format!("<dest><CNPJ>{seller}"),
        );
    world.import(&key, xml.as_bytes()).await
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
pub(super) async fn member(world: &World, who: [&str; 4], permissions: &[&str]) -> Person {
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
    assert_eq!(draft["warnings"]["registered"], json!([]));
    assert_eq!(draft["warnings"]["from_producer"], false);
    assert_eq!(draft["warnings"]["file_unread"], false);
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

async fn link_to_purchase(world: &World, note: &str) -> (StatusCode, Value) {
    let purchase = world.purchase().await;
    link_to(world, note, purchase).await
}

async fn link_to(world: &World, note: &str, purchase: Uuid) -> (StatusCode, Value) {
    world
        .call(
            "PATCH",
            &format!("/invoices/{note}"),
            Some(json!({ "operation": "purchase", "operation_id": purchase })),
        )
        .await
}

/// `POST /invoices`, the form that keeps a note by hand.
pub(super) async fn attach(
    world: &World,
    parts: &[(&str, Option<&str>, &[u8])],
) -> (StatusCode, Value) {
    let body = multipart(parts);
    world
        .send(
            Request::builder()
                .method("POST")
                .uri("/invoices")
                .header("origin", "https://app.example.com")
                .header("cookie", format!("session={}", world.token))
                .header("x-company-id", &world.company)
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={BOUNDARY}"),
                )
                .header("content-length", body.len())
                .body(Body::from(body))
                .unwrap(),
        )
        .await
}

/// A note typed from its PDF, without an XML.
async fn typed_note(world: &World) -> String {
    let (status, body) = attach(
        world,
        &[
            ("pdf", Some("nota.pdf"), b"%PDF-1.4"),
            ("kind", None, b"other"),
            ("number", None, b"89"),
            ("issuer_name", None, b"Agropecuaria Sao Joao"),
            ("issuer_document", None, SUPPLIER_CNPJ.as_bytes()),
            ("issued_on", None, b"2026-10-01"),
            ("total", None, b"1000000"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["data"]["id"].as_str().unwrap().to_string()
}

pub(super) async fn remove(world: &World, note: &str) {
    let (status, body) = world
        .call("DELETE", &format!("/invoices/{note}"), None)
        .await;
    assert!(status.is_success(), "{body}");
}

/// Sends the XML of the removed note again, now with the purchase it belongs to.
async fn restore_linked(world: &World, purchase: Uuid) -> (StatusCode, Value) {
    let xml = note_xml_of(&access_key(81), "10000.00", DUPLICATAS);
    attach(
        world,
        &[
            ("xml", Some("nota.xml"), &xml),
            ("operation", None, b"purchase"),
            ("operation_id", None, purchase.to_string().as_bytes()),
        ],
    )
    .await
}

#[sqlx::test]
async fn a_note_with_its_account_cannot_be_linked_to_a_purchase(pool: PgPool) {
    let (world, note) = start(pool).await;
    let confirmation = confirmation(&world, &note).await;
    let (status, created) = world.call("POST", CREATE, Some(confirmation)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");

    let (status, body) = link_to_purchase(&world, &note).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "invoice_has_title");
}

#[sqlx::test]
async fn a_note_linked_to_a_purchase_makes_no_account(pool: PgPool) {
    let (world, note) = start(pool).await;
    let confirmation = confirmation(&world, &note).await;
    let (status, linked) = link_to_purchase(&world, &note).await;
    assert_eq!(status, StatusCode::OK, "{linked}");

    let (previewed, draft) = world.call("GET", &draft_of(&note), None).await;
    let (status, body) = world.call("POST", CREATE, Some(confirmation)).await;

    assert_eq!(previewed, StatusCode::UNPROCESSABLE_ENTITY, "{draft}");
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "invoice_operation_has_title");
}

#[sqlx::test]
async fn a_removed_note_with_its_account_does_not_come_back_linked(pool: PgPool) {
    let (world, note) = start(pool).await;
    let confirmation = confirmation(&world, &note).await;
    let (status, created) = world.call("POST", CREATE, Some(confirmation)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    remove(&world, &note).await;
    let purchase = world.purchase().await;

    let (status, body) = restore_linked(&world, purchase).await;
    let (found, _) = world.call("GET", &format!("/invoices/{note}"), None).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "invoice_has_title");
    assert_eq!(found, StatusCode::NOT_FOUND);
}

/// The duplicatas come with the XML, and a note with an XML refuses typed fields.
#[sqlx::test]
async fn a_note_that_takes_typed_fields_makes_no_account(pool: PgPool) {
    let (world, imported) = start(pool).await;
    let typed = typed_note(&world).await;
    let mut confirmation = confirmation(&world, &imported).await;
    confirmation["invoice_id"] = json!(typed);
    let purchase = world.purchase().await;
    let change = json!({ "number": "90", "operation": "purchase", "operation_id": purchase });

    let (previewed, draft) = world.call("GET", &draft_of(&typed), None).await;
    let (confirmed, refused) = world.call("POST", CREATE, Some(confirmation)).await;
    let (changed, linked) = world
        .call("PATCH", &format!("/invoices/{typed}"), Some(change.clone()))
        .await;
    let (kept, from_xml) = world
        .call("PATCH", &format!("/invoices/{imported}"), Some(change))
        .await;

    assert_eq!(previewed, StatusCode::UNPROCESSABLE_ENTITY, "{draft}");
    assert_eq!(draft["error"]["code"], "fiscal_note_without_duplicatas");
    assert_eq!(confirmed, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "fiscal_note_without_duplicatas");
    assert_eq!(changed, StatusCode::OK, "{linked}");
    assert_eq!(linked["data"]["number"], "90");
    assert_eq!(linked["data"]["operation_id"], purchase.to_string());
    assert_eq!(kept, StatusCode::UNPROCESSABLE_ENTITY, "{from_xml}");
    assert_eq!(from_xml["error"]["code"], "invoice_read_from_xml");
}

#[sqlx::test]
async fn the_closed_month_of_the_note_refuses_the_account_with_open_due_months(pool: PgPool) {
    let (world, note) = start(pool).await;
    let confirmation = confirmation(&world, &note).await;
    sqlx::query(
        "INSERT INTO finance.month_closes (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES (gen_random_uuid(), $1, DATE '2026-10-01', gen_random_uuid(), now(), 'manual')",
    )
    .bind(world.company_id())
    .execute(&world.api.pool)
    .await
    .unwrap();

    let (_, body) = world.call("POST", CREATE, Some(confirmation)).await;

    assert_eq!(body["error"]["code"], "period_closed", "{body}");
}

/// Takes every connection of the pool but one. A route that holds a connection while it asks for
/// another then waits for itself: many of them at once would leave every company waiting.
pub(super) async fn leave_one_connection(pool: &PgPool) -> Vec<PoolConnection<Postgres>> {
    let mut taken = Vec::new();
    while taken.len() + 1 < pool.options().get_max_connections() as usize {
        taken.push(pool.acquire().await.unwrap());
    }
    taken
}

/// The create reads the note again while it holds the note's lock.
#[sqlx::test]
async fn both_routes_answer_with_a_single_free_connection(pool: PgPool) {
    let (world, note) = start(pool).await;
    let confirmation = confirmation(&world, &note).await;
    let _taken = leave_one_connection(&world.api.pool).await;

    let (status, created) = world.call("POST", CREATE, Some(confirmation)).await;
    let (_, draft) = world.call("GET", &draft_of(&note), None).await;

    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(
        draft["data"]["existing_title"]["id"], created["data"]["id"],
        "{draft}"
    );
}

/// Linking asks finance for the note's account while it holds the note's lock, also when typed
/// fields come along.
#[sqlx::test]
async fn a_note_is_linked_with_a_single_free_connection(pool: PgPool) {
    let (world, imported) = start(pool).await;
    let typed = typed_note(&world).await;
    let purchase = world.purchase().await;
    let link = json!({ "operation": "purchase", "operation_id": purchase });
    let mut link_and_number = link.clone();
    link_and_number["number"] = json!("90");
    let _taken = leave_one_connection(&world.api.pool).await;

    for (note, change) in [(imported, link), (typed, link_and_number)] {
        let (status, linked) = world
            .call("PATCH", &format!("/invoices/{note}"), Some(change))
            .await;

        assert_eq!(status, StatusCode::OK, "{linked}");
        assert_eq!(linked["data"]["operation_id"], purchase.to_string());
    }
}

#[sqlx::test]
async fn whoever_saw_no_link_does_not_replace_the_one_made_meanwhile(pool: PgPool) {
    let (world, note) = start(pool).await;
    let (first, second) = (world.purchase().await, world.purchase().await);
    let page = format!("/invoices/{note}");
    let change = |purchase: Uuid, seen: Option<Uuid>| {
        Some(json!({
            "operation": "purchase",
            "operation_id": purchase,
            "expected_operation_id": seen
        }))
    };

    let (linked, _) = world.call("PATCH", &page, change(first, None)).await;
    let (refused, body) = world.call("PATCH", &page, change(second, None)).await;
    let (_, kept) = world.call("GET", &page, None).await;
    let (changed, _) = world
        .call("PATCH", &page, change(second, Some(first)))
        .await;

    assert_eq!(linked, StatusCode::OK);
    assert_eq!(refused, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "conflict");
    assert_eq!(
        body["error"]["message"],
        "Esta nota já foi ligada. Atualize para ver."
    );
    assert_eq!(kept["data"]["operation_id"], first.to_string());
    assert_eq!(changed, StatusCode::OK);
}

/// A purchase delivered in loads has a note for each.
#[sqlx::test]
async fn a_purchase_that_has_a_note_takes_another(pool: PgPool) {
    let (world, imported) = start(pool).await;
    let typed = typed_note(&world).await;
    let purchase = world.purchase().await;

    for note in [imported, typed] {
        let (status, linked) = link_to(&world, &note, purchase).await;

        assert_eq!(status, StatusCode::OK, "{linked}");
    }
    let (_, notes) = world
        .call(
            "GET",
            &format!("/invoices?operation=purchase&operation_id={purchase}"),
            None,
        )
        .await;

    assert_eq!(notes["meta"]["total"], 2, "{notes}");
}

/// Restoring by hand asks finance the same way when the note comes back with a link.
#[sqlx::test]
async fn a_removed_note_comes_back_linked_with_a_single_free_connection(pool: PgPool) {
    let (world, note) = start(pool).await;
    remove(&world, &note).await;
    let purchase = world.purchase().await;
    let _taken = leave_one_connection(&world.api.pool).await;

    let (status, restored) = restore_linked(&world, purchase).await;

    assert_eq!(status, StatusCode::OK, "{restored}");
    assert_eq!(restored["restored"], true);
    assert_eq!(restored["data"]["id"], note.as_str());
    assert_eq!(restored["data"]["operation_id"], purchase.to_string());
}

#[sqlx::test]
async fn an_entry_note_makes_no_account_whoever_issued_it(pool: PgPool) {
    let world = World::start(pool).await;
    world.supplier().await;
    let category = qa_category(&world.api, &world.token, &world.company, "Energia").await;
    for (issuer, seller, message) in [
        (
            COMPANY_CNPJ,
            SUPPLIER_CNPJ,
            "Esta é uma nota de entrada da própria empresa e não vira conta. Se for compra de grão, registre a compra.",
        ),
        (
            SUPPLIER_CNPJ,
            COMPANY_CNPJ,
            "Esta é uma nota de entrada de outra empresa e não vira conta. Se ela comprou de você, registre a venda.",
        ),
    ] {
        let note = import_entry(&world, issuer, seller).await;
        let confirmation = json!({
            "invoice_id": note,
            "category_id": category,
            "draft_sha256": "x",
            "confirm_duplicate": true
        });

        for (method, path, body) in [
            ("GET", draft_of(&note), None),
            ("POST", CREATE.to_string(), Some(confirmation)),
        ] {
            let (status, answer) = world.call(method, &path, body).await;

            assert_eq!(
                status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{method} {answer}"
            );
            assert_eq!(answer["error"]["code"], "fiscal_note_is_entry", "{method}");
            assert_eq!(answer["error"]["message"], message, "{method}");
        }
    }

    let (_, titles) = world.call("GET", "/titles", None).await;
    assert_eq!(titles["meta"]["total"], 0, "{titles}");
}

/// The notes were imported before, and only their kept files say what they are.
#[sqlx::test]
async fn neither_note_of_a_sale_for_future_delivery_makes_an_account(pool: PgPool) {
    let world = World::start(pool).await;
    world.supplier().await;
    let category = qa_category(&world.api, &world.token, &world.company, "Energia").await;
    let item = |cfop: &str| format!("<det><prod><CFOP>{cfop}</CFOP></prod></det>");
    for (number, items, starts_with) in [
        (
            91,
            item("5922"),
            "Esta é uma nota de venda para entrega futura: a mercadoria vem depois",
        ),
        (
            92,
            [item("5102"), item("6117"), item("5101")].concat(),
            "Esta nota é uma entrega de uma venda para entrega futura",
        ),
    ] {
        let key = access_key(number);
        let xml = String::from_utf8(note_xml_of(&key, "10000.00", DUPLICATAS))
            .unwrap()
            .replace("<total>", &format!("{items}<total>"));
        let note = world.import(&key, xml.as_bytes()).await;
        let confirmation = json!({
            "invoice_id": note,
            "category_id": category,
            "draft_sha256": "x",
            "confirm_duplicate": true
        });

        for (method, path, body) in [
            ("GET", draft_of(&note), None),
            ("POST", CREATE.to_string(), Some(confirmation)),
        ] {
            let (status, answer) = world.call(method, &path, body).await;

            assert_eq!(
                status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{method} {answer}"
            );
            assert_eq!(
                answer["error"]["code"], "fiscal_note_future_delivery",
                "{method}"
            );
            let message = answer["error"]["message"].as_str().unwrap();
            assert!(message.starts_with(starts_with), "{method} {message}");
        }
    }

    let (_, titles) = world.call("GET", "/titles", None).await;
    assert_eq!(titles["meta"]["total"], 0, "{titles}");
}

#[sqlx::test]
async fn a_purchase_with_the_notes_amount_waits_for_the_confirmation(pool: PgPool) {
    let (world, note) = start(pool).await;
    let mut confirmation = confirmation(&world, &note).await;
    let (_, draft) = world.call("GET", &draft_of(&note), None).await;
    let supplier = draft["data"]["partner"]["id"].as_str().unwrap();
    let purchase = world.purchase().await;
    sqlx::query("UPDATE finance.purchases SET producer_id = $2 WHERE id = $1")
        .bind(purchase)
        .bind(supplier.parse::<Uuid>().unwrap())
        .execute(&world.api.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO finance.purchase_items (purchase_id, line, quantity, price_per_sack, value)
         VALUES ($1, 1, 1000, 60000, 1000000)",
    )
    .bind(purchase)
    .execute(&world.api.pool)
    .await
    .unwrap();

    let (_, draft) = world.call("GET", &draft_of(&note), None).await;
    let (refused, body) = world.call("POST", CREATE, Some(confirmation.clone())).await;
    confirmation["confirm_duplicate"] = json!(true);
    let (status, created) = world.call("POST", CREATE, Some(confirmation)).await;

    assert_eq!(
        draft["data"]["warnings"]["registered"],
        json!([{
            "kind": "purchase",
            "id": purchase,
            "label": "Compra de 01/10/2026",
            "date": "2026-10-01",
            "amount": 1_000_000
        }]),
        "{draft}"
    );
    assert_eq!(refused, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "possible_duplicate_title");
    assert_eq!(status, StatusCode::CREATED, "{created}");
}

#[sqlx::test]
async fn a_note_whose_kept_file_is_gone_waits_for_the_confirmation(pool: PgPool) {
    let (world, note) = start(pool).await;
    let mut confirmation = confirmation(&world, &note).await;
    let key: String = sqlx::query_scalar(
        "SELECT storage_key FROM fiscal.invoice_files
         WHERE invoice_id = $1 AND kind = 'received_xml'",
    )
    .bind(note.parse::<Uuid>().unwrap())
    .fetch_one(&world.api.pool)
    .await
    .unwrap();
    world.api.file_storage.delete(&key).await.unwrap();

    let (_, draft) = world.call("GET", &draft_of(&note), None).await;
    let (refused, body) = world.call("POST", CREATE, Some(confirmation.clone())).await;
    confirmation["confirm_duplicate"] = json!(true);
    let (status, created) = world.call("POST", CREATE, Some(confirmation)).await;

    assert_eq!(draft["data"]["warnings"]["file_unread"], true, "{draft}");
    assert_eq!(refused, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "fiscal_note_unread");
    assert_eq!(status, StatusCode::CREATED, "{created}");
}
