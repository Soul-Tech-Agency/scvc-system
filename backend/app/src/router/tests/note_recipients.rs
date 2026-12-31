//! The note of a sale whose buyer has several CNPJs goes to the one chosen, with the data of that
//! branch, through the real router and the real registry (#139, AC-6, AC-7 and AC-10). The one of a
//! buyer with a single document has what his registration shows.
#![allow(clippy::unwrap_used)]

use super::e2e_nfe_approval::{Journey, journey, session_call};
use super::qa_partner_incomplete::second_company;
use super::*;

const NORTH: &str = "11222333000262";
const SOUTH: &str = "11222333000343";

/// Gives the journey's customer two branches, the second one still without an address.
async fn with_two_branches(journey: &Journey) -> Uuid {
    let pool = &journey.api.pool;
    let customer: Uuid = journey.customer.parse().unwrap();
    let south = Uuid::now_v7();
    sqlx::query("UPDATE party.partners SET document = NULL WHERE id = $1")
        .bind(customer)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE party.partner_documents SET unit_name = 'Filial Norte', document = $2
         WHERE partner_id = $1",
    )
    .bind(customer)
    .bind(NORTH)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO party.partner_documents
           (id, company_id, partner_id, unit_name, document, created_at)
         SELECT $2, company_id, id, 'Filial Sul', $3, now() FROM party.partners WHERE id = $1",
    )
    .bind(customer)
    .bind(south)
    .bind(SOUTH)
    .execute(pool)
    .await
    .unwrap();
    south
}

async fn fill_the_address(journey: &Journey, document: Uuid) {
    let filled = sqlx::query(
        "INSERT INTO party.partner_document_addresses
           (document_id, company_id, street, number, district, city, city_code, state, zip)
         SELECT d.id, d.company_id, 'Rua do Sul', a.number, a.district, a.city, a.city_code,
                a.state, a.zip
         FROM party.partner_documents d
         JOIN party.partner_addresses a ON a.partner_id = d.partner_id
         WHERE d.id = $1",
    )
    .bind(document)
    .execute(&journey.api.pool)
    .await
    .unwrap();
    assert_eq!(filled.rows_affected(), 1);
}

#[sqlx::test]
async fn a_note_goes_to_the_branch_chosen_among_the_buyers(pool: PgPool) {
    let journey = journey(pool, "homologation").await;
    let south = with_two_branches(&journey).await;
    let list = format!("/invoices/issue/recipients?sale_id={}", journey.sale);
    let to = |id: Option<Uuid>| json!({ "sale_id": journey.sale, "recipient_document_id": id });

    let (status, listed) = session_call(&journey, "GET", &list, None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let documents = listed["data"]["documents"].as_array().unwrap();
    assert_eq!(documents.len(), 2, "{listed}");
    assert_eq!(documents[0]["unit_name"], "Filial Norte");
    assert_eq!(documents[0]["document"], NORTH);
    assert_eq!(documents[0]["missing"], json!([]));
    assert_eq!(
        documents[1],
        json!({ "id": south, "unit_name": "Filial Sul", "document": SOUTH, "missing": ["address"] })
    );

    let numbered = journey.next_number().await;
    for (chosen, code, message) in [
        (
            None,
            "recipient_document_required",
            "Escolha o CNPJ do comprador para esta nota.",
        ),
        (
            Some(south),
            "recipient_incomplete",
            "O cadastro da unidade Filial Sul está incompleto: falta o endereço. Complete-o antes de emitir a nota.",
        ),
    ] {
        let (status, refused) =
            session_call(&journey, "POST", "/invoices/issue", Some(to(chosen))).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(refused["error"]["code"], code);
        assert_eq!(refused["error"]["message"], message);
    }
    assert_eq!(journey.invoices().await, 0);
    assert_eq!(journey.next_number().await, numbered);

    fill_the_address(&journey, south).await;
    let (status, preview) = session_call(
        &journey,
        "POST",
        "/invoices/issue/preview",
        Some(to(Some(south))),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(
        preview["data"]["recipient_document"],
        json!({ "id": south, "unit_name": "Filial Sul", "document": SOUTH })
    );
    assert_eq!(preview["data"]["document"]["recipient"]["document"], SOUTH);

    let mut body = to(Some(south));
    body["document_sha256"] = preview["data"]["document_sha256"].clone();
    let (status, issued) = session_call(&journey, "POST", "/invoices/issue", Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    assert_eq!(issued["data"]["recipient_document"], SOUTH);
    assert_eq!(journey.next_number().await, numbered + 1);

    let page = format!("/invoices/{}", issued["data"]["id"].as_str().unwrap());
    let (status, shown) = session_call(&journey, "GET", &page, None).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(shown["data"]["recipient_unit_name"], "Filial Sul");
}

#[sqlx::test]
async fn a_branch_keeps_its_cnpj_until_its_note_is_answered(pool: PgPool) {
    let journey = journey(pool, "homologation").await;
    let south = with_two_branches(&journey).await;
    fill_the_address(&journey, south).await;
    let note = json!({ "sale_id": journey.sale, "recipient_document_id": south });
    let (status, issued) = session_call(&journey, "POST", "/invoices/issue", Some(note)).await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    let branch = format!("/partners/{}/documents/{south}", journey.customer);
    let renumbered = json!({ "document": "11222333000424", "version": 0 });

    for (state, change, removal) in [("processing", 422, 422), ("authorized", 200, 204)] {
        sqlx::query("UPDATE fiscal.issued_invoices SET status = $1")
            .bind(state)
            .execute(&journey.api.pool)
            .await
            .unwrap();
        for (method, body, expected) in [
            ("PATCH", Some(renumbered.clone()), change),
            ("DELETE", None, removal),
        ] {
            let (status, answer) = session_call(&journey, method, &branch, body).await;
            assert_eq!(status.as_u16(), expected, "{state} {method} {answer}");
            if expected == 422 {
                assert_eq!(answer["error"]["code"], "document_in_use");
            }
        }
    }
}

#[sqlx::test]
async fn the_note_of_a_buyer_with_one_document_changes_only_with_his_registration(pool: PgPool) {
    let journey = journey(pool, "homologation").await;
    let buyer = format!("/partners/{}", journey.customer);
    let changed = async |changes: Value| {
        let (status, answer) = session_call(&journey, "PATCH", &buyer, Some(changes)).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    };
    let previewed = async || {
        let sale = json!({ "sale_id": journey.sale });
        let (status, preview) =
            session_call(&journey, "POST", "/invoices/issue/preview", Some(sale)).await;
        assert_eq!(status, StatusCode::OK, "{preview}");
        let (status, shown) = session_call(&journey, "GET", &buyer, None).await;
        assert_eq!(status, StatusCode::OK, "{shown}");
        let mut note = preview["data"]["document"].clone();
        let recipient = note["recipient"].take();
        for field in ["document", "state_registration", "address"] {
            assert_eq!(recipient[field], shown["data"][field], "{field}");
        }
        (note, preview["data"]["document_sha256"].clone())
    };

    let (before, _) = previewed().await;
    changed(json!({ "document": NORTH, "state_registration": "9012345678" })).await;
    let (corrected, _) = previewed().await;
    changed(json!({ "document": null })).await;
    changed(json!({ "document": SOUTH })).await;
    let (typed_again, document_sha256) = previewed().await;

    assert_eq!(corrected, before);
    assert_eq!(typed_again, before);
    let body = json!({ "sale_id": journey.sale, "document_sha256": document_sha256 });
    let (status, issued) = session_call(&journey, "POST", "/invoices/issue", Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    assert_eq!(issued["data"]["recipient_document"], SOUTH);
}

#[sqlx::test]
async fn a_rejected_note_goes_to_the_corrected_cnpj_of_its_branch(pool: PgPool) {
    let journey = journey(pool, "homologation").await;
    let south = with_two_branches(&journey).await;
    fill_the_address(&journey, south).await;
    let note = json!({ "sale_id": journey.sale, "recipient_document_id": south });
    let (status, issued) = session_call(&journey, "POST", "/invoices/issue", Some(note)).await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    let rejected = issued["data"]["id"].as_str().unwrap();
    journey.as_rejected_by_sefaz(rejected).await;
    let corrected = json!({
        "unit_name": "Filial Sul de Toledo", "document": "11222333000424", "version": 0,
        "address": { "street": "Rua do Sul", "number": "10", "district": "Centro",
            "city": "Toledo", "city_code": "4127700", "state": "PR", "zip": "85900000" },
    });
    let branch = format!("/partners/{}/documents/{south}", journey.customer);
    let (status, answer) = session_call(&journey, "PATCH", &branch, Some(corrected)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");

    let page = format!("/invoices/{rejected}");
    let retry = format!("{page}/retry");
    let (status, preview) = session_call(&journey, "POST", &format!("{retry}/preview"), None).await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(
        preview["data"]["recipient_document"],
        json!({ "id": south, "unit_name": "Filial Sul de Toledo", "document": "11222333000424" })
    );
    let (status, sent) = session_call(&journey, "POST", &retry, None).await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    let (_, shown) = session_call(&journey, "GET", &page, None).await;
    assert_eq!(shown["data"]["issue"]["status"], "authorized", "{shown}");
    assert_eq!(shown["data"]["recipient_document"], "11222333000424");
}

#[sqlx::test]
async fn who_only_issues_sees_the_branches_and_who_only_reads_notes_does_not(pool: PgPool) {
    let journey = journey(pool, "homologation").await;
    let (api, session, company) = (&journey.api, &journey.session, &journey.company);
    let south = with_two_branches(&journey).await;
    fill_the_address(&journey, south).await;
    let list = format!("/invoices/issue/recipients?sale_id={}", journey.sale);
    let issuer = integration_key(api, session, company, &["invoice:create"]).await;
    let reader = integration_key(api, session, company, &["invoice:read"]).await;

    let (status, _, listed) = api.call("GET", &list, Some(&issuer), None, None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["data"]["documents"].as_array().unwrap().len(), 2);
    let (status, _, issued) = api
        .call(
            "POST",
            "/invoices/issue",
            Some(&issuer),
            None,
            Some(json!({ "sale_id": journey.sale, "recipient_document_id": south })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");

    let (status, _, refused) = api.call("GET", &list, Some(&reader), None, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let page = format!("/invoices/{}", issued["data"]["id"].as_str().unwrap());
    let (status, _, shown) = api.call("GET", &page, Some(&reader), None, None).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(shown["data"]["recipient_document"], SOUTH);
    assert_eq!(
        shown["data"].get("recipient_unit_name"),
        Some(&Value::Null),
        "{shown}"
    );

    let other = second_company(api, session).await;
    let (status, _, elsewhere) = api
        .call("GET", &list, Some(session), Some(&other), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{elsewhere}");
}
