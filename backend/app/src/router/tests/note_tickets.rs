//! The scale ticket of a received note through the real router, `weighing`'s own read and a real
//! database (#154, AC-21, AC-38 to AC-40 and AC-48).
#![allow(clippy::unwrap_used)]

use super::fix_invoice_detail_matching::{World, access_key, note_xml_of};
use super::titles_from_notes::{ANA, member};
use super::*;

fn ticket_of(note: &str) -> String {
    format!("/invoices/{note}/ticket")
}

/// An inbound ticket of 29.700 kg weighed on 28/10/2026, straight in the scale's tables.
pub(super) async fn ticket(world: &World, company_id: Uuid) -> Uuid {
    let (scale_id, ticket_id) = (Uuid::now_v7(), Uuid::now_v7());
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
         VALUES ('{scale_id}', '{company_id}', 'Balança 1', '{company_id}', now());
         INSERT INTO weighing.tickets
           (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
            gross_weight_kg, discount_weight_grams, first_weighing_at, second_weighing_at,
            sent_fingerprint, created_at)
         VALUES ('{ticket_id}', '{company_id}', '{scale_id}', '1', '48213', 'inbound', 15000,
                 45000, 300000, '2026-10-28T13:00:00Z', '2026-10-28T13:40:00Z', 'f', now());
         INSERT INTO weighing.ticket_stock (ticket_id, stock_status)
         VALUES ('{ticket_id}', 'awaiting_links');"
    )))
    .execute(&world.api.pool)
    .await
    .unwrap();
    ticket_id
}

/// A company with a received note and a ticket not tied yet.
async fn start(pool: PgPool) -> (World, String, Uuid) {
    let world = World::start(pool).await;
    let key = access_key(91);
    let note = world.import(&key, &note_xml_of(&key, "30000.00", "")).await;
    let ticket = ticket(&world, world.company_id()).await;
    (world, note, ticket)
}

/// Ties the note to `ticket`, or unties it, with the credential given.
async fn change(
    world: &World,
    (header, credential): (&str, &str),
    note: &str,
    ticket: Option<Uuid>,
) -> (StatusCode, Value) {
    let (method, body) = match ticket {
        Some(ticket) => (
            "PUT",
            Body::from(json!({ "ticket_id": ticket }).to_string()),
        ),
        None => ("DELETE", Body::empty()),
    };
    world
        .send(
            Request::builder()
                .method(method)
                .uri(ticket_of(note))
                .header("origin", "https://app.example.com")
                .header("content-type", "application/json")
                .header("x-company-id", &world.company)
                .header(header, credential)
                .body(body)
                .unwrap(),
        )
        .await
}

#[sqlx::test]
async fn a_note_is_tied_to_its_ticket_shown_with_it_found_by_it_and_untied(pool: PgPool) {
    let (world, note, ticket) = start(pool).await;
    let page = format!("/invoices/{note}");
    let expected = json!({
        "id": ticket,
        "code": "48213",
        "day": "2026-10-28",
        "weight_kg": "29700",
        "inbound": true,
        "removed": false
    });

    let (tied, answer) = world
        .call(
            "PUT",
            &ticket_of(&note),
            Some(json!({ "ticket_id": ticket })),
        )
        .await;
    let (_, shown) = world.call("GET", &page, None).await;
    let (_, found) = world
        .call("GET", &format!("/invoices?ticket_id={ticket}"), None)
        .await;
    let (_, others) = world
        .call(
            "GET",
            &format!("/invoices?ticket_id={}", Uuid::now_v7()),
            None,
        )
        .await;
    sqlx::query("UPDATE weighing.tickets SET deleted_at = now()")
        .execute(&world.api.pool)
        .await
        .unwrap();
    let (_, removed) = world.call("GET", &page, None).await;
    let (untied, _) = world.call("DELETE", &ticket_of(&note), None).await;
    let (_, free) = world.call("GET", &page, None).await;

    assert_eq!(tied, StatusCode::OK, "{answer}");
    assert_eq!(answer, json!({ "data": expected }));
    assert_eq!(shown["data"]["ticket"], expected, "{shown}");
    assert_eq!(found["meta"]["total"], 1, "{found}");
    assert_eq!(found["data"][0]["id"], note.as_str());
    assert_eq!(others["meta"]["total"], 0, "{others}");
    assert_eq!(
        removed["data"]["ticket"],
        json!({
            "id": ticket, "code": "48213", "day": null, "weight_kg": null, "inbound": null,
            "removed": true
        }),
        "{removed}"
    );
    assert_eq!(untied, StatusCode::NO_CONTENT);
    assert_eq!(free["data"]["ticket"], Value::Null, "{free}");
}

#[sqlx::test]
async fn who_undoes_a_ticket_is_told_of_its_note(pool: PgPool) {
    let (world, note, ticket) = start(pool).await;
    let links = format!("/tickets/{ticket}/links");
    let ana = member(&world, ANA, &["ticket:read"]).await;
    let tie = json!({ "ticket_id": ticket });
    let expected = |number: Value| json!([{ "kind": "nfe", "reference": number, "record_id": note, "detail": null }]);

    let (_, before) = world.call("GET", &links, None).await;
    let (tied, answer) = world
        .call("PUT", &ticket_of(&note), Some(tie.clone()))
        .await;
    let (_, told) = world.call("GET", &links, None).await;
    let (_, _, bare) = world
        .api
        .call("GET", &links, Some(&ana.token), Some(&world.company), None)
        .await;
    let (untied, _) = world.call("DELETE", &ticket_of(&note), None).await;
    let (_, free) = world.call("GET", &links, None).await;
    let (again, _) = world.call("PUT", &ticket_of(&note), Some(tie)).await;
    sqlx::query("UPDATE fiscal.invoices SET deleted_at = now()")
        .execute(&world.api.pool)
        .await
        .unwrap();
    let (_, removed) = world.call("GET", &links, None).await;

    assert_eq!(before["data"], json!([]), "{before}");
    assert_eq!(tied, StatusCode::OK, "{answer}");
    assert_eq!(told["data"], expected(json!("91")), "{told}");
    assert_eq!(bare["data"], expected(Value::Null), "{bare}");
    assert_eq!(untied, StatusCode::NO_CONTENT);
    assert_eq!(free["data"], json!([]), "{free}");
    assert_eq!(again, StatusCode::OK);
    assert_eq!(removed["data"], json!([]), "{removed}");
}

#[sqlx::test]
async fn a_farm_has_no_ticket_to_tie_nor_to_untie(pool: PgPool) {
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

    for (company, untied) in [
        (world.company.as_str(), StatusCode::NO_CONTENT),
        (farm, StatusCode::NOT_FOUND),
    ] {
        let note = Uuid::now_v7();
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

        let (status, body) = world
            .call_as(company, "DELETE", &ticket_of(&note.to_string()), None)
            .await;

        assert_eq!(status, untied, "{company} {body}");
    }
}

#[sqlx::test]
async fn an_integration_key_needs_both_permissions(pool: PgPool) {
    let (world, note, ticket) = start(pool).await;

    for permission in ["invoice:update", "ticket:read", "invoice_import:create"] {
        let key = world.key(&[permission]).await;
        for ticket in [Some(ticket), None] {
            let (status, body) = change(&world, ("authorization", &key), &note, ticket).await;

            assert_eq!(status, StatusCode::FORBIDDEN, "{permission} {body}");
            assert_eq!(body["error"]["code"], "forbidden", "{permission}");
        }
    }
    let key = world.key(&["invoice:update", "ticket:read"]).await;

    let (tied, body) = change(&world, ("authorization", &key), &note, Some(ticket)).await;
    let (untied, _) = change(&world, ("authorization", &key), &note, None).await;

    assert_eq!(tied, StatusCode::OK, "{body}");
    assert_eq!(untied, StatusCode::NO_CONTENT);
}

#[sqlx::test]
async fn a_ticket_of_another_company_is_not_found_and_an_unknown_field_is_refused(pool: PgPool) {
    let (world, note, ours) = start(pool).await;
    let theirs = ticket(&world, Uuid::now_v7()).await;

    let (missing, answer) = world
        .call(
            "PUT",
            &ticket_of(&note),
            Some(json!({ "ticket_id": theirs })),
        )
        .await;
    let (malformed, refused) = world
        .call(
            "PUT",
            &ticket_of(&note),
            Some(json!({ "ticket_id": ours, "code": "48213" })),
        )
        .await;

    assert_eq!(missing, StatusCode::NOT_FOUND, "{answer}");
    assert_eq!(answer["error"]["code"], "not_found");
    assert_eq!(malformed, StatusCode::BAD_REQUEST, "{refused}");
}

#[sqlx::test]
async fn the_history_names_the_member_who_tied_the_note(pool: PgPool) {
    let (world, note, ticket) = start(pool).await;
    let ana = member(&world, ANA, &["invoice:update", "ticket:read"]).await;

    let (status, body) = change(
        &world,
        ("cookie", &format!("session={}", ana.token)),
        &note,
        Some(ticket),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    world.api.dispatcher.deliver_pending().await;
    let (_, history) = world
        .call(
            "GET",
            &format!("/change-records?entity_id={note}&action=fiscal.invoice.tie_ticket"),
            None,
        )
        .await;

    assert_eq!(history["meta"]["total"], 1, "{history}");
    let record = &history["data"][0];
    assert_eq!(record["actor_id"], ana.id.to_string());
    assert_eq!(record["before"], Value::Null);
    assert_eq!(
        record["after"],
        json!({ "ticket_id": ticket, "scale_code": "48213" })
    );
}
