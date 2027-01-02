//! QA [Backend] #79 B4: a partner without CPF/CNPJ end to end through the whole app
//! router and the real adapters (ADR 0026 B4, D5; spec AC-1, AC-8, AC-10, AC-12,
//! AC-20..AC-22): the issue itself (not only its preview) refuses the buyer and the
//! carrier with nothing written, the same sale issues once both are filled, and another
//! company never sees or exports the partner. Only SEFAZ is faked.

use data_export::{CompanyDataSource, FIRST_PAGE};

use super::e2e_nfe_approval::{Journey, journey, session_call};
use super::*;
use crate::adapters::testing::text_of;

const RECIPIENT_MESSAGE: &str =
    "Não é possível emitir NF-e: o destinatário Maria Compradora está sem CPF/CNPJ.";
const CARRIER_MESSAGE: &str =
    "Não é possível emitir NF-e: o transportador Transportes QA está sem CPF/CNPJ.";

async fn count(journey: &Journey, query: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(query.to_string()))
        .fetch_one(&journey.api.pool)
        .await
        .unwrap()
}

async fn written(journey: &Journey) -> (i64, i64, i64, i64) {
    (
        journey.invoices().await,
        journey.next_number().await,
        count(journey, "SELECT count(*) FROM fiscal.customer_tax_profiles").await,
        count(
            journey,
            "SELECT count(*) FROM outbox.events WHERE event_type <> 'RequestHandled'",
        )
        .await,
    )
}

/// `POST /invoices/issue` (the real issue, not its preview) is refused with the exact
/// message, and nothing is written or sent.
async fn assert_issue_refused(journey: &Journey, code: &str, message: &str) {
    let before = written(journey).await;
    let calls = journey.gateway.calls().len();

    let (status, answer) = session_call(
        journey,
        "POST",
        "/invoices/issue",
        Some(json!({ "sale_id": journey.sale })),
    )
    .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer["error"]["code"], code, "{answer}");
    assert_eq!(answer["error"]["message"], message, "{answer}");
    assert_eq!(written(journey).await, before);
    assert_eq!(journey.gateway.calls().len(), calls);
}

async fn patch_partner(journey: &Journey, partner: &str, body: Value) -> Value {
    let (status, answer) = session_call(
        journey,
        "PATCH",
        &format!("/partners/{partner}"),
        Some(body),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    answer
}

#[sqlx::test]
async fn the_issue_refuses_the_buyer_then_the_carrier_and_issues_once_both_are_filled(
    pool: PgPool,
) {
    let journey = journey(pool, "homologation").await;
    let customer = journey.customer.clone();

    // AC-20/21: the buyer without a document.
    let cleared = patch_partner(&journey, &customer, json!({ "document": null })).await;
    assert!(cleared["data"]["document"].is_null(), "{cleared}");
    assert_issue_refused(&journey, "recipient_incomplete", RECIPIENT_MESSAGE).await;

    // The buyer filled; a carrier without a document on the sale's ticket freight.
    patch_partner(&journey, &customer, json!({ "document": "111.444.777-35" })).await;
    let (status, sale) =
        session_call(&journey, "GET", &format!("/sales/{}", journey.sale), None).await;
    assert_eq!(status, StatusCode::OK, "{sale}");
    let ticket_id = sale["data"]["ticket_id"].as_str().unwrap().to_string();
    let (status, carrier) = session_call(
        &journey,
        "POST",
        "/partners",
        Some(json!({ "name": "Transportes QA", "person_kind": "company", "types": ["carrier"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{carrier}");
    let carrier = carrier["data"]["id"].as_str().unwrap().to_string();
    let (status, freight) = session_call(
        &journey,
        "POST",
        "/freights",
        Some(json!({
            "ticket_id": ticket_id,
            "terms": "cif",
            "carrier_id": carrier,
            "payment": {
                "method": "fixed",
                "rate": 150_000,
                "due_on": (chrono::Utc::now().date_naive() + chrono::TimeDelta::days(15)).to_string()
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{freight}");
    assert_issue_refused(&journey, "carrier_incomplete", CARRIER_MESSAGE).await;

    // AC-22: the carrier filled, the same sale issues (no stale block), with the carrier.
    patch_partner(
        &journey,
        &carrier,
        json!({ "document": "11.444.777/0001-61" }),
    )
    .await;
    let (status, issued) = session_call(
        &journey,
        "POST",
        "/invoices/issue",
        Some(json!({
            "sale_id": journey.sale,
            "vehicles": [{ "plate": "ABC1D23", "uf": "SP" }, { "plate": "DEF4G56", "uf": "SP" }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    let issued = &issued["data"];

    assert_eq!(issued["recipient_document"], "11144477735", "{issued}");
    assert_eq!(journey.invoices().await, 1);
    assert!(!journey.gateway.calls().is_empty());
}

pub(super) async fn second_company(api: &Running, session: &str) -> String {
    let (status, _, body) = api
        .call(
            "POST",
            "/companies",
            Some(session),
            None,
            Some(json!({
                "name": "Fazenda Outra",
                "document": "11.444.777/0001-61",
                "kind": "grain_merchant"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["data"]["id"].as_str().unwrap().to_string()
}

#[sqlx::test]
async fn an_incomplete_partner_is_listed_and_exported_only_in_its_company(pool: PgPool) {
    let api = Running::start(pool).await;
    let session = api.sign_up_and_log_in().await;
    let own = api.company_of(&session).await;
    let other = second_company(&api, &session).await;

    let (status, _, created) = api
        .call(
            "POST",
            "/partners",
            Some(&session),
            Some(&own),
            Some(
                json!({ "name": "Zé Sem CPF", "person_kind": "individual", "types": ["producer"] }),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["data"]["incomplete"], true);
    assert_eq!(
        created["data"]["missing_fields"],
        json!(["document", "phone"])
    );
    let id = created["data"]["id"].as_str().unwrap().to_string();
    // The same name without a document in the other company: never a duplicate.
    let (status, _, twin) = api
        .call(
            "POST",
            "/partners",
            Some(&session),
            Some(&other),
            Some(
                json!({ "name": "Zé Sem CPF", "person_kind": "individual", "types": ["producer"] }),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{twin}");
    let twin = twin["data"]["id"].as_str().unwrap().to_string();

    let (status, _, listed) = api
        .call(
            "GET",
            "/partners?incomplete=true",
            Some(&session),
            Some(&own),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["meta"]["total"], 1, "{listed}");
    assert_eq!(listed["data"][0]["id"], id.as_str());
    let (status, _, complete) = api
        .call(
            "GET",
            "/partners?incomplete=false",
            Some(&session),
            Some(&own),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{complete}");
    assert!(
        complete["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["id"] != id.as_str()),
        "{complete}"
    );

    let (status, _, elsewhere) = api
        .call(
            "GET",
            "/partners?incomplete=true",
            Some(&session),
            Some(&other),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{elsewhere}");
    assert_eq!(elsewhere["meta"]["total"], 1, "{elsewhere}");
    assert_eq!(elsewhere["data"][0]["id"], twin.as_str());
    for (method, body) in [
        ("GET", None),
        ("PATCH", Some(json!({ "name": "Invadido" }))),
    ] {
        let (status, _, answer) = api
            .call(
                method,
                &format!("/partners/{id}"),
                Some(&session),
                Some(&other),
                body,
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {answer}");
    }

    let export = |company: String| {
        let pool = api.pool.clone();
        async move {
            let batch = crate::adapters::PartyCompanyData::new(pool)
                .files(company.parse().unwrap(), FIRST_PAGE)
                .await
                .unwrap();
            text_of(&batch, "companhia/parceiros.csv")
        }
    };
    let own_csv = export(own).await;
    assert!(
        own_csv
            .lines()
            .any(|line| line.starts_with(&format!("{id};Zé Sem CPF;;"))),
        "{own_csv}"
    );
    assert!(!own_csv.contains(&twin), "{own_csv}");
    let other_csv = export(other).await;
    assert!(!other_csv.contains(&id), "{other_csv}");
}

/// The DBA's statement on the merged head, after the app ran every workspace migration
/// from an empty database: every party version is applied and successful, and the last
/// one is the index of the phones. Printed with `--nocapture` for the report.
#[sqlx::test]
async fn the_merged_head_applies_every_party_migration(pool: PgPool) {
    let api = Running::start(pool).await;

    let rows: Vec<(i64, bool)> =
        sqlx::query_as("SELECT version, success FROM party._sqlx_migrations ORDER BY version DESC")
            .fetch_all(&api.pool)
            .await
            .unwrap();

    eprintln!("party._sqlx_migrations ({} rows): {rows:?}", rows.len());
    assert_eq!(rows.first(), Some(&(20270321210000, true)), "{rows:?}");
    assert!(rows.iter().all(|(_, success)| *success), "{rows:?}");
    let in_binary: Vec<i64> = party_migrations();
    let applied: Vec<i64> = rows.iter().map(|(version, _)| *version).collect();
    assert_eq!(applied, in_binary);
}

fn party_migrations() -> Vec<i64> {
    let mut versions: Vec<i64> = std::fs::read_dir(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../crates/party/migrations"
    ))
    .unwrap()
    .filter_map(|entry| {
        let name = entry.unwrap().file_name().into_string().unwrap();
        name.ends_with(".up.sql")
            .then(|| name.split('_').next().unwrap().parse().unwrap())
    })
    .collect();
    versions.sort_unstable_by(|a, b| b.cmp(a));
    versions
}
