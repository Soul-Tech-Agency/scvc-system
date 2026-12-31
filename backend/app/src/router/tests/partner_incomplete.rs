//! #79 (ADR 0026, B4): a partner without CPF/CNPJ through the real adapters and the whole
//! app router. Party hands `None` (never drops the partner), fiscal refuses the NF-e for the
//! buyer or the carrier before anything is written, and the readers that only need a name or
//! show the document (invoice labels, the MCP employee list and gate, the staff employee,
//! the company export) keep working. Only SEFAZ is faked.

use data_export::{CompanyDataSource, FIRST_PAGE};

use super::e2e_nfe_approval::{Journey, journey, journey_in, session_call};
use super::*;
use crate::adapters::testing::text_of;

const RECIPIENT_MESSAGE: &str =
    "Não é possível emitir NF-e: o destinatário Maria Compradora está sem CPF/CNPJ.";
const CARRIER_MESSAGE: &str =
    "Não é possível emitir NF-e: o transportador Transportadora Sem Documento está sem CPF/CNPJ.";

async fn clear_document(journey: &Journey, partner: &str, body: Value) -> Value {
    let (status, answer) = session_call(
        journey,
        "PATCH",
        &format!("/partners/{partner}"),
        Some(body),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(answer["data"]["document"].is_null(), "{answer}");
    assert_eq!(answer["data"]["incomplete"], true, "{answer}");
    answer
}

async fn tax_profiles(journey: &Journey) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM fiscal.customer_tax_profiles")
        .fetch_one(&journey.api.pool)
        .await
        .unwrap()
}

async fn outbox_events(journey: &Journey) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM outbox.events WHERE event_type <> 'RequestHandled'")
        .fetch_one(&journey.api.pool)
        .await
        .unwrap()
}

/// Previews the issue of the journey's sale and asserts the 422 refusal and that nothing
/// was written: no invoice row, no number reserved, no tax profile, no outbox event besides the request log (so no audit record of a change)
/// and no call to SEFAZ.
async fn assert_preview_refused(journey: &Journey, code: &str, message: &str) {
    let number = journey.next_number().await;
    let profiles = tax_profiles(journey).await;
    let audit = outbox_events(journey).await;

    let (status, answer) = session_call(
        journey,
        "POST",
        "/invoices/issue/preview",
        Some(json!({ "sale_id": journey.sale })),
    )
    .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer["error"]["code"], code, "{answer}");
    assert_eq!(answer["error"]["message"], message, "{answer}");
    assert_eq!(journey.invoices().await, 0);
    assert_eq!(journey.next_number().await, number);
    assert_eq!(tax_profiles(journey).await, profiles);
    assert_eq!(outbox_events(journey).await, audit);
    assert!(
        journey.gateway.calls().is_empty(),
        "{:?}",
        journey.gateway.calls()
    );
}

#[sqlx::test]
async fn the_issue_preview_refuses_a_buyer_without_a_document_and_writes_nothing(pool: PgPool) {
    let journey = journey(pool, "homologation").await;
    let customer = journey.customer.clone();
    clear_document(&journey, &customer, json!({ "document": null })).await;

    assert_preview_refused(&journey, "recipient_incomplete", RECIPIENT_MESSAGE).await;
}

#[sqlx::test]
async fn the_issue_preview_refuses_a_carrier_without_a_document_and_writes_nothing(pool: PgPool) {
    let journey = journey(pool, "homologation").await;
    let (status, sale) =
        session_call(&journey, "GET", &format!("/sales/{}", journey.sale), None).await;
    assert_eq!(status, StatusCode::OK, "{sale}");
    let ticket_id = sale["data"]["ticket_id"].as_str().unwrap().to_string();
    let (status, carrier) = session_call(
        &journey,
        "POST",
        "/partners",
        Some(json!({
            "name": "Transportadora Sem Documento",
            "person_kind": "company",
            "types": ["carrier"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{carrier}");
    assert!(carrier["data"]["document"].is_null(), "{carrier}");
    let (status, freight) = session_call(
        &journey,
        "POST",
        "/freights",
        Some(json!({
            "ticket_id": ticket_id,
            "terms": "cif",
            "carrier_id": carrier["data"]["id"],
            "payment": {
                "method": "fixed",
                "rate": 150_000,
                "due_on": (chrono::Utc::now().date_naive() + chrono::TimeDelta::days(15)).to_string()
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{freight}");

    assert_preview_refused(&journey, "carrier_incomplete", CARRIER_MESSAGE).await;
}

#[sqlx::test]
async fn a_partner_without_a_document_reads_in_invoice_labels_the_employee_gate_and_the_export(
    pool: PgPool,
) {
    let journey = journey_in(
        pool,
        "homologation",
        "partners_titles",
        fiscal::FakeNfeGateway::authorizing(),
    )
    .await;
    let issued = journey.issue_on_the_screen().await;
    let invoice = issued["id"].as_str().unwrap().to_string();
    let customer = journey.customer.clone();
    clear_document(
        &journey,
        &customer,
        json!({ "document": null, "types": ["customer", "employee"] }),
    )
    .await;

    let (status, list) = session_call(&journey, "GET", "/invoices", None).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let item = list["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == invoice.as_str())
        .unwrap_or_else(|| panic!("{list}"));
    assert_eq!(item["recipient_name"], "Maria Compradora", "{item}");
    assert_eq!(item["recipient_document"], "11144477735", "{item}");
    let (status, detail) =
        session_call(&journey, "GET", &format!("/invoices/{invoice}"), None).await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(
        detail["data"]["recipient_name"], "Maria Compradora",
        "{detail}"
    );
    assert_eq!(
        detail["data"]["recipient_document"], "11144477735",
        "{detail}"
    );

    let (status, employees) = mcp_get(
        &journey.api.router,
        "/assistant/employees",
        &journey.access,
        Some(MCP_SECRET),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{employees}");
    assert_eq!(
        employees["data"],
        json!([
            { "id": customer, "name": "Maria Compradora", "document": null },
            { "id": customer, "name": "Maria Compradora", "document": "11144477735" }
        ])
    );
    let (status, answer) = send_with_another_item_s_confirmation(
        &journey.api,
        &journey.access,
        "PATCH",
        &format!("/partners/{customer}"),
        json!({ "phone": "(14) 97777-6666" }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");

    let company_id: Uuid = journey.company.parse().unwrap();
    let batch = crate::adapters::PartyCompanyData::new(journey.api.pool.clone())
        .files(company_id, FIRST_PAGE)
        .await
        .unwrap();
    let partners = text_of(&batch, "companhia/parceiros.csv");
    assert!(
        partners
            .lines()
            .any(|line| line.starts_with(&format!("{customer};Maria Compradora;;"))),
        "{partners}"
    );
}

#[sqlx::test]
async fn an_employee_whose_partner_has_no_document_reads_with_a_null_partner_document(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let session = api.sign_up_and_log_in().await;
    let company = api.company_of(&session).await;
    let (status, _, partner) = api
        .call(
            "POST",
            "/partners",
            Some(&session),
            Some(&company),
            Some(json!({
                "name": "Zé Sem Documento",
                "person_kind": "individual",
                "types": ["employee"]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{partner}");
    assert_eq!(
        partner["data"]["missing_fields"],
        json!(["document", "phone"]),
        "{partner}"
    );
    let (status, _, employee) = api
        .call(
            "POST",
            "/employees",
            Some(&session),
            Some(&company),
            Some(json!({
                "partner_id": partner["data"]["id"],
                "kind": "day_laborer",
                "job_title": "Operador de secador",
                "admitted_on": "2026-01-05"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{employee}");
    let id = employee["data"]["id"].as_str().unwrap();

    let (status, _, read) = api
        .call(
            "GET",
            &format!("/employees/{id}"),
            Some(&session),
            Some(&company),
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{read}");
    assert_eq!(read["data"]["partner_name"], "Zé Sem Documento", "{read}");
    assert!(read["data"]["partner_document"].is_null(), "{read}");
}
