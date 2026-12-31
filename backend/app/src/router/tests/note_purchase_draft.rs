//! What a received note fills in the purchase of its grain, through the real router, the other
//! modules' own reads and a real database (#154, AC-7, AC-8, AC-33, AC-34 and AC-38 to AC-41).
#![allow(clippy::unwrap_used)]

use super::fix_invoice_detail_matching::{World, access_key, note_xml_of};
use super::note_tickets::ticket;
use super::*;

/// 30.000 kg of corn at R$ 1,00.
const CORN: &str = r#"<det nItem="1"><prod><cProd>7</cProd><xProd>MILHO EM GRAOS</xProd><NCM>10059010</NCM><CFOP>5101</CFOP><uCom>KG</uCom><qCom>30000.0000</qCom><vUnCom>1.0000000000</vUnCom><vProd>30000.00</vProd><uTrib>KG</uTrib><qTrib>30000.0000</qTrib></prod></det>"#;

fn draft_of(note: &str) -> String {
    format!("/invoices/{note}/purchase-draft")
}

async fn import(world: &World, number: u32) -> String {
    let key = access_key(number);
    world
        .import(&key, &note_xml_of(&key, "30000.00", CORN))
        .await
}

/// A note tied to its ticket.
async fn import_with_ticket(world: &World, number: u32) -> (String, Uuid) {
    let note = import(world, number).await;
    let ticket = ticket(world, world.company_id()).await;
    let (status, tied) = world
        .call(
            "PUT",
            &format!("/invoices/{note}/ticket"),
            Some(json!({ "ticket_id": ticket })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{tied}");
    (note, ticket)
}

#[sqlx::test]
async fn a_note_fills_the_purchase_of_its_grain_and_nothing_is_written(pool: PgPool) {
    let world = World::start(pool).await;
    let producer = world.supplier().await;
    let (status, corn) = world
        .call(
            "POST",
            "/products",
            Some(json!({ "name": "Milho", "category": "grain", "subcategory": "corn", "unit": "kilogram" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{corn}");
    let corn = corn["data"]["id"].as_str().unwrap();
    let (status, taxes) = world
        .call(
            "PATCH",
            &format!("/product-taxes/{corn}"),
            Some(json!({ "ncm": "10059010" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{taxes}");
    let (note, ticket) = import_with_ticket(&world, 4821).await;
    let page = format!("/invoices/{note}");
    let (_, before) = world.call("GET", &page, None).await;

    let (status, draft) = world.call("GET", &draft_of(&note), None).await;

    let (_, after) = world.call("GET", &page, None).await;
    let purchases: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.purchases")
        .fetch_one(&world.api.pool)
        .await
        .unwrap();
    assert_eq!(status, StatusCode::OK, "{draft}");
    assert_eq!(
        draft["data"],
        json!({
            "note": {
                "id": note,
                "number": "4821",
                "issued_on": "2026-10-01",
                "issued_at": "2026-10-01T13:30:00Z",
                "total": 3_000_000,
                "nature": null,
                "source": "xml",
                "signature": before["data"]["signature"],
                "late": false
            },
            "issuer_name": "AGROPECUARIA SAO JOAO LTDA",
            "producer": { "id": producer, "name": "Agropecuária São João" },
            "product": { "id": corn, "name": "Milho" },
            "quantity": 30_000_000,
            "price_per_sack": 6_000,
            "items_state": "read",
            "items": [{
                "description": "MILHO EM GRAOS",
                "ncm": "10059010",
                "unit": "KG",
                "quantity": "30000",
                "unit_price": "1"
            }],
            "future_delivery": null,
            "ticket_id": ticket
        })
    );
    assert_eq!(after, before);
    assert_eq!(purchases, 0);
}

#[sqlx::test]
async fn a_note_of_a_month_closed_later_is_refused_and_a_late_one_opens(pool: PgPool) {
    let world = World::start(pool).await;
    let note = import(&world, 1).await;
    sqlx::query(
        "INSERT INTO finance.month_closes (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES (gen_random_uuid(), $1, DATE '2026-10-01', gen_random_uuid(), now(), 'manual')",
    )
    .bind(world.company_id())
    .execute(&world.api.pool)
    .await
    .unwrap();
    let late = import(&world, 2).await;

    let (refused, answer) = world.call("GET", &draft_of(&note), None).await;
    let (opened, draft) = world.call("GET", &draft_of(&late), None).await;

    assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer["error"]["code"], "period_closed");
    assert_eq!(answer["error"]["month"], "2026-10");
    assert_eq!(opened, StatusCode::OK, "{draft}");
    assert_eq!(draft["data"]["note"]["late"], true);
}

#[sqlx::test]
async fn a_note_linked_by_hand_to_a_purchase_names_it(pool: PgPool) {
    let world = World::start(pool).await;
    let note = import(&world, 1).await;
    let purchase = world.purchase().await;
    let (linked, body) = world
        .call(
            "PATCH",
            &format!("/invoices/{note}"),
            Some(json!({ "operation": "purchase", "operation_id": purchase })),
        )
        .await;
    assert_eq!(linked, StatusCode::OK, "{body}");

    let (status, refused) = world.call("GET", &draft_of(&note), None).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "invoice_has_purchase");
    assert_eq!(refused["error"]["purchase_id"], purchase.to_string());
}

#[sqlx::test]
async fn a_farm_and_another_companys_note_are_not_found(pool: PgPool) {
    let world = World::start(pool).await;
    let (status, farm) = world
        .call(
            "POST",
            "/companies",
            Some(json!({ "name": "Fazenda Santa Rita", "document": "11.444.777/0001-61", "kind": "farm" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{farm}");
    let farm = farm["data"]["id"].as_str().unwrap();
    let merchant = world.company.as_str();
    let (ours, theirs) = (Uuid::now_v7(), Uuid::now_v7());
    for (note, company) in [(ours, merchant), (theirs, farm)] {
        sqlx::query(
            "INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, number, issuer_document, issuer_name, issued_on,
                total, created_at)
             VALUES ($1, $2, 'received', 'other', '4820', '45723174000110', 'João da Silva',
                     DATE '2026-10-28', 3000000, now())",
        )
        .bind(note)
        .bind(company.parse::<Uuid>().unwrap())
        .execute(&world.api.pool)
        .await
        .unwrap();
    }

    for (company, note, expected) in [
        (merchant, ours, StatusCode::OK),
        (merchant, theirs, StatusCode::NOT_FOUND),
        (farm, theirs, StatusCode::NOT_FOUND),
    ] {
        let (status, body) = world
            .call_as(company, "GET", &draft_of(&note.to_string()), None)
            .await;

        assert_eq!(status, expected, "{body}");
    }
}

#[sqlx::test]
async fn an_integration_key_needs_both_permissions_and_its_own_for_the_ticket(pool: PgPool) {
    let world = World::start(pool).await;
    let (note, ticket) = import_with_ticket(&world, 1).await;

    for permission in ["purchase:create", "invoice:read", "invoice_import:create"] {
        let key = world.key(&[permission]).await;

        let (status, body) = world.call_with_key(&key, "GET", &draft_of(&note)).await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{permission} {body}");
        assert_eq!(body["error"]["code"], "forbidden", "{permission}");
    }
    for (permissions, shown) in [
        (vec!["purchase:create", "invoice:read"], Value::Null),
        (
            vec!["purchase:create", "invoice:read", "ticket:read"],
            json!(ticket),
        ),
    ] {
        let key = world.key(&permissions).await;

        let (status, body) = world.call_with_key(&key, "GET", &draft_of(&note)).await;

        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["data"]["ticket_id"], shown);
    }
}
