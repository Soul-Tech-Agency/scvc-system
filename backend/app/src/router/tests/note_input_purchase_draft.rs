//! What a supplier's note fills in the purchase of supplies, through the real router, the other
//! modules' own reads and a real database (#184, AC-1, AC-3 to AC-5, AC-10, AC-12, AC-14, AC-18
//! and AC-19).
#![allow(clippy::unwrap_used)]

use super::fix_invoice_detail_matching::{World, access_key, note_xml_of};
use super::note_tickets::ticket;
use super::*;

/// 10 TON at R$ 2.500,00 and two duplicatas.
const FERTILIZER: &str = r#"<det nItem="1"><prod><cProd>7</cProd><xProd>FERTILIZANTE 04-14-08</xProd><NCM>31052000</NCM><CFOP>5101</CFOP><uCom>TON</uCom><qCom>10.0000</qCom><vUnCom>2500.0000000000</vUnCom><vProd>25000.00</vProd><uTrib>TON</uTrib><qTrib>10.0000</qTrib></prod></det><cobr><dup><nDup>001</nDup><dVenc>2026-12-12</dVenc><vDup>12500.00</vDup></dup><dup><nDup>002</nDup><dVenc>2027-01-12</dVenc><vDup>12500.00</vDup></dup></cobr>"#;
const SALE: u32 = 1234;

fn draft_of(note: &str) -> String {
    format!("/invoices/{note}/input-purchase-draft")
}

async fn import(world: &World, number: u32) -> String {
    let key = access_key(number);
    world
        .import(&key, &note_xml_of(&key, "25000.00", FERTILIZER))
        .await
}

/// Opens the draft and answers the code of its refusal.
async fn refused(world: &World, note: &str) -> Value {
    let (status, body) = world.call("GET", &draft_of(note), None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    body["error"].clone()
}

async fn link(world: &World, note: &str, operation: &str, id: Uuid) {
    let (status, body) = world
        .call(
            "PATCH",
            &format!("/invoices/{note}"),
            Some(json!({ "operation": operation, "operation_id": id })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[sqlx::test]
async fn a_note_fills_the_purchase_of_supplies_and_nothing_is_written(pool: PgPool) {
    let world = World::start(pool).await;
    let supplier = world.supplier().await;
    let (status, product) = world
        .call(
            "POST",
            "/products",
            Some(json!({ "name": "Fertilizante 04-14-08", "category": "fertilizer", "subcategory": "npk_formulated", "unit": "kilogram" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{product}");
    let product = product["data"]["id"].as_str().unwrap();
    let (status, taxes) = world
        .call(
            "PATCH",
            &format!("/product-taxes/{product}"),
            Some(json!({ "ncm": "31052000" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{taxes}");
    let note = import(&world, 5120).await;
    let page = format!("/invoices/{note}");
    let (_, before) = world.call("GET", &page, None).await;

    let (status, draft) = world.call("GET", &draft_of(&note), None).await;

    let (_, after) = world.call("GET", &page, None).await;
    let purchases: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.input_purchases")
        .fetch_one(&world.api.pool)
        .await
        .unwrap();
    assert_eq!(status, StatusCode::OK, "{draft}");
    assert_eq!(
        draft["data"],
        json!({
            "note": {
                "id": note,
                "number": "5120",
                "issued_on": "2026-10-01",
                "issued_at": "2026-10-01T13:30:00Z",
                "total": 2_500_000,
                "nature": null,
                "source": "xml",
                "signature": before["data"]["signature"],
                "late": false
            },
            "issuer_name": "AGROPECUARIA SAO JOAO LTDA",
            "supplier": { "id": supplier, "name": "Agropecuária São João" },
            "items_state": "read",
            "items": [{
                "description": "FERTILIZANTE 04-14-08",
                "ncm": "31052000",
                "unit": "TON",
                "quantity": "10",
                "unit_price": "2500",
                "is_grain": false,
                "product": { "id": product, "name": "Fertilizante 04-14-08", "unit": "kilogram" },
                "quantities": { "kilogram": 10_000_000, "liter": null, "unit": null },
                "cost": 2_500_000
            }],
            "installments": [
                { "due_on": "2026-12-12", "amount": 1_250_000 },
                { "due_on": "2027-01-12", "amount": 1_250_000 }
            ],
            "future_delivery": null,
            "trips_in_purchases": []
        })
    );
    assert_eq!(after, before);
    assert_eq!(purchases, 0);
}

#[sqlx::test]
async fn a_note_whose_xml_is_gone_keeps_its_installments(pool: PgPool) {
    let world = World::start(pool).await;
    let note = import(&world, 1).await;
    sqlx::query("DELETE FROM fiscal.invoice_files WHERE invoice_id = $1")
        .bind(note.parse::<Uuid>().unwrap())
        .execute(&world.api.pool)
        .await
        .unwrap();

    let (status, draft) = world.call("GET", &draft_of(&note), None).await;

    assert_eq!(status, StatusCode::OK, "{draft}");
    assert_eq!(draft["data"]["items_state"], "none");
    assert_eq!(
        draft["data"]["installments"],
        json!([
            { "due_on": "2026-12-12", "amount": 1_250_000 },
            { "due_on": "2027-01-12", "amount": 1_250_000 }
        ])
    );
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

    let error = refused(&world, &note).await;
    let (opened, draft) = world.call("GET", &draft_of(&late), None).await;

    assert_eq!(error["code"], "period_closed");
    assert_eq!(error["month"], "2026-10");
    assert_eq!(opened, StatusCode::OK, "{draft}");
    assert_eq!(draft["data"]["note"]["late"], true);
}

#[sqlx::test]
async fn a_purchase_in_force_holds_the_note_and_a_canceled_one_frees_it(pool: PgPool) {
    let world = World::start(pool).await;
    let supplier = world.supplier().await;
    let (of_grain, of_supplies) = (import(&world, 1).await, import(&world, 2).await);
    let grain = world.purchase().await;
    link(&world, &of_grain, "purchase", grain).await;
    let supplies = world.input_purchase(world.company_id(), supplier).await;
    link(&world, &of_supplies, "input_purchase", supplies).await;

    let by_grain = refused(&world, &of_grain).await;
    let by_supplies = refused(&world, &of_supplies).await;
    sqlx::query("UPDATE finance.input_purchases SET status = 'canceled' WHERE id = $1")
        .bind(supplies)
        .execute(&world.api.pool)
        .await
        .unwrap();
    let (status, body) = world.call("GET", &draft_of(&of_supplies), None).await;

    assert_eq!(by_grain["code"], "invoice_has_purchase");
    assert_eq!(by_grain["purchase_id"], grain.to_string());
    assert_eq!(by_supplies["code"], "invoice_has_purchase");
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[sqlx::test]
async fn a_note_with_a_ticket_says_where_to_take_it_out(pool: PgPool) {
    let world = World::start(pool).await;
    let note = import(&world, 1).await;
    let ticket = ticket(&world, world.company_id()).await;
    let (status, tied) = world
        .call(
            "PUT",
            &format!("/invoices/{note}/ticket"),
            Some(json!({ "ticket_id": ticket })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{tied}");

    let error = refused(&world, &note).await;

    assert_eq!(error["code"], "invoice_has_ticket");
    assert_eq!(error["ticket_id"], ticket.to_string());
    let key = world.key(&["input_purchase:create", "invoice:read"]).await;
    let (_, untold) = world.call_with_key(&key, "GET", &draft_of(&note)).await;
    assert_eq!(
        untold,
        json!({ "error": { "code": "invoice_has_ticket", "message": "Esta nota está ligada a um ticket da balança, que já dá entrada da carga no estoque. Para registrar a compra, tire o ticket do estoque (na página dele, “Desfazer lançamento”) e desligue a nota dele (na página da nota, “Mais ações” e “Desligar do ticket”)." } })
    );
    assert_eq!(
        error["message"],
        "Esta nota está ligada ao ticket 48213, que já dá entrada da carga no estoque. Para registrar a compra, tire o ticket do estoque (na página dele, “Desfazer lançamento”) e desligue a nota dele (na página da nota, “Mais ações” e “Desligar do ticket”)."
    );

    sqlx::query("UPDATE weighing.tickets SET deleted_at = now()")
        .execute(&world.api.pool)
        .await
        .unwrap();
    assert_eq!(
        refused(&world, &note).await,
        json!({ "code": "invoice_has_ticket", "message": "Esta nota está ligada ao ticket 48213, que foi excluído. Para registrar a compra, desligue a nota dele (na página da nota, “Mais ações” e “Desligar do ticket”)." })
    );
}

#[sqlx::test]
async fn a_trip_is_refused_while_its_sale_is_in_a_purchase(pool: PgPool) {
    let world = World::start(pool).await;
    let supplier = world.supplier().await;
    let sale_key = access_key(SALE);
    let whole = note_xml_of(&sale_key, "25000.00", &FERTILIZER.replace("5101", "5922"));
    let trip_key = access_key(1301);
    let named = format!(
        "<finNFe>1</finNFe><NFref><refNFe>{}</refNFe></NFref></ide>",
        sale_key.as_str()
    );
    let trip = String::from_utf8(note_xml_of(
        &trip_key,
        "5000.00",
        &FERTILIZER.replace("5101", "5117"),
    ))
    .unwrap()
    .replace("</ide>", &named);
    let trip = world.import(&trip_key, trip.as_bytes()).await;
    let (alone, before) = world.call("GET", &draft_of(&trip), None).await;
    let sale = world.import(&sale_key, &whole).await;
    let (opened, of_sale) = world.call("GET", &draft_of(&sale), None).await;
    let purchase = world.input_purchase(world.company_id(), supplier).await;
    link(&world, &sale, "input_purchase", purchase).await;

    let error = refused(&world, &trip).await;

    assert_eq!(alone, StatusCode::OK, "{before}");
    assert_eq!(before["data"]["future_delivery"], "trip");
    assert_eq!(opened, StatusCode::OK, "{of_sale}");
    assert_eq!(of_sale["data"]["future_delivery"], "invoice");
    assert_eq!(error["code"], "invoice_sale_has_purchase");
}

#[sqlx::test]
async fn a_farm_opens_its_own_note_and_never_another_companys(pool: PgPool) {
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
        (farm, theirs, StatusCode::OK),
        (merchant, theirs, StatusCode::NOT_FOUND),
        (farm, ours, StatusCode::NOT_FOUND),
    ] {
        let (status, body) = world
            .call_as(company, "GET", &draft_of(&note.to_string()), None)
            .await;

        assert_eq!(status, expected, "{body}");
    }
}

#[sqlx::test]
async fn an_integration_key_needs_both_permissions(pool: PgPool) {
    let world = World::start(pool).await;
    let note = import(&world, 1).await;

    for (permissions, expected) in [
        (vec!["input_purchase:create"], StatusCode::FORBIDDEN),
        (vec!["invoice:read"], StatusCode::FORBIDDEN),
        (
            vec!["purchase:create", "invoice:read"],
            StatusCode::FORBIDDEN,
        ),
        (
            vec!["input_purchase:create", "invoice:read"],
            StatusCode::OK,
        ),
    ] {
        let key = world.key(&permissions).await;

        let (status, body) = world.call_with_key(&key, "GET", &draft_of(&note)).await;

        assert_eq!(status, expected, "{permissions:?} {body}");
    }
}
