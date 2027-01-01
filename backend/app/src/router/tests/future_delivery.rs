//! The notes of a sale for future delivery through the real router and a real database (#109,
//! AC-9 to AC-13).
#![allow(clippy::unwrap_used)]

use shared_kernel::nfe::{AccessKey, check_digit};

use super::fix_invoice_detail_matching::{World, access_key, note_xml_of};
use super::qa_partner_incomplete::second_company;
use super::titles_from_notes::attach;
use super::*;

/// The note of the whole value.
const N: u32 = 1234;
const DUPLICATA: &str =
    "<cobr><dup><nDup>001</nDup><dVenc>2027-02-10</dVenc><vDup>1500.00</vDup></dup></cobr>";

fn sale_of(note: &str) -> String {
    format!("/invoices/{note}/future-delivery")
}

async fn import(world: &World, number: u32, cfop: &str) -> String {
    import_as(world, 1, number, cfop).await
}

/// Imports the supplier's note `number`, with this `finNFe` and an item with this code; only
/// another note names N.
async fn import_as(world: &World, purpose: u8, number: u32, cfop: &str) -> String {
    let key = access_key(number);
    let mut xml = String::from_utf8(note_xml_of(&key, "1500.00", DUPLICATA))
        .unwrap()
        .replace("</ide>", &format!("<finNFe>{purpose}</finNFe></ide>"))
        .replace(
            "<total>",
            &format!("<det><prod><CFOP>{cfop}</CFOP></prod></det><total>"),
        );
    if number != N {
        let named = access_key(N);
        xml = xml.replace(
            "</ide>",
            &format!("<NFref><refNFe>{}</refNFe></NFref></ide>", named.as_str()),
        );
    }
    world.import(&key, xml.as_bytes()).await
}

#[sqlx::test]
async fn a_trip_note_shows_its_sale_and_joins_its_purchase(pool: PgPool) {
    let world = World::start(pool).await;
    let supplier = world.supplier().await;
    let trip = import(&world, 1301, "5117").await;
    let (alone, before) = world.call("GET", &sale_of(&trip), None).await;
    let sale = import(&world, N, "5922").await;
    let purchase = world.input_purchase(world.company_id(), supplier).await;
    let link = json!({ "operation": "input_purchase", "operation_id": purchase });
    let (linked, body) = world
        .call("PATCH", &format!("/invoices/{sale}"), Some(link.clone()))
        .await;
    assert_eq!(linked, StatusCode::OK, "{body}");

    let (status, found) = world.call("GET", &sale_of(&trip), None).await;
    let (joined, body) = world
        .call("PATCH", &format!("/invoices/{trip}"), Some(link))
        .await;
    assert_eq!(joined, StatusCode::OK, "{body}");
    let (_, after) = world.call("GET", &sale_of(&trip), None).await;
    let (_, own) = world.call("GET", &sale_of(&sale), None).await;

    assert_eq!(alone, StatusCode::OK, "{before}");
    assert_eq!(
        before["data"],
        json!({
            "kind": "trip",
            "company_role": "recipient",
            "invoice_note": { "id": null, "number": "1234" },
            "link_suggestion": null,
            "another_input_purchase": false
        })
    );
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(
        found["data"],
        json!({
            "kind": "trip",
            "company_role": "recipient",
            "invoice_note": { "id": sale, "number": "1234" },
            "link_suggestion": { "kind": "input_purchase", "id": purchase },
            "another_input_purchase": false
        })
    );
    assert_eq!(after["data"]["link_suggestion"], Value::Null, "{after}");
    assert_eq!(after["data"]["another_input_purchase"], false, "{after}");
    assert_eq!(
        own["data"],
        json!({
            "kind": "invoice",
            "company_role": "recipient",
            "invoice_note": null,
            "link_suggestion": null,
            "another_input_purchase": false
        })
    );
    let (_, titles) = world.call("GET", "/titles", None).await;
    assert_eq!(titles["meta"]["total"], 0, "{titles}");
}

/// N issued by the company outside the system, and kept by hand.
#[sqlx::test]
async fn a_note_attached_by_hand_says_that_the_company_sells(pool: PgPool) {
    let world = World::start(pool).await;
    let body = format!("4126101122233300018155001{N:09}1{N:08}");
    let digit = check_digit(body.as_bytes());
    let key = AccessKey::new(&format!("{body}{digit}")).unwrap();
    let xml = String::from_utf8(note_xml_of(&key, "1500.00", DUPLICATA))
        .unwrap()
        .replace("<emit><CNPJ>45723174000110", "<emit><CNPJ>11222333000181")
        .replace("<dest><CNPJ>11222333000181", "<dest><CNPJ>45723174000110")
        .replace(
            "<total>",
            "<det><prod><CFOP>5922</CFOP></prod></det><total>",
        );
    let (status, note) = attach(&world, &[("xml", Some("nota.xml"), xml.as_bytes())]).await;
    assert_eq!(status, StatusCode::CREATED, "{note}");

    let path = sale_of(note["data"]["id"].as_str().unwrap());
    let (status, sale) = world.call("GET", &path, None).await;

    assert_eq!(status, StatusCode::OK, "{sale}");
    assert_eq!(sale["data"]["kind"], "invoice", "{sale}");
    assert_eq!(sale["data"]["company_role"], "issuer", "{sale}");
}

#[sqlx::test]
async fn the_two_notes_in_different_purchases_of_inputs_are_told(pool: PgPool) {
    let world = World::start(pool).await;
    let supplier = world.supplier().await;
    let sale = import(&world, N, "5922").await;
    let trip = import(&world, 1301, "5117").await;
    for note in [&sale, &trip] {
        let purchase = world.input_purchase(world.company_id(), supplier).await;
        let (linked, body) = world
            .call(
                "PATCH",
                &format!("/invoices/{note}"),
                Some(json!({ "operation": "input_purchase", "operation_id": purchase })),
            )
            .await;
        assert_eq!(linked, StatusCode::OK, "{body}");
    }

    let (status, body) = world.call("GET", &sale_of(&trip), None).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["another_input_purchase"], true, "{body}");
    assert_eq!(body["data"]["link_suggestion"], Value::Null, "{body}");
}

#[sqlx::test]
async fn a_note_with_another_code_makes_no_account_once_the_company_has_the_note_it_names(
    pool: PgPool,
) {
    let world = World::start(pool).await;
    world.supplier().await;
    let category = qa_category(&world.api, &world.token, &world.company, "Energia").await;
    let trip = import(&world, 1301, "6107").await;
    let draft = format!("/fiscal-notes/{trip}/title-draft");
    let (before, opened) = world.call("GET", &draft, None).await;
    import(&world, N, "6922").await;
    let confirmation = json!({
        "invoice_id": trip,
        "category_id": category,
        "draft_sha256": opened["data"]["draft_sha256"]
    });

    assert_eq!(before, StatusCode::OK, "{opened}");
    for (method, path, body) in [
        ("GET", draft.as_str(), None),
        ("POST", "/titles/from-fiscal-note", Some(confirmation)),
    ] {
        let (status, answer) = world.call(method, path, body).await;

        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{method} {answer}"
        );
        assert_eq!(
            answer["error"]["code"], "fiscal_note_future_delivery",
            "{method}"
        );
    }
}

#[sqlx::test]
async fn a_complementary_note_of_the_sale_makes_its_account(pool: PgPool) {
    let world = World::start(pool).await;
    world.supplier().await;
    let category = qa_category(&world.api, &world.token, &world.company, "Energia").await;
    import(&world, N, "6922").await;

    for (number, cfop) in [(1302, "5949"), (1303, "6117")] {
        let note = import_as(&world, 2, number, cfop).await;
        let draft = format!("/fiscal-notes/{note}/title-draft");
        let (opened, body) = world.call("GET", &draft, None).await;
        assert_eq!(opened, StatusCode::OK, "{cfop} {body}");
        let confirmation = json!({
            "invoice_id": note,
            "category_id": category,
            "draft_sha256": body["data"]["draft_sha256"],
            "confirm_duplicate": true
        });

        let (created, answer) = world
            .call("POST", "/titles/from-fiscal-note", Some(confirmation))
            .await;
        let (_, sale) = world.call("GET", &sale_of(&note), None).await;

        assert_eq!(created, StatusCode::CREATED, "{cfop} {answer}");
        assert_eq!(sale["data"]["kind"], Value::Null, "{cfop} {sale}");
    }
}

#[sqlx::test]
async fn the_sale_is_shown_in_the_note_s_company_to_who_reads_notes(pool: PgPool) {
    let world = World::start(pool).await;
    let other = second_company(&world.api, &world.token).await;
    let note = import(&world, 1301, "5117").await;
    let reads = world.key(&["invoice:read"]).await;
    let writes = world.key(&["invoice:create", "invoice:update"]).await;

    let (foreign, body) = world.call_as(&other, "GET", &sale_of(&note), None).await;
    let (read, shown) = world.call_with_key(&reads, "GET", &sale_of(&note)).await;
    let (refused, answer) = world.call_with_key(&writes, "GET", &sale_of(&note)).await;

    assert_eq!(foreign, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(read, StatusCode::OK, "{shown}");
    assert_eq!(shown["data"]["kind"], "trip");
    assert_eq!(refused, StatusCode::FORBIDDEN, "{answer}");
    assert_eq!(answer["error"]["code"], "forbidden");
}
