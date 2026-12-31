//! QA [Backend] (Esteio) of payroll PA-1 (ADR 0017, brief 1114bt): the module mounted in the app,
//! end to end over HTTP with real sessions, integration keys and the real staff / farming /
//! finance / party data behind payroll's ports.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::events::Event as _;

use super::*;

const PR: &str = "payroll:read";

fn this_month() -> NaiveDate {
    Utc::now()
        .with_timezone(&Sao_Paulo)
        .date_naive()
        .with_day(1)
        .unwrap()
}
const PC: &str = "payroll:create";
const PU: &str = "payroll:update";
const PS: &str = "payroll_summary:read";
const EM: &str = "employee:read";
const TR: &str = "title:read";
const BOUNDARY: &str = "qa-payroll-pa1";
const PDF: &[u8] = b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n";

async fn second_company(api: &Running, token: &str) -> String {
    let (status, _, second) = api
        .call(
            "POST",
            "/companies",
            Some(token),
            None,
            Some(json!({
                "name": "Fazenda Santa Rita",
                "document": "11.444.777/0001-61",
                "kind": "farm"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{second}");
    second["data"]["id"].as_str().unwrap().to_string()
}

async fn multipart(
    api: &Running,
    path: &str,
    credential: &str,
    company: &str,
    fields: &[(&str, &str)],
    file: (&str, &str, &[u8]),
) -> (StatusCode, Value) {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    let (name, content_type, bytes) = file;
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
        .header("origin", "https://app.example.com")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .header("x-company-id", company);
    builder = if credential.starts_with("Bearer ") {
        builder.header("authorization", credential)
    } else {
        builder.header("cookie", format!("session={credential}"))
    };
    let response = api
        .router
        .clone()
        .oneshot(builder.body(Body::from(body)).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

// ---------------------------------------------------------------- the permission matrix

#[derive(Clone, Copy, Debug)]
enum Rule {
    Read,
    SummaryOrRead,
    CostCenterList,
    Create,
    Update,
    CreateWithTitles,
    UpdateWithTitles,
    ReadWithTitles,
}

fn allows(rule: Rule, held: &[&str]) -> bool {
    let has = |permission: &str| held.contains(&permission);
    match rule {
        Rule::Read => has(PR),
        Rule::SummaryOrRead => has(PS) || has(PR),
        Rule::CostCenterList => has(PS) || has(PR) || has(EM),
        Rule::Create => has(PR) && has(PC),
        Rule::Update => has(PR) && has(PU),
        Rule::ReadWithTitles => has(PR) && has(TR),
        Rule::CreateWithTitles => has(PR) && has(PC) && has(TR),
        // The guide is loaded first: an unknown guide is 404 before the titles are looked at.
        Rule::UpdateWithTitles => has(PR) && has(PU),
    }
}

enum Call {
    Json(&'static str, String, Option<Value>),
    Form(
        String,
        Vec<(&'static str, &'static str)>,
        (&'static str, &'static str, &'static [u8]),
    ),
}

/// One line per OpenAPI operation of `/payroll`: operation id, the use case's permission rule, and a
/// well-formed request (the body is extracted before the use case checks the permission).
fn operations(n: u32) -> Vec<(&'static str, Rule, Call)> {
    let id = Uuid::now_v7();
    let other = Uuid::now_v7();
    let rates = json!({
        "employer_type": "rural_individual", "tax_regime": "rural_individual", "fpas": "604",
        "employer_inss_rate": 0, "rat_rate": 0, "fap_factor": 10000, "fgts_rate": 800,
        "fgts_rounding": "truncate", "inss_substitution": "funrural",
        "third_parties": [{ "entity": "salario_educacao", "rate": 250 }], "notes": null
    });
    let mut profile = rates.clone();
    profile["valid_from"] = json!(format!("{}-01-01", 2030 + n));
    let zero = json!({ "earnings": 0, "deductions": 0, "net": 0 });
    let rubric = json!({
        "code": format!("Q{n}"), "description": "Rubrica QA", "nature": "earning", "in_inss_base": true,
        "in_fgts_base": true, "in_irrf_base": true, "management_category": "other", "in_provision_average": false
    });
    let titled = json!([{ "title_id": other, "role": "personnel" }]);
    let get = |path: String| Call::Json("GET", path, None);
    let post = |path: String, body: Value| Call::Json("POST", path, Some(body));
    let patch = |path: String, body: Value| Call::Json("PATCH", path, Some(body));
    let delete = |path: String| Call::Json("DELETE", path, None);
    vec![
        (
            "payroll_allocation_list",
            Rule::Read,
            get("/payroll/allocations?competence=2026-10-01".into()),
        ),
        (
            "payroll_allocation_bulk",
            Rule::Create,
            post(
                "/payroll/allocations/bulk".into(),
                json!({ "employee_ids": [id], "scope": "month", "valid_from": "2026-10-01", "lines": [] }),
            ),
        ),
        (
            "payroll_allocation_set",
            Rule::Create,
            Call::Json(
                "PUT",
                format!("/payroll/allocations/{id}"),
                Some(json!({ "scope": "month", "valid_from": "2026-10-01", "lines": [] })),
            ),
        ),
        (
            "payroll_allocation_clear_month",
            Rule::Create,
            delete(format!("/payroll/allocations/{id}/months/2026-10-01")),
        ),
        (
            "payroll_charge_profile_list",
            Rule::SummaryOrRead,
            get("/payroll/charge-profiles".into()),
        ),
        (
            "payroll_charge_profile_create",
            Rule::Create,
            post("/payroll/charge-profiles".into(), profile),
        ),
        (
            "payroll_charge_profile_supersede",
            Rule::Update,
            patch(format!("/payroll/charge-profiles/{id}"), rates),
        ),
        (
            "payroll_charge_profile_confirm",
            Rule::Update,
            Call::Json(
                "POST",
                format!("/payroll/charge-profiles/{id}/confirm"),
                None,
            ),
        ),
        (
            "payroll_charges_get",
            Rule::SummaryOrRead,
            get("/payroll/charges?competence=2026-10-01".into()),
        ),
        (
            "payroll_cost_center_list",
            Rule::CostCenterList,
            get("/payroll/cost-centers".into()),
        ),
        (
            "payroll_cost_center_report",
            Rule::Read,
            get("/payroll/reports/cost-centers?competence=2026-10-01".into()),
        ),
        (
            "payroll_cost_center_register",
            Rule::Create,
            post(
                "/payroll/cost-centers".into(),
                json!({ "kind": "silo", "name": format!("Silo QA {n}") }),
            ),
        ),
        (
            "payroll_cost_center_remove",
            Rule::Update,
            delete(format!("/payroll/cost-centers/{id}")),
        ),
        (
            "payroll_cost_center_update",
            Rule::Update,
            patch(
                format!("/payroll/cost-centers/{id}"),
                json!({ "version": 1, "name": "Novo" }),
            ),
        ),
        (
            "payroll_document_file",
            Rule::Read,
            get(format!("/payroll/documents/{id}/file")),
        ),
        (
            "payroll_guide_link",
            Rule::CreateWithTitles,
            post(
                "/payroll/guides".into(),
                json!({ "competence": "2026-10-01", "guide_kind": "other", "titles": titled.clone() }),
            ),
        ),
        (
            "payroll_guide_payables",
            Rule::ReadWithTitles,
            get("/payroll/guides/payables?competence=2026-10-01".into()),
        ),
        (
            "payroll_guide_unlink",
            Rule::Update,
            delete(format!("/payroll/guides/{id}?version=1")),
        ),
        (
            "payroll_guide_update",
            Rule::UpdateWithTitles,
            patch(
                format!("/payroll/guides/{id}"),
                json!({ "version": 1, "titles": titled }),
            ),
        ),
        (
            "payroll_import_template",
            Rule::Create,
            get("/payroll/import-template?format=csv".into()),
        ),
        (
            "payroll_import_validate",
            Rule::Create,
            Call::Form(
                "/payroll/imports".into(),
                vec![("competence", "2026-10-01"), ("run_type", "monthly")],
                ("f.csv", "text/csv", b"cpf\n1\n"),
            ),
        ),
        (
            "payroll_import_commit",
            Rule::Create,
            post(
                format!("/payroll/imports/{id}/commit"),
                json!({ "reported": zero.clone() }),
            ),
        ),
        (
            "payroll_import_problems",
            Rule::Create,
            get(format!("/payroll/imports/{id}/problems")),
        ),
        (
            "payroll_provision_opening_list",
            Rule::Read,
            get("/payroll/provision-openings".into()),
        ),
        (
            "payroll_provision_opening_set",
            Rule::Create,
            post(
                "/payroll/provision-openings".into(),
                json!({ "employee_id": id, "kind": "vacation_due", "as_of": "2026-10-01", "amount": 1 }),
            ),
        ),
        (
            "payroll_provision_opening_update",
            Rule::Update,
            patch(
                format!("/payroll/provision-openings/{id}"),
                json!({ "amount": 2 }),
            ),
        ),
        (
            "payroll_provision_list",
            Rule::Read,
            get("/payroll/provisions?competence=2026-10-01".into()),
        ),
        (
            "payroll_provision_statement",
            Rule::Read,
            get(format!(
                "/payroll/provisions/{id}?from=2026-01-01&to=2026-10-01"
            )),
        ),
        (
            "payroll_reconciliation_get",
            Rule::Read,
            get("/payroll/reconciliation?competence=2026-10-01&run_type=monthly".into()),
        ),
        (
            "payroll_revenue_code_list",
            Rule::Read,
            get("/payroll/revenue-codes".into()),
        ),
        (
            "payroll_revenue_code_register",
            Rule::Create,
            post(
                "/payroll/revenue-codes".into(),
                json!({ "code": format!("{}", 5000 + n), "description": "QA", "component": "fgts" }),
            ),
        ),
        (
            "payroll_revenue_code_update",
            Rule::Update,
            patch(
                format!("/payroll/revenue-codes/{id}"),
                json!({ "version": 1, "description": "QA", "component": "fgts" }),
            ),
        ),
        (
            "payroll_rubric_list",
            Rule::Read,
            get("/payroll/rubrics".into()),
        ),
        (
            "payroll_rubric_register",
            Rule::Create,
            post("/payroll/rubrics".into(), rubric),
        ),
        (
            "payroll_rubric_update",
            Rule::Update,
            patch(
                format!("/payroll/rubrics/{id}"),
                json!({
            "version": 1, "description": "x", "nature": "earning", "in_inss_base": true,
            "in_fgts_base": true, "in_irrf_base": true, "management_category": "other", "in_provision_average": false }),
            ),
        ),
        (
            "payroll_rubric_deactivate",
            Rule::Update,
            post(
                format!("/payroll/rubrics/{id}/deactivate"),
                json!({ "version": 1 }),
            ),
        ),
        (
            "payroll_rubric_reactivate",
            Rule::Update,
            post(
                format!("/payroll/rubrics/{id}/reactivate"),
                json!({ "version": 1 }),
            ),
        ),
        ("payroll_run_list", Rule::Read, get("/payroll/runs".into())),
        (
            "payroll_run_record",
            Rule::Create,
            post(
                "/payroll/runs".into(),
                json!({
            "competence": format!("20{:02}-{:02}-01", 10 + n / 12, (n % 12) + 1), "run_type": "monthly",
            "reported": zero.clone(), "employees": [] }),
            ),
        ),
        (
            "payroll_run_draft_defaults",
            Rule::Create,
            get("/payroll/runs/draft-defaults?competence=2026-10-01&run_type=monthly".into()),
        ),
        (
            "payroll_run_get",
            Rule::Read,
            get(format!("/payroll/runs/{id}")),
        ),
        (
            "payroll_run_document_attach",
            Rule::Create,
            Call::Form(
                format!("/payroll/runs/{id}/documents"),
                vec![],
                ("a.pdf", "application/pdf", PDF),
            ),
        ),
        (
            "payroll_run_document_detach",
            Rule::Update,
            delete(format!("/payroll/runs/{id}/documents/{other}")),
        ),
        (
            "payroll_run_reverse",
            Rule::Create,
            post(
                format!("/payroll/runs/{id}/reverse"),
                json!({ "base_number": 1, "reason": "x" }),
            ),
        ),
        (
            "payroll_run_versions",
            Rule::Read,
            get(format!("/payroll/runs/{id}/versions")),
        ),
        (
            "payroll_run_correct",
            Rule::Create,
            post(
                format!("/payroll/runs/{id}/versions"),
                json!({
            "base_number": 1, "reason": "x", "reported": zero, "employees": [] }),
            ),
        ),
        (
            "payroll_run_diff",
            Rule::Read,
            get(format!("/payroll/runs/{id}/versions/2/diff")),
        ),
    ]
}

async fn send(
    api: &Running,
    credential: Option<&str>,
    company: &str,
    request: &Call,
) -> (StatusCode, Value) {
    match (request, credential) {
        (Call::Json(method, path, body), _) => {
            let (status, _, body) = api
                .call(method, path, credential, Some(company), body.clone())
                .await;
            (status, body)
        }
        (Call::Form(path, fields, file), Some(credential)) => {
            multipart(api, path, credential, company, fields, *file).await
        }
        (Call::Form(path, _, _), None) => {
            let (status, _, body) = api.call("POST", path, None, Some(company), None).await;
            (status, body)
        }
    }
}

fn payroll_operation_ids() -> BTreeSet<String> {
    let document: Value = serde_json::from_str(include_str!("../../../../openapi.json")).unwrap();
    document["paths"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(path, _)| path.starts_with("/payroll"))
        .flat_map(|(_, operations)| {
            operations
                .as_object()
                .unwrap()
                .values()
                .filter_map(|operation| operation["operationId"].as_str().map(str::to_string))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// D12 through the real app: integration keys with each permission set, the company from the
/// header. Allowed ⇔ not 403; never 401 or 5xx for a key; anonymous is always 401. The table
/// must cover exactly the 47 operations of `openapi.json`.
#[sqlx::test]
async fn qa_pa1_the_permission_matrix_of_the_47_operations_through_the_app(pool: PgPool) {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    let table = operations(0);
    let covered: BTreeSet<String> = table.iter().map(|(id, _, _)| id.to_string()).collect();
    assert_eq!(covered.len(), 47);
    assert_eq!(covered, payroll_operation_ids());

    let sets: Vec<Vec<&str>> = vec![
        vec![],
        vec![PS],
        vec![EM],
        vec![TR],
        vec![PR],
        vec![PC, PU, TR],
        vec![PS, PC, PU, TR],
        vec![PR, PC],
        vec![PR, PU],
        vec![PR, PC, PU],
        vec![PR, PC, TR],
        vec![PR, PU, TR],
        vec![PR, PC, PU, PS, EM, TR],
    ];
    let mut keys = Vec::new();
    for held in &sets {
        let key = if held.is_empty() {
            integration_key(&api, &token, &company, &["partner:read"]).await
        } else {
            integration_key(&api, &token, &company, held).await
        };
        keys.push((held.clone(), key));
    }

    let mut mismatches = Vec::new();
    let mut n = 0;
    for (index, (name, _, request)) in table.iter().enumerate() {
        let (status, _) = send(&api, None, &company, request).await;
        if status != StatusCode::UNAUTHORIZED {
            mismatches.push(format!("{name}: anonymous got {status}"));
        }
        for (held, key) in &keys {
            n += 1;
            let (name, rule, request) = operations(n).remove(index);
            let (status, body) = send(&api, Some(key), &company, &request).await;
            let allowed = allows(rule, held);
            let forbidden = status == StatusCode::FORBIDDEN;
            if forbidden == allowed
                || status.is_server_error()
                || status == StatusCode::UNAUTHORIZED
            {
                mismatches.push(format!("{name} with {held:?}: {status} ({rule:?}) {body}"));
            }
            if forbidden && body["error"]["code"] != "forbidden" {
                mismatches.push(format!("{name} with {held:?}: 403 body {body}"));
            }
        }
        n += 1;
        let (name, _, request) = operations(n).remove(index);
        let (status, body) = send(&api, Some(&token), &company, &request).await;
        if status == StatusCode::FORBIDDEN || status.is_server_error() {
            mismatches.push(format!("{name}: owner got {status} {body}"));
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}

// ---------------------------------------------------------------- the adapters over real data

struct Person {
    partner: String,
    employee: String,
}

async fn employee(
    api: &Running,
    token: &str,
    company: &str,
    name: &str,
    cpf: &str,
    title: &str,
) -> Person {
    let (status, _, partner) = api
        .call(
            "POST",
            "/partners",
            Some(token),
            Some(company),
            Some(json!({ "name": name, "phone": "(14) 98888-6666", "document": cpf, "types": ["employee"] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{partner}");
    let partner = partner["data"]["id"].as_str().unwrap().to_string();
    let category = expense_category(api, token, company, &format!("Salários {cpf}"), false).await;
    let (status, _, record) = api
        .call(
            "POST",
            "/employees",
            Some(token),
            Some(company),
            Some(json!({ "partner_id": partner, "kind": "registered", "job_title": title, "admitted_on": "2020-01-06",
                "salary": 300_000, "salary_category_id": category, "previous_month_paid": false })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{record}");
    Person {
        partner,
        employee: record["data"]["id"].as_str().unwrap().to_string(),
    }
}

async fn ok(
    api: &Running,
    token: &str,
    company: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> Value {
    let (status, _, answer) = api
        .call(method, path, Some(token), Some(company), body)
        .await;
    assert!(status.is_success(), "{method} {path}: {status} {answer}");
    answer
}

async fn earning_rubric(api: &Running, token: &str, company: &str) -> String {
    let rubrics = ok(api, token, company, "GET", "/payroll/rubrics", None).await;
    rubrics["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rubric| rubric["nature"] == "earning")
        .expect("seeded rubrics")["id"]
        .as_str()
        .unwrap()
        .to_string()
}

fn line(employee: &str, title: Value, rubric: &str, amount: i64) -> Value {
    json!({
        "employee_id": employee, "job_title": title, "base_salary": amount, "monthly_hours": 22000,
        "inss_base": amount, "fgts_base": amount, "fgts_amount": amount * 8 / 100, "irrf_base": amount,
        "lines": [{ "rubric_id": rubric, "reference": null, "amount": amount }]
    })
}

fn row<'a>(run: &'a Value, employee: &str) -> &'a Value {
    run["data"]["employees"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["employee_id"] == employee)
        .unwrap_or_else(|| panic!("{employee} not in {run}"))
}

/// EmployeeDirectory over staff and PartnerDirectory over party, with a removed and a purged
/// employee (A4-1, Amendment 7); Amendment 8 (job_title null keeps the stored one); Amendment 10 (b)
/// (source, reason, reported per version); another company's employee is refused.
#[sqlx::test]
async fn qa_pa1_names_removed_and_purged_employees_and_amendments_8_and_10(pool: PgPool) {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let company = second_company(&api, &token).await;
    let elsewhere = api.company_of(&token).await;
    let ana = employee(
        &api,
        &token,
        &company,
        "Ana Lima",
        "123.456.789-09",
        "Tratorista",
    )
    .await;
    let bruno = employee(
        &api,
        &token,
        &company,
        "Bruno Reis",
        "987.654.321-00",
        "Operador",
    )
    .await;
    let carla = employee(
        &api,
        &token,
        &company,
        "Carla Dias",
        "246.813.579-28",
        "Cozinheira",
    )
    .await;
    let stranger = employee(
        &api,
        &token,
        &elsewhere,
        "Davi Souza",
        "135.792.468-28",
        "Vaqueiro",
    )
    .await;
    let rubric = earning_rubric(&api, &token, &company).await;

    let draft = ok(
        &api,
        &token,
        &company,
        "GET",
        "/payroll/runs/draft-defaults?competence=2026-10-01&run_type=monthly",
        None,
    )
    .await;
    let drafted: BTreeSet<(String, String)> = draft["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["employee_id"].as_str().unwrap().to_string(),
                row["employee_name"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        drafted,
        BTreeSet::from([
            (ana.employee.clone(), "Ana Lima".to_string()),
            (bruno.employee.clone(), "Bruno Reis".to_string()),
            (carla.employee.clone(), "Carla Dias".to_string()),
        ]),
        "{draft}"
    );

    // Another company's employee is not this company's: refused, nothing recorded.
    let (status, _, refused) = api
        .call(
            "POST",
            "/payroll/runs",
            Some(&token),
            Some(&company),
            Some(json!({
            "competence": "2026-09-01", "run_type": "monthly",
            "reported": { "earnings": 100, "deductions": 0, "net": 100 },
            "employees": [line(&stranger.employee, json!("Vaqueiro"), &rubric, 100)] })),
        )
        .await;
    assert!(
        status.is_client_error() && status != StatusCode::FORBIDDEN,
        "{status} {refused}"
    );

    let recorded = ok(
        &api,
        &token,
        &company,
        "POST",
        "/payroll/runs",
        Some(json!({
        "competence": "2026-10-01", "run_type": "monthly",
        "reported": { "earnings": 600_000, "deductions": 0, "net": 600_000 },
        "employees": [
            line(&ana.employee, json!("Tratorista"), &rubric, 300_000),
            line(&bruno.employee, json!("Operador"), &rubric, 200_000),
            line(&carla.employee, json!("Cozinheira"), &rubric, 100_000),
        ] })),
    )
    .await;
    let run = recorded["data"]["id"].as_str().unwrap().to_string();
    let totals_before = recorded["data"]["totals"].clone();
    assert_eq!(totals_before["earnings"], 600_000, "{recorded}");

    // Bruno: employee record and partner removed (not purged). Carla: removed, then purged.
    ok(
        &api,
        &token,
        &company,
        "DELETE",
        &format!("/employees/{}", bruno.employee),
        None,
    )
    .await;
    ok(
        &api,
        &token,
        &company,
        "DELETE",
        &format!("/partners/{}", bruno.partner),
        None,
    )
    .await;
    ok(
        &api,
        &token,
        &company,
        "DELETE",
        &format!("/employees/{}", carla.employee),
        None,
    )
    .await;
    ok(
        &api,
        &token,
        &company,
        "DELETE",
        &format!("/partners/{}", carla.partner),
        None,
    )
    .await;
    ok(
        &api,
        &token,
        &company,
        "POST",
        &format!("/partners/{}/purge", carla.partner),
        None,
    )
    .await;
    api.dispatcher.deliver_pending().await;

    let detail = ok(
        &api,
        &token,
        &company,
        "GET",
        &format!("/payroll/runs/{run}"),
        None,
    )
    .await;
    assert_eq!(
        detail["data"]["totals"], totals_before,
        "the purged line still counts"
    );
    let a = row(&detail, &ana.employee);
    assert_eq!(
        (
            a["employee_name"].clone(),
            a["employee_purged"].clone(),
            a["job_title"].clone()
        ),
        (json!("Ana Lima"), json!(false), json!("Tratorista"))
    );
    let b = row(&detail, &bruno.employee);
    assert_eq!(
        (
            b["employee_name"].clone(),
            b["employee_purged"].clone(),
            b["job_title"].clone()
        ),
        (json!("Bruno Reis"), json!(false), json!("Operador")),
        "a removed partner keeps its name"
    );
    let c = row(&detail, &carla.employee);
    assert_eq!(
        (
            c["employee_name"].clone(),
            c["employee_purged"].clone(),
            c["job_title"].clone()
        ),
        (Value::Null, json!(true), Value::Null),
        "{c}"
    );
    assert_eq!(c["totals"]["earnings"], 100_000);
    assert!(!detail.to_string().contains("Carla"), "{detail}");
    assert!(!detail.to_string().contains("Cozinheira"), "{detail}");

    let draft = ok(
        &api,
        &token,
        &company,
        "GET",
        "/payroll/runs/draft-defaults?competence=2026-11-01&run_type=monthly",
        None,
    )
    .await;
    let current: Vec<&str> = draft["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["employee_id"].as_str().unwrap())
        .collect();
    assert_eq!(
        current,
        vec![ana.employee.as_str()],
        "removed employees are not current"
    );

    // Amendment 8: the purged employee re-sent with job_title null keeps the stored title.
    let (status, _, bad) = api.call("POST", &format!("/payroll/runs/{run}/versions"), Some(&token), Some(&company), Some(json!({
        "base_number": 1, "reason": "Ajuste", "reported": { "earnings": 600_000, "deductions": 0, "net": 600_000 },
        "employees": [
            line(&ana.employee, json!(""), &rubric, 300_000),
            line(&bruno.employee, json!("Operador"), &rubric, 200_000),
            line(&carla.employee, Value::Null, &rubric, 100_000),
        ] }))).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "an empty title is never keep: {bad}"
    );
    assert_eq!(bad["error"]["field"], "job_title", "{bad}");
    let (status, _, bad) = api.call("POST", "/payroll/runs", Some(&token), Some(&company), Some(json!({
        "competence": "2026-08-01", "run_type": "monthly", "reported": { "earnings": 100, "deductions": 0, "net": 100 },
        "employees": [line(&ana.employee, Value::Null, &rubric, 100)] }))).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "null without a base: {bad}"
    );
    let corrected = ok(&api, &token, &company, "POST", &format!("/payroll/runs/{run}/versions"), Some(json!({
        "base_number": 1, "reason": "Ajuste", "reported": { "earnings": 650_000, "deductions": 0, "net": 650_000 },
        "employees": [
            line(&ana.employee, json!("Tratorista"), &rubric, 350_000),
            line(&bruno.employee, json!("Operador"), &rubric, 200_000),
            line(&carla.employee, Value::Null, &rubric, 100_000),
        ] }))).await;
    assert_eq!(corrected["data"]["number"], 2, "{corrected}");
    assert_eq!(row(&corrected, &carla.employee)["job_title"], Value::Null);
    let stored: Vec<String> = sqlx::query_scalar(
        "SELECT job_title FROM payroll.run_employees WHERE employee_id = $1::uuid ORDER BY job_title",
    )
    .bind(&carla.employee)
    .fetch_all(&api.pool)
    .await
    .unwrap();
    assert_eq!(
        stored,
        vec!["Cozinheira", "Cozinheira"],
        "both versions keep the stored title"
    );
    // A new line with null (not in the base) is 422.
    let (status, _, bad) = api
        .call(
            "POST",
            &format!("/payroll/runs/{run}/versions"),
            Some(&token),
            Some(&company),
            Some(json!({
        "base_number": 2, "reason": "x", "reported": { "earnings": 1, "deductions": 0, "net": 1 },
        "employees": [line(&stranger.employee, Value::Null, &rubric, 1)] })),
        )
        .await;
    assert!(status.is_client_error(), "{status} {bad}");

    // Amendment 10 (b): per-version source, reason, reported; a reversal has a reason and no totals.
    ok(
        &api,
        &token,
        &company,
        "POST",
        &format!("/payroll/runs/{run}/reverse"),
        Some(json!({ "base_number": 2, "reason": "Lançada em duplicidade" })),
    )
    .await;
    let detail = ok(
        &api,
        &token,
        &company,
        "GET",
        &format!("/payroll/runs/{run}?version=1"),
        None,
    )
    .await;
    let versions = detail["versions"].as_array().unwrap();
    assert_eq!(versions.len(), 3, "{detail}");
    assert_eq!(
        (
            versions[0]["number"].clone(),
            versions[0]["source"].clone(),
            versions[0]["reason"].clone()
        ),
        (json!(1), json!("manual"), Value::Null)
    );
    assert_eq!(versions[0]["reported"]["net"], 600_000);
    assert_eq!(
        (
            versions[1]["reason"].clone(),
            versions[1]["reported"]["net"].clone()
        ),
        (json!("Ajuste"), json!(650_000))
    );
    assert_eq!(
        (
            versions[2]["reason"].clone(),
            versions[2]["reported"].clone(),
            versions[2]["void"].clone()
        ),
        (json!("Lançada em duplicidade"), Value::Null, json!(true))
    );
    assert_eq!(
        row(&detail, &carla.employee)["employee_purged"],
        true,
        "an older version hides it too"
    );
    let diff = ok(
        &api,
        &token,
        &company,
        "GET",
        &format!("/payroll/runs/{run}/versions/2/diff?against=1"),
        None,
    )
    .await;
    assert!(!diff.to_string().contains("Carla"), "{diff}");
    assert!(diff.to_string().contains("Ana Lima"), "{diff}");
}

fn find<'a>(value: &'a Value, key: &str, expected: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => {
            if map.get(key).and_then(Value::as_str) == Some(expected)
                && (key != "title_id" || map.contains_key("total"))
            {
                return Some(value);
            }
            map.values().find_map(|inner| find(inner, key, expected))
        }
        Value::Array(items) => items.iter().find_map(|inner| find(inner, key, expected)),
        _ => None,
    }
}

async fn payable(
    api: &Running,
    token: &str,
    company: &str,
    category: &str,
    partner: Option<&str>,
    installments: Value,
) -> String {
    let created = ok(
        api,
        token,
        company,
        "POST",
        "/titles",
        Some(json!({
        "kind": "payable", "description": "Guia FGTS 10/2026", "category_id": category,
        "partner_id": partner, "installments": installments })),
    )
    .await;
    created["data"]["id"].as_str().unwrap().to_string()
}

async fn expense_category(
    api: &Running,
    token: &str,
    company: &str,
    name: &str,
    payroll: bool,
) -> String {
    let created = ok(
        api,
        token,
        company,
        "POST",
        "/categories",
        Some(json!({ "name": name, "kind": "expense" })),
    )
    .await;
    let id = created["data"]["id"].as_str().unwrap().to_string();
    if payroll {
        ok(
            api,
            token,
            company,
            "PATCH",
            &format!("/categories/{id}"),
            Some(json!({ "is_payroll": true })),
        )
        .await;
    }
    id
}

/// FarmingDirectory (a field cost center; a removed or unknown field refused) and FinanceDirectory:
/// a guide links real finance payables (total = Σ installments, due_on = earliest; Amendment 11's
/// `due_on` and `profile_valid_from`; removed in finance → null), `title:read` before any lookup
/// (no oracle), another company's title absent, and the reconciliation reads real employee
/// payments (canceled ones left out).
#[sqlx::test]
async fn qa_pa1_fields_finance_titles_charges_and_reconciliation_over_real_data(pool: PgPool) {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let company = second_company(&api, &token).await;
    let elsewhere = api.company_of(&token).await;

    // FarmingDirectory.
    let field = ok(
        &api,
        &token,
        &company,
        "POST",
        "/fields",
        Some(json!({ "name": "Talhão do Rio", "area_m2": 100_000 })),
    )
    .await;
    let field = field["data"]["id"].as_str().unwrap().to_string();
    let center = ok(
        &api,
        &token,
        &company,
        "POST",
        "/payroll/cost-centers",
        Some(json!({ "kind": "field", "field_id": field })),
    )
    .await;
    assert_eq!(center["data"]["name"], "Talhão do Rio", "{center}");
    let gone = ok(
        &api,
        &token,
        &company,
        "POST",
        "/fields",
        Some(json!({ "name": "Talhão Velho", "area_m2": 50_000 })),
    )
    .await;
    let gone = gone["data"]["id"].as_str().unwrap().to_string();
    ok(
        &api,
        &token,
        &company,
        "DELETE",
        &format!("/fields/{gone}"),
        None,
    )
    .await;
    for field_id in [gone.clone(), Uuid::now_v7().to_string()] {
        let (status, _, refused) = api
            .call(
                "POST",
                "/payroll/cost-centers",
                Some(&token),
                Some(&company),
                Some(json!({ "kind": "field", "field_id": field_id })),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    }

    // FinanceDirectory: titles.
    let ana = employee(
        &api,
        &token,
        &company,
        "Ana Lima",
        "123.456.789-09",
        "Tratorista",
    )
    .await;
    let payroll_category = expense_category(&api, &token, &company, "Folha QA", true).await;
    let other_category = expense_category(&api, &token, &company, "Diesel QA", false).await;
    let guide_title = payable(&api, &token, &company, &payroll_category, None, json!([
        { "amount": 50_000, "due_on": "2026-11-20" }, { "amount": 30_000, "due_on": "2026-11-07" }])).await;
    let not_payroll = payable(
        &api,
        &token,
        &company,
        &other_category,
        None,
        json!([{ "amount": 1_000, "due_on": "2026-11-07" }]),
    )
    .await;
    let foreign_category = expense_category(&api, &token, &elsewhere, "Folha fora", true).await;
    let foreign = payable(
        &api,
        &token,
        &elsewhere,
        &foreign_category,
        None,
        json!([{ "amount": 9_000, "due_on": "2026-11-07" }]),
    )
    .await;
    let profiles = ok(
        &api,
        &token,
        &company,
        "GET",
        "/payroll/charge-profiles",
        None,
    )
    .await;
    let seeded_from = profiles["data"][0]["valid_from"]
        .as_str()
        .expect("a seeded profile")
        .to_string();
    let guide = |title: &str| {
        json!({ "competence": "2026-10-01", "guide_kind": "other",
        "titles": [{ "title_id": title, "role": "personnel" }] })
    };

    // No oracle: without title:read the same 403 for an existing and an unknown id.
    let blind = integration_key(&api, &token, &company, &[PR, PC, PU]).await;
    for title in [guide_title.clone(), Uuid::now_v7().to_string()] {
        let (status, _, body) = api
            .call(
                "POST",
                "/payroll/guides",
                Some(&blind),
                Some(&company),
                Some(guide(&title)),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    }
    let seeing = integration_key(&api, &token, &company, &[PR, PC, PU, TR]).await;
    for title in [foreign.clone(), Uuid::now_v7().to_string()] {
        let (status, _, body) = api
            .call(
                "POST",
                "/payroll/guides",
                Some(&seeing),
                Some(&company),
                Some(guide(&title)),
            )
            .await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "another company's or unknown title: {body}"
        );
    }
    let (status, _, body) = api
        .call(
            "POST",
            "/payroll/guides",
            Some(&seeing),
            Some(&company),
            Some(guide(&not_payroll)),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "a personnel title needs a payroll category: {body}"
    );
    let (status, _, linked) = api
        .call(
            "POST",
            "/payroll/guides",
            Some(&seeing),
            Some(&company),
            Some(guide(&guide_title)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{linked}");

    let guide_id = linked["data"]["id"].as_str().unwrap().to_string();
    let version = linked["data"]["version"].clone();
    for title in [guide_title.clone(), Uuid::now_v7().to_string()] {
        let (status, _, body) = api.call("PATCH", &format!("/payroll/guides/{guide_id}"), Some(&blind), Some(&company),
            Some(json!({ "version": version, "titles": [{ "title_id": title, "role": "personnel" }] }))).await;
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "updating titles needs title:read: {body}"
        );
    }
    let charges = ok(
        &api,
        &token,
        &company,
        "GET",
        "/payroll/charges?competence=2026-10-01",
        None,
    )
    .await;
    let expected = if seeded_from.as_str() <= "2026-10-01" {
        json!(seeded_from)
    } else {
        Value::Null
    };
    assert_eq!(charges["data"]["profile_valid_from"], expected, "{charges}");
    assert_eq!(charges["data"]["profile_missing"], expected.is_null());
    let total = find(&charges, "title_id", &guide_title).unwrap_or_else(|| panic!("{charges}"));
    assert_eq!(
        (
            total["total"].clone(),
            total["due_on"].clone(),
            total["removed_in_finance"].clone()
        ),
        (json!(80_000), json!("2026-11-07"), json!(false)),
        "{total}"
    );
    let covered = ok(
        &api,
        &token,
        &company,
        "GET",
        &format!("/payroll/charges?competence={seeded_from}"),
        None,
    )
    .await;
    assert_eq!(
        covered["data"]["profile_valid_from"],
        json!(seeded_from),
        "{covered}"
    );
    assert_eq!(covered["data"]["profile_missing"], false);

    ok(
        &api,
        &token,
        &company,
        "DELETE",
        &format!("/titles/{guide_title}"),
        None,
    )
    .await;
    let charges = ok(
        &api,
        &token,
        &company,
        "GET",
        "/payroll/charges?competence=2026-10-01",
        None,
    )
    .await;
    let total = find(&charges, "title_id", &guide_title).unwrap();
    assert_eq!(
        (
            total["total"].clone(),
            total["due_on"].clone(),
            total["removed_in_finance"].clone()
        ),
        (Value::Null, Value::Null, json!(true)),
        "{total}"
    );

    // FinanceDirectory: employee payments in the reconciliation.
    let rubric = earning_rubric(&api, &token, &company).await;
    ok(
        &api,
        &token,
        &company,
        "POST",
        "/payroll/runs",
        Some(json!({
        "competence": "2026-10-01", "run_type": "monthly",
        "reported": { "earnings": 300_000, "deductions": 0, "net": 300_000 },
        "employees": [line(&ana.employee, json!("Tratorista"), &rubric, 300_000)] })),
    )
    .await;
    let salaries = expense_category(&api, &token, &company, "Salários QA", false).await;
    let account = ok(&api, &token, &company, "POST", "/accounts", Some(json!({
        "name": "Caixa", "kind": "cash", "opening_balance": 1_000_000, "opening_on": "2026-01-01" }))).await;
    let paid = ok(&api, &token, &company, "POST", "/employee-payments", Some(json!({
        "employee_id": ana.partner, "kind": "salary", "reference_month": "2026-10", "amount": 250_000,
        "category_id": salaries, "paid_from": { "account_id": account["data"]["id"], "settled_on": "2026-11-05" } }))).await;
    let canceled = ok(&api, &token, &company, "POST", "/employee-payments", Some(json!({
        "employee_id": ana.partner, "kind": "advance", "reference_month": "2026-10", "amount": 40_000,
        "category_id": salaries, "due_on": "2026-10-20" }))).await;
    let canceled = canceled["data"]["id"].as_str().unwrap().to_string();
    ok(
        &api,
        &token,
        &company,
        "POST",
        &format!("/employee-payments/{canceled}/cancel"),
        None,
    )
    .await;

    let reconciliation = ok(
        &api,
        &token,
        &company,
        "GET",
        "/payroll/reconciliation?competence=2026-10-01&run_type=monthly",
        None,
    )
    .await;
    let ana_row = find(&reconciliation, "employee_id", &ana.employee)
        .unwrap_or_else(|| panic!("{reconciliation}"));
    assert_eq!(ana_row["employee_name"], "Ana Lima");
    let text = ana_row.to_string();
    assert!(
        find(ana_row, "id", paid["data"]["id"].as_str().unwrap()).is_some(),
        "{text}"
    );
    assert!(
        find(ana_row, "id", &canceled).is_none(),
        "a canceled payment is left out: {text}"
    );
    let payment = find(ana_row, "id", paid["data"]["id"].as_str().unwrap()).unwrap();
    assert_eq!(
        (payment["amount"].clone(), payment["paid"].clone()),
        (json!(250_000), json!(250_000)),
        "{payment}"
    );
}

// ---------------------------------------------------------------- purge and export

async fn payroll_counts(pool: &PgPool, company: &str) -> Vec<(String, i64)> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.columns
         WHERE table_schema = 'payroll' AND column_name = 'company_id' ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut counts = Vec::new();
    for table in tables {
        let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM payroll.{table} WHERE company_id = $1::uuid"
        )))
        .bind(company)
        .fetch_one(pool)
        .await
        .unwrap();
        counts.push((table, count));
    }
    counts
}

/// A company with every kind of payroll row and stored files: `folha/` in the export holds the
/// ADR's files and the stored PDF, and none of another company's data; `CompanyPurged` leaves no
/// payroll row or file of that company, leaves the other company untouched, audits once and is
/// idempotent (same event, and a second event).
#[sqlx::test]
async fn qa_pa1_folha_export_and_company_purge_leave_nothing_and_are_idempotent(pool: PgPool) {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let company = second_company(&api, &token).await;
    let elsewhere = api.company_of(&token).await;
    let ana = employee(
        &api,
        &token,
        &company,
        "Ana Lima",
        "123.456.789-09",
        "Tratorista",
    )
    .await;
    let rubric = earning_rubric(&api, &token, &company).await;
    ok(
        &api,
        &token,
        &company,
        "GET",
        "/payroll/charge-profiles",
        None,
    )
    .await;
    let run = ok(
        &api,
        &token,
        &company,
        "POST",
        "/payroll/runs",
        Some(json!({
        "competence": "2026-10-01", "run_type": "monthly",
        "reported": { "earnings": 300_000, "deductions": 0, "net": 300_000 },
        "employees": [line(&ana.employee, json!("Tratorista"), &rubric, 300_000)] })),
    )
    .await;
    let run = run["data"]["id"].as_str().unwrap().to_string();
    let (status, attached) = multipart(
        &api,
        &format!("/payroll/runs/{run}/documents"),
        &token,
        &company,
        &[("document_date", "2026-11-05")],
        ("folha-10.pdf", "application/pdf", PDF),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{attached}");
    let silo = ok(
        &api,
        &token,
        &company,
        "POST",
        "/payroll/cost-centers",
        Some(json!({ "kind": "silo", "name": "Silo QA" })),
    )
    .await;
    ok(&api, &token, &company, "PUT", &format!("/payroll/allocations/{}", ana.employee), Some(json!({
        "scope": "default", "valid_from": this_month().to_string(), "lines": [{ "cost_center_id": silo["data"]["id"], "share": 10000 }] }))).await;
    let code = ok(
        &api,
        &token,
        &company,
        "POST",
        "/payroll/revenue-codes",
        Some(json!({ "code": "1138", "description": "QA", "component": "fgts" })),
    )
    .await;
    let category = expense_category(&api, &token, &company, "Folha QA", true).await;
    let title = payable(
        &api,
        &token,
        &company,
        &category,
        None,
        json!([{ "amount": 24_000, "due_on": "2026-11-07" }]),
    )
    .await;
    ok(
        &api,
        &token,
        &company,
        "POST",
        "/payroll/guides",
        Some(
            json!({ "competence": "2026-10-01", "guide_kind": "fgts_digital",
        "titles": [{ "title_id": title, "role": "personnel" }],
        "lines": [{ "revenue_code_id": code["data"]["id"], "amount": 24_000 }] }),
        ),
    )
    .await;
    ok(&api, &token, &company, "POST", "/payroll/provision-openings", Some(json!({
        "employee_id": ana.employee, "kind": "vacation_due", "as_of": "2026-10-01", "amount": 150_000 }))).await;
    let (status, validated) = multipart(
        &api,
        "/payroll/imports",
        &token,
        &company,
        &[("competence", "2026-09-01"), ("run_type", "monthly")],
        (
            "folha-09.csv",
            "text/csv",
            b"cpf;nome\n123.456.789-09;Ana\n",
        ),
    )
    .await;
    assert!(
        status.is_success() || status == StatusCode::UNPROCESSABLE_ENTITY,
        "{status} {validated}"
    );
    ok(
        &api,
        &token,
        &elsewhere,
        "GET",
        "/payroll/cost-centers",
        None,
    )
    .await;
    ok(
        &api,
        &token,
        &elsewhere,
        "POST",
        "/payroll/cost-centers",
        Some(json!({ "kind": "silo", "name": "Silo Alheio" })),
    )
    .await;

    let before = payroll_counts(&api.pool, &company).await;
    for table in [
        "runs",
        "run_versions",
        "run_employees",
        "run_rubric_lines",
        "run_documents",
        "documents",
        "charge_profiles",
        "rubrics",
        "cost_centers",
        "allocations",
        "allocation_shares",
        "revenue_codes",
        "guides",
        "guide_titles",
        "guide_lines",
        "provision_openings",
    ] {
        assert!(
            before
                .iter()
                .any(|(name, count)| name == table && *count > 0),
            "{table} seeded: {before:?}"
        );
    }
    let elsewhere_before = payroll_counts(&api.pool, &elsewhere).await;
    let keys: Vec<String> =
        sqlx::query_scalar("SELECT storage_key FROM payroll.documents WHERE company_id = $1::uuid")
            .bind(&company)
            .fetch_all(&api.pool)
            .await
            .unwrap();
    assert!(!keys.is_empty());
    for key in &keys {
        assert!(
            api.file_storage.get(key).await.unwrap().is_some(),
            "{key} stored"
        );
    }

    // folha/ in the export.
    let source = crate::adapters::PayrollCompanyData::new(api.pool.clone());
    let batch = data_export::CompanyDataSource::files(
        &source,
        company.parse().unwrap(),
        data_export::FIRST_PAGE,
    )
    .await
    .unwrap();
    assert_eq!(data_export::CompanyDataSource::folder(&source), "folha");
    let paths: Vec<String> = batch
        .entries
        .iter()
        .map(|entry| entry.path().trim_start_matches("folha/").to_string())
        .collect();
    for file in [
        "perfis_encargos.csv",
        "perfis_encargos_terceiros.csv",
        "rubricas.csv",
        "centros_custo.csv",
        "folhas.csv",
        "folha_versoes.csv",
        "folha_funcionarios.csv",
        "folha_rubricas.csv",
        "guias_folha.csv",
        "rateios.csv",
        "rateios_percentuais.csv",
        "importacoes_folha.csv",
    ] {
        assert!(paths.iter().any(|path| path == file), "{file} in {paths:?}");
    }
    assert!(
        paths.iter().any(|path| path.starts_with("arquivos/")),
        "the stored PDF: {paths:?}"
    );
    let all: String = batch
        .entries
        .iter()
        .map(|entry| String::from_utf8_lossy(entry.bytes()).into_owned())
        .collect();
    assert!(
        all.contains("Silo QA") && all.contains("Tratorista"),
        "this company's rows"
    );
    assert!(!all.contains("Silo Alheio"), "never another company's rows");

    // CompanyPurged, twice with the same event and once more with a new one.
    let subscriber = payroll::subscribers(api.pool.clone(), api.file_storage.clone())
        .into_iter()
        .find(|subscriber| subscriber.event_type() == shared_kernel::events::CompanyPurged::TYPE)
        .expect("payroll subscribes to CompanyPurged");
    let event = shared_kernel::events::CompanyPurged {
        company_id: company.parse().unwrap(),
    };
    let envelope =
        shared_kernel::events::EventEnvelope::new(&shared_kernel::Caller::system(None), &event);
    let audited = |pool: PgPool, company: String| async move {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM outbox.events
             WHERE payload->'payload'->>'action' = 'payroll.company_purged'
               AND payload->'payload'->>'entity_id' = $1",
        )
        .bind(company)
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    subscriber.handle(&envelope).await.unwrap();
    subscriber.handle(&envelope).await.unwrap();
    assert_eq!(
        audited(api.pool.clone(), company.clone()).await,
        1,
        "the same event purges once"
    );
    subscriber
        .handle(&shared_kernel::events::EventEnvelope::new(
            &shared_kernel::Caller::system(None),
            &event,
        ))
        .await
        .unwrap();

    let after = payroll_counts(&api.pool, &company).await;
    assert!(
        after.iter().all(|(_, count)| *count == 0),
        "nothing left: {after:?}"
    );
    assert_eq!(
        payroll_counts(&api.pool, &elsewhere).await,
        elsewhere_before
    );
    for key in &keys {
        assert!(
            api.file_storage.get(key).await.unwrap().is_none(),
            "{key} deleted"
        );
    }
    assert!(
        audited(api.pool.clone(), company.clone()).await <= 2,
        "a second event finds nothing more"
    );
    let empty = data_export::CompanyDataSource::files(
        &source,
        company.parse().unwrap(),
        data_export::FIRST_PAGE,
    )
    .await
    .unwrap();
    assert!(
        empty.entries.is_empty(),
        "the export of a purged company is empty"
    );
}

// ---------------------------------------------------------------- the assistant

const EMPLOYEE_DATA_MESSAGE: &str = "Dados de funcionários, ponto e folha de pagamento ficam fora do assistente: ele não lê nem altera. Use as telas do sistema.";

fn assistant_classes() -> std::collections::BTreeMap<String, String> {
    include_str!("../../../../assistant-operations.txt")
        .lines()
        .filter(|line| line.starts_with("payroll_"))
        .map(|line| {
            let mut columns = line.split_whitespace();
            (
                columns.next().unwrap().to_string(),
                columns.next().unwrap().to_string(),
            )
        })
        .collect()
}

async fn through_assistant(api: &Running, access: &str, request: &Call) -> (StatusCode, Value) {
    let (method, path, body) = match request {
        Call::Json(method, path, body) => {
            (*method, path.as_str(), body.clone().unwrap_or(Value::Null))
        }
        Call::Form(path, _, _) => ("POST", path.as_str(), json!({})),
    };
    if method == "GET" {
        mcp_get(&api.router, path, access, Some(MCP_SECRET)).await
    } else {
        mcp_send(&api.router, method, path, access, None, &body).await
    }
}

/// D12 / AC-23 and AC-8c of the assistant over the full scope: every payroll operation, reads
/// included, is `closed` and refused before any preview with the employees' data message,
/// directly and when asked for a confirmation; nothing is stored. Only the charge profiles and
/// the cost centers, which name no employee, stay `read` and pass the gate.
#[sqlx::test]
async fn qa_pa1_the_full_assistant_never_writes_payroll_and_gets_the_employee_data_message(
    pool: PgPool,
) {
    let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;
    let classes = assistant_classes();
    assert_eq!(classes.len(), 47);
    let ids: BTreeSet<String> = classes.keys().cloned().collect();
    assert_eq!(ids, payroll_operation_ids());
    let mut mismatches = Vec::new();
    for (name, _, request) in operations(1) {
        let class = classes[name].as_str();
        let (status, answer) = through_assistant(&api, &access, &request).await;
        match class {
            "closed" => {
                if status != StatusCode::FORBIDDEN
                    || answer["error"]["message"] != EMPLOYEE_DATA_MESSAGE
                {
                    mismatches.push(format!("{name} direct: {status} {answer}"));
                }
                if let Call::Json(method, path, body) = &request
                    && *method != "GET"
                {
                    let item = json!({ "method": method, "path": path, "body": body.clone().unwrap_or(Value::Null) });
                    let (status, answer) = register_items(&api, &access, json!([item])).await;
                    if status != StatusCode::FORBIDDEN
                        || answer["error"]["message"] != EMPLOYEE_DATA_MESSAGE
                    {
                        mismatches.push(format!("{name} preview: {status} {answer}"));
                    }
                }
            }
            "read" => {
                if status == StatusCode::FORBIDDEN || status.is_server_error() {
                    mismatches.push(format!("{name} ({class}): {status} {answer}"));
                }
            }
            other => mismatches.push(format!("{name}: unexpected class {other}")),
        }
    }
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.assistant_confirmations")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(stored, 0);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM payroll.runs")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// The read scope reaches the aggregates (`read`) and nothing individual (`full_read`).
#[sqlx::test]
async fn qa_pa1_the_read_assistant_reaches_only_the_aggregates(pool: PgPool) {
    let Connected { api, access, .. } = connect_assistant_with(pool, "read").await;
    let classes = assistant_classes();
    let mut mismatches = Vec::new();
    for (name, _, request) in operations(2) {
        let class = classes[name].as_str();
        let (status, answer) = through_assistant(&api, &access, &request).await;
        let passed = status != StatusCode::FORBIDDEN && !status.is_server_error();
        match class {
            "read" if !passed => mismatches.push(format!("{name} (read): {status} {answer}")),
            "full_read" | "closed" if status != StatusCode::FORBIDDEN => {
                mismatches.push(format!("{name} ({class}): {status} {answer}"))
            }
            _ => {}
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

// ---------------------------------------------------------------- upgrade of a rel-2 database (DBA W1)

/// rel-2's migrators in `main.rs` order: every module but payroll (no other module's migrations
/// change between rel-2 51574eb4 and this branch).
async fn migrate_rel2(pool: &PgPool) {
    sqlx::migrate!().run(pool).await.unwrap();
    party::migrate(pool).await.unwrap();
    auth::migrate(pool).await.unwrap();
    notification::migrate(pool).await.unwrap();
    audit::migrate(pool).await.unwrap();
    inventory::migrate(pool).await.unwrap();
    weighing::migrate(pool).await.unwrap();
    finance::migrate(pool).await.unwrap();
    fiscal::migrate(pool).await.unwrap();
    tasks::migrate(pool).await.unwrap();
    staff::migrate(pool).await.unwrap();
    procurement::migrate(pool).await.unwrap();
    drying::migrate(pool).await.unwrap();
    farming::migrate(pool).await.unwrap();
    data_export::migrate(pool).await.unwrap();
    monitoring::migrate(pool).await.unwrap();
}

async fn schema_outside_payroll(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT kind || ' ' || name FROM (
            SELECT 'column' AS kind, table_schema || '.' || table_name || '.' || column_name || ' ' || data_type
                   || ' ' || is_nullable || ' ' || coalesce(column_default, '') AS name
            FROM information_schema.columns WHERE table_schema NOT IN ('payroll', 'pg_catalog', 'information_schema')
            UNION ALL
            SELECT 'constraint', n.nspname || '.' || c.conname || ' ' || pg_get_constraintdef(c.oid)
            FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace
            WHERE n.nspname NOT IN ('payroll', 'pg_catalog', 'information_schema')
            UNION ALL
            SELECT 'index', schemaname || '.' || indexname || ' ' || indexdef FROM pg_indexes
            WHERE schemaname NOT IN ('payroll', 'pg_catalog', 'information_schema')
            UNION ALL
            SELECT 'trigger', event_object_schema || '.' || trigger_name || ' ' || action_statement
            FROM information_schema.triggers WHERE event_object_schema <> 'payroll'
         ) objects ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn applied(pool: &PgPool) -> Vec<String> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_schema || '.' || table_name FROM information_schema.tables
         WHERE table_name = '_sqlx_migrations' ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut rows = Vec::new();
    for table in tables {
        let versions: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT version::text || ' ' || success::text FROM {table} ORDER BY version"
        )))
        .fetch_all(pool)
        .await
        .unwrap();
        rows.extend(
            versions
                .into_iter()
                .map(|version| format!("{table} {version}")),
        );
    }
    rows
}

/// A database at rel-2 (data included) is upgraded by the app's migrate with `payroll::migrate`
/// after farming and before data_export: only the payroll schema appears, nothing outside it
/// changes, the existing rows stay, a second run is a no-op, and the app serves payroll on it.
#[sqlx::test(migrations = false)]
async fn qa_pa1_a_rel2_database_is_upgraded_by_payroll_migrate(pool: PgPool) {
    migrate_rel2(&pool).await;
    let has_payroll: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_namespace WHERE nspname = 'payroll')")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!has_payroll, "rel-2 has no payroll schema");
    // rel-2 data: a category written by the rel-2 schema.
    let company = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
                 VALUES ($1, $2, 'Salários antigos', 'expense', now())",
    )
    .bind(Uuid::now_v7())
    .bind(company)
    .execute(&pool)
    .await
    .unwrap();
    let schema_before = schema_outside_payroll(&pool).await;
    let applied_before = applied(&pool).await;

    payroll::migrate(&pool).await.unwrap();
    data_export::migrate(&pool).await.unwrap();

    assert_eq!(
        schema_outside_payroll(&pool).await,
        schema_before,
        "nothing outside payroll changes"
    );
    let applied_after = applied(&pool).await;
    let added: Vec<&String> = applied_after
        .iter()
        .filter(|row| !applied_before.contains(row))
        .collect();
    assert!(
        !added.is_empty()
            && added
                .iter()
                .all(|row| row.starts_with("payroll._sqlx_migrations ") && row.ends_with(" true")),
        "only payroll's migrations are added: {added:?}"
    );
    assert_eq!(added.len(), 5, "{added:?}");
    let tables: i64 = sqlx::query_scalar("SELECT count(*) FROM information_schema.tables WHERE table_schema = 'payroll' AND table_name <> '_sqlx_migrations'")
        .fetch_one(&pool).await.unwrap();
    assert_eq!(tables, 25, "the payroll tables of the five migrations");
    let kept: i64 =
        sqlx::query_scalar("SELECT count(*) FROM finance.categories WHERE company_id = $1")
            .bind(company)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(kept, 1);

    // The whole migrate again (as every deploy runs it): a no-op.
    migrate_rel2(&pool).await;
    payroll::migrate(&pool).await.unwrap();
    assert_eq!(applied(&pool).await, applied_after);

    // The app starts on the upgraded database and serves payroll.
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    let centers = ok(&api, &token, &company, "GET", "/payroll/cost-centers", None).await;
    assert!(!centers["data"].as_array().unwrap().is_empty(), "{centers}");
    let after_start = applied(&api.pool).await;
    let started: Vec<&String> = after_start
        .iter()
        .filter(|row| !applied_after.contains(row))
        .collect();
    assert!(
        applied_after.iter().all(|row| after_start.contains(row)),
        "the start keeps every migration: {after_start:?}"
    );
    assert_eq!(
        started,
        [
            "dashboard._sqlx_migrations 20261224030000 true",
            "printable_forms._sqlx_migrations 20261221120000 true",
            "printable_forms._sqlx_migrations 20261224180000 true",
        ],
        "only the migrations of dashboard and printable_forms are added at start"
    );
}

// ---------------------------------------------------------------- Amendment 12 (head 87398085)

fn by_employee<'a>(rows: &'a Value, employee: &str) -> &'a Value {
    rows["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["employee_id"] == employee)
        .unwrap_or_else(|| panic!("{employee} not in {rows}"))
}

fn named(row: &Value) -> (Value, Value, Value) {
    (
        row["employee_name"].clone(),
        row["employee_purged"].clone(),
        row["terminated_on"].clone(),
    )
}

/// Amendment 12, 1-2 over the real staff / party adapters: GET /payroll/provisions names each
/// employee (current, terminated with `terminated_on`, purged with null name and its amounts still
/// counted); the provision openings carry the same name / purged pair on list, set and update; the
/// statement's consumption rows carry the run id and the accrual and opening rows null. Another
/// company's employee is neither listed nor accepted.
#[sqlx::test]
async fn qa_pa1_amendment_12_provision_names_terminated_on_and_the_statement_run_id(pool: PgPool) {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let company = second_company(&api, &token).await;
    let elsewhere = api.company_of(&token).await;
    let ana = employee(
        &api,
        &token,
        &company,
        "Ana Lima",
        "123.456.789-09",
        "Tratorista",
    )
    .await;
    let bruno = employee(
        &api,
        &token,
        &company,
        "Bruno Reis",
        "987.654.321-00",
        "Operador",
    )
    .await;
    let carla = employee(
        &api,
        &token,
        &company,
        "Carla Dias",
        "246.813.579-28",
        "Cozinheira",
    )
    .await;
    let stranger = employee(
        &api,
        &token,
        &elsewhere,
        "Davi Souza",
        "135.792.468-28",
        "Vaqueiro",
    )
    .await;
    let rubric = earning_rubric(&api, &token, &company).await;
    let rubrics = ok(&api, &token, &company, "GET", "/payroll/rubrics", None).await;
    let vacation = rubrics["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rubric| rubric["management_category"] == "vacation")
        .expect("a seeded vacation rubric")["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Openings: Ana's in January, Carla's (purged later) in October.
    let ana_opening = ok(&api, &token, &company, "POST", "/payroll/provision-openings", Some(json!({
        "employee_id": ana.employee, "kind": "vacation_due", "as_of": "2026-01-01", "amount": 120_000, "document_id": null }))).await;
    assert_eq!(
        (
            ana_opening["data"]["employee_name"].clone(),
            ana_opening["data"]["employee_purged"].clone()
        ),
        (json!("Ana Lima"), json!(false)),
        "{ana_opening}"
    );
    let carla_opening = ok(&api, &token, &company, "POST", "/payroll/provision-openings", Some(json!({
        "employee_id": carla.employee, "kind": "vacation_proportional", "as_of": "2026-10-01", "amount": 77_000, "document_id": null }))).await;
    assert_eq!(
        carla_opening["data"]["employee_name"], "Carla Dias",
        "{carla_opening}"
    );
    let (status, _, refused) = api
        .call("POST", "/payroll/provision-openings", Some(&token), Some(&company), Some(json!({
            "employee_id": stranger.employee, "kind": "vacation_due", "as_of": "2026-10-01", "amount": 1, "document_id": null })))
        .await;
    assert!(
        status.is_client_error() && status != StatusCode::FORBIDDEN,
        "{status} {refused}"
    );

    // October: Ana takes vacation (consumption), Bruno and Carla only salary.
    let mut ana_line = line(&ana.employee, json!("Tratorista"), &rubric, 300_000);
    ana_line["lines"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "rubric_id": vacation, "reference": null, "amount": 50_000 }));
    let recorded = ok(
        &api,
        &token,
        &company,
        "POST",
        "/payroll/runs",
        Some(json!({
        "competence": "2026-10-01", "run_type": "monthly",
        "reported": { "earnings": 650_000, "deductions": 0, "net": 650_000 },
        "employees": [
            ana_line.clone(),
            line(&bruno.employee, json!("Operador"), &rubric, 200_000),
            line(&carla.employee, json!("Cozinheira"), &rubric, 100_000),
        ] })),
    )
    .await;
    let run = recorded["data"]["id"].as_str().unwrap().to_string();
    // A correction raises Ana's vacation: a consumption adjustment of the same run.
    ana_line["lines"][1]["amount"] = json!(60_000);
    ok(
        &api,
        &token,
        &company,
        "POST",
        &format!("/payroll/runs/{run}/versions"),
        Some(json!({
        "base_number": 1, "reason": "Ajuste de férias",
        "reported": { "earnings": 660_000, "deductions": 0, "net": 660_000 },
        "employees": [
            ana_line,
            line(&bruno.employee, json!("Operador"), &rubric, 200_000),
            line(&carla.employee, json!("Cozinheira"), &rubric, 100_000),
        ] })),
    )
    .await;

    let uri = "/payroll/provisions?competence=2026-10-01";
    let before = ok(&api, &token, &company, "GET", uri, None).await;
    for person in [&ana, &bruno, &carla] {
        assert_eq!(
            named(by_employee(&before, &person.employee)).1,
            json!(false),
            "{before}"
        );
        assert_eq!(
            named(by_employee(&before, &person.employee)).2,
            Value::Null,
            "{before}"
        );
    }
    let carla_before = by_employee(&before, &carla.employee).clone();

    // Bruno is terminated on 20/10; Carla removed and purged.
    ok(
        &api,
        &token,
        &company,
        "POST",
        &format!("/employees/{}/terminate", bruno.employee),
        Some(json!({ "terminated_on": "2026-10-20" })),
    )
    .await;
    for path in [
        format!("/employees/{}", carla.employee),
        format!("/partners/{}", carla.partner),
    ] {
        ok(&api, &token, &company, "DELETE", &path, None).await;
    }
    ok(
        &api,
        &token,
        &company,
        "POST",
        &format!("/partners/{}/purge", carla.partner),
        None,
    )
    .await;
    api.dispatcher.deliver_pending().await;

    let after = ok(&api, &token, &company, "GET", uri, None).await;
    assert_eq!(after["data"].as_array().unwrap().len(), 3, "{after}");
    assert_eq!(
        named(by_employee(&after, &ana.employee)),
        (json!("Ana Lima"), json!(false), Value::Null)
    );
    assert_eq!(
        named(by_employee(&after, &bruno.employee)),
        (json!("Bruno Reis"), json!(false), json!("2026-10-20")),
        "a terminated employee keeps the name and shows the date"
    );
    let carla_after = by_employee(&after, &carla.employee);
    assert_eq!(
        named(carla_after),
        (Value::Null, json!(true), Value::Null),
        "{carla_after}"
    );
    assert_eq!(
        (carla_after["month"].clone(), carla_after["balance"].clone()),
        (
            carla_before["month"].clone(),
            carla_before["balance"].clone()
        ),
        "the purged employee's amounts still count"
    );
    assert!(!after.to_string().contains("Carla"), "{after}");
    let other = ok(&api, &token, &elsewhere, "GET", uri, None).await;
    assert!(!other.to_string().contains(&ana.employee), "{other}");

    let openings = ok(
        &api,
        &token,
        &company,
        "GET",
        "/payroll/provision-openings",
        None,
    )
    .await;
    let opening = |employee: &str| {
        openings["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["employee_id"] == employee)
            .unwrap_or_else(|| panic!("{employee} not in {openings}"))
            .clone()
    };
    let (a, c) = (opening(&ana.employee), opening(&carla.employee));
    assert_eq!(
        (a["employee_name"].clone(), a["employee_purged"].clone()),
        (json!("Ana Lima"), json!(false))
    );
    assert_eq!(
        (
            c["employee_name"].clone(),
            c["employee_purged"].clone(),
            c["amount"].clone()
        ),
        (Value::Null, json!(true), json!(77_000))
    );
    assert!(!openings.to_string().contains("Carla"), "{openings}");
    let updated = ok(
        &api,
        &token,
        &company,
        "PATCH",
        &format!(
            "/payroll/provision-openings/{}",
            ana_opening["data"]["id"].as_str().unwrap()
        ),
        Some(json!({ "amount": 130_000 })),
    )
    .await;
    assert_eq!(
        (
            updated["data"]["employee_name"].clone(),
            updated["data"]["employee_purged"].clone(),
            updated["data"]["amount"].clone()
        ),
        (json!("Ana Lima"), json!(false), json!(130_000))
    );

    let statement = ok(
        &api,
        &token,
        &company,
        "GET",
        &format!(
            "/payroll/provisions/{}?from=2026-01-01&to=2026-10-01",
            ana.employee
        ),
        None,
    )
    .await;
    let rows = statement["data"].as_array().unwrap();
    let kinds: BTreeSet<&str> = rows
        .iter()
        .map(|row| row["kind"].as_str().unwrap())
        .collect();
    for kind in ["opening", "accrual", "consumption"] {
        assert!(kinds.contains(kind), "no {kind} row: {statement}");
    }
    for row in rows {
        let expected = match row["kind"].as_str().unwrap() {
            "opening" | "accrual" => Value::Null,
            _ => json!(run),
        };
        assert_eq!(row["run_id"], expected, "{row}");
        assert!(row.as_object().unwrap().contains_key("run_id"), "{row}");
    }
}

// ---------------------------------------------------------------- Amendment 12, 4: the uploads

type Held = (
    tokio::sync::mpsc::Sender<Result<bytes::Bytes, std::io::Error>>,
    tokio::task::JoinHandle<StatusCode>,
);

/// Starts an upload whose body has sent its first part and then waits: when this returns, the
/// handler has started reading the body, so the request is past the upload limiter.
async fn held_upload(api: &Running, path: &str, credential: &str, company: &str) -> Held {
    let (sender, receiver) = tokio::sync::mpsc::channel(1);
    let body = Body::from_stream(futures_util::stream::unfold(
        receiver,
        |mut receiver| async move { receiver.recv().await.map(|chunk| (chunk, receiver)) },
    ));
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
        .header("origin", "https://app.example.com")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .header("x-company-id", company);
    builder = if credential.starts_with("Bearer ") {
        builder.header("authorization", credential)
    } else {
        builder.header("cookie", format!("session={credential}"))
    };
    let request = builder.body(body).unwrap();
    let router = api.router.clone();
    let task = tokio::spawn(async move { router.oneshot(request).await.unwrap().status() });
    let start = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.pdf\"\r\nContent-Type: application/pdf\r\n\r\n"
    );
    sender.send(Ok(bytes::Bytes::from(start))).await.unwrap();
    // The channel holds one chunk: this send returns only once the first was read.
    tokio::time::timeout(
        std::time::Duration::from_secs(30),
        sender.send(Ok(bytes::Bytes::from_static(b"%PDF-1.4\n"))),
    )
    .await
    .unwrap_or_else(|_| panic!("{path}: the body was never read"))
    .unwrap();
    (sender, task)
}

/// Amendment 12, 4 through the real middleware stack: POST /payroll/imports and
/// POST /payroll/runs/{id}/documents take the held-body upload slots (2 per caller, 4 per company)
/// and answer 503 busy beyond them, while payroll's other routes never wait for a slot; a caller
/// without payroll:create is refused 403 before its body is read (a body that never ends).
#[sqlx::test]
async fn qa_pa1_payroll_uploads_take_the_held_body_slots_and_answer_busy(pool: PgPool) {
    let api = Running::start(pool).await;
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    let first = integration_key(&api, &token, &company, &[PR, PC]).await;
    let second = integration_key(&api, &token, &company, &[PC]).await;
    let reader = integration_key(&api, &token, &company, &[PR]).await;
    let run = uuid::Uuid::now_v7();
    let documents = format!("/payroll/runs/{run}/documents");

    // No payroll:create: 403 while the body is still open, so nothing was read.
    for path in ["/payroll/imports", documents.as_str()] {
        let (sender, task) = {
            let (sender, receiver) =
                tokio::sync::mpsc::channel::<Result<bytes::Bytes, std::io::Error>>(1);
            let body = Body::from_stream(futures_util::stream::unfold(
                receiver,
                |mut receiver| async move { receiver.recv().await.map(|chunk| (chunk, receiver)) },
            ));
            let request = Request::builder()
                .method("POST")
                .uri(path)
                .header("origin", "https://app.example.com")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={BOUNDARY}"),
                )
                .header("x-company-id", &company)
                .header("authorization", &reader)
                .body(body)
                .unwrap();
            let router = api.router.clone();
            (
                sender,
                tokio::spawn(async move { router.oneshot(request).await.unwrap() }),
            )
        };
        let response = tokio::time::timeout(std::time::Duration::from_secs(30), task)
            .await
            .unwrap_or_else(|_| panic!("{path}: waited for the body before the permission"))
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{path}");
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(body["error"]["code"], "forbidden", "{path}: {body}");
        drop(sender);
    }

    // The owner holds two uploads: its third is busy, on either route, without reading a body.
    let mut held = vec![
        held_upload(&api, "/payroll/imports", &token, &company).await,
        held_upload(&api, &documents, &token, &company).await,
    ];
    let busy_body = json!({ "error": { "code": "busy",
        "message": "Muitos arquivos sendo enviados agora. Tente novamente em instantes." } });
    for path in ["/payroll/imports", documents.as_str()] {
        let (status, body) = multipart(
            &api,
            path,
            &token,
            &company,
            &[("document_date", "2026-10-31")],
            ("a.pdf", "application/pdf", PDF),
        )
        .await;
        assert_eq!(
            (status, body),
            (StatusCode::SERVICE_UNAVAILABLE, busy_body.clone()),
            "{path}"
        );
    }
    // Payroll's other routes take no slot.
    for (method, path) in [
        ("GET", documents.clone()),
        ("GET", "/payroll/runs".to_string()),
        ("POST", format!("/payroll/imports/{run}/commit")),
    ] {
        let (status, _, body) = api
            .call(method, &path, Some(&token), Some(&company), Some(json!({})))
            .await;
        assert_ne!(
            status,
            StatusCode::SERVICE_UNAVAILABLE,
            "{method} {path}: {body}"
        );
    }
    // Another caller of the company still gets a slot: the company holds 2 of its 4.
    held.push(held_upload(&api, "/payroll/imports", &first, &company).await);
    held.push(held_upload(&api, &documents, &first, &company).await);
    // The company now holds 4: a third caller of it is busy.
    let (status, body) = multipart(
        &api,
        "/payroll/imports",
        &second,
        &company,
        &[],
        ("a.csv", "text/csv", b"x"),
    )
    .await;
    assert_eq!(
        (status, body),
        (StatusCode::SERVICE_UNAVAILABLE, busy_body.clone())
    );

    // Released: every held upload ends without a 5xx and the slots come back.
    for (sender, task) in held {
        drop(sender);
        let status = tokio::time::timeout(std::time::Duration::from_secs(30), task)
            .await
            .unwrap()
            .unwrap();
        assert!(!status.is_server_error(), "{status}");
    }
    let (status, body) = multipart(
        &api,
        &documents,
        &second,
        &company,
        &[("document_date", "2026-10-31")],
        ("a.pdf", "application/pdf", PDF),
    )
    .await;
    assert_ne!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert!(!status.is_server_error(), "{status} {body}");
}

struct StagedRun {
    token: String,
    company: String,
    run: String,
}

impl StagedRun {
    async fn start(api: &Running) -> Self {
        let token = api.sign_up_and_log_in().await;
        let company = second_company(api, &token).await;
        let ana = employee(
            api,
            &token,
            &company,
            "Ana Lima",
            "123.456.789-09",
            "Tratorista",
        )
        .await;
        let rubric = earning_rubric(api, &token, &company).await;
        let run = ok(
            api,
            &token,
            &company,
            "POST",
            "/payroll/runs",
            Some(json!({
            "competence": "2026-10-01", "run_type": "monthly",
            "reported": { "earnings": 300_000, "deductions": 0, "net": 300_000 },
            "employees": [line(&ana.employee, json!("Tratorista"), &rubric, 300_000)] })),
        )
        .await;
        let run = run["data"]["id"].as_str().unwrap().to_string();
        Self {
            token,
            company,
            run,
        }
    }

    fn request(&self, method: &str, path: &str) -> axum::http::request::Builder {
        Request::builder()
            .method(method)
            .uri(path)
            .header("origin", "https://app.example.com")
            .header("cookie", format!("session={}", self.token))
            .header("x-company-id", &self.company)
    }

    async fn open(&self, api: &Running, bytes: &[u8]) -> String {
        let (status, _, opened) = api
            .call(
                "POST",
                "/uploads",
                Some(&self.token),
                Some(&self.company),
                Some(json!({
                    "purpose": "payroll_run_document",
                    "target": { "run_id": self.run },
                    "size_bytes": bytes.len(),
                    "sha256": sha256_hex(bytes),
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{opened}");
        opened["data"]["id"].as_str().unwrap().to_string()
    }

    async fn sent(&self, api: &Running, bytes: &'static [u8]) -> String {
        let id = self.open(api, bytes).await;
        let part = self
            .request("PUT", &format!("/uploads/{id}/parts/1"))
            .header("content-type", "application/octet-stream")
            .header("content-length", bytes.len())
            .header("part-sha256", sha256_hex(bytes))
            .body(Body::from(bytes))
            .unwrap();
        let sent = api.router.clone().oneshot(part).await.unwrap();
        assert_eq!(sent.status(), StatusCode::OK);
        id
    }

    fn attach(
        &self,
        api: &Running,
        id: &str,
    ) -> impl Future<Output = (StatusCode, Value)> + Send + 'static {
        let form = [
            ("document_date", "2026-11-05"),
            ("upload_id", id),
            ("file_name", "folha-10.pdf"),
        ]
        .map(|(name, value)| {
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
        })
        .concat();
        let attach = self
            .request("POST", &format!("/payroll/runs/{}/documents", self.run))
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(format!("{form}--{BOUNDARY}--\r\n")))
            .unwrap();
        let answer = api.router.clone().oneshot(attach);
        async move {
            let answer = answer.await.unwrap();
            let status = answer.status();
            let bytes = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
            (status, serde_json::from_slice(&bytes).unwrap())
        }
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

async fn upload_state(api: &Running, id: &str) -> String {
    sqlx::query_scalar("SELECT state FROM upload.sessions WHERE id = $1::uuid")
        .bind(id)
        .fetch_one(&api.pool)
        .await
        .unwrap()
}

/// ADR 0029 over the whole app: the accountant's PDF opened, sent in one part and attached by
/// `upload_id`; the same upload again is over, and the same bytes in a new upload find the same
/// document; the member's removal cancels what is still open.
#[sqlx::test]
async fn a_run_document_sent_in_parts_is_attached_through_the_real_router(pool: PgPool) {
    let api = Running::start(pool).await;
    let staged = StagedRun::start(&api).await;

    let id = staged.sent(&api, PDF).await;
    let (status, attached) = staged.attach(&api, &id).await;
    assert_eq!(status, StatusCode::CREATED, "{attached}");
    assert_eq!(upload_state(&api, &id).await, "settled");

    let (status, over) = staged.attach(&api, &id).await;
    assert_eq!(status, StatusCode::GONE, "{over}");
    assert_eq!(over["error"]["code"], "upload_expired");

    let same_bytes = staged.sent(&api, PDF).await;
    assert_ne!(same_bytes, id);
    let (status, found) = staged.attach(&api, &same_bytes).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(found["data"]["id"], attached["data"]["id"]);
    assert_eq!(upload_state(&api, &same_bytes).await, "settled");

    let keys: Vec<String> =
        sqlx::query_scalar("SELECT storage_key FROM payroll.documents WHERE company_id = $1::uuid")
            .bind(&staged.company)
            .fetch_all(&api.pool)
            .await
            .unwrap();
    assert_eq!(keys.len(), 1);
    assert!(api.file_storage.get(&keys[0]).await.unwrap().is_some());

    let left = staged.open(&api, b"%PDF-1.7 another").await;
    let elsewhere = api.company_of(&staged.token).await;
    let (status, _, hidden) = api
        .call(
            "GET",
            &format!("/uploads/{left}"),
            Some(&staged.token),
            Some(&elsewhere),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{hidden}");
    let user_id: Uuid = sqlx::query_scalar("SELECT user_id FROM upload.sessions LIMIT 1")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    let removed = shared_kernel::events::MemberRemoved {
        company_id: staged.company.parse().unwrap(),
        user_id,
        removed_at: Utc::now(),
    };
    let mut transaction = api.pool.begin().await.unwrap();
    shared_kernel::outbox::enqueue_events(
        &mut transaction,
        &[shared_kernel::events::EventEnvelope::new(
            &Actor::system(None, removed.company_id),
            &removed,
        )],
    )
    .await
    .unwrap();
    transaction.commit().await.unwrap();
    api.dispatcher.deliver_pending().await;
    assert_eq!(upload_state(&api, &left).await, "canceled");
    assert_eq!(upload_state(&api, &id).await, "settled");
}

/// A storage whose reads of staged parts wait for `reads`.
struct SlowParts {
    files: shared_kernel::storage::InMemoryFileStorage,
    reading: tokio::sync::Semaphore,
    reads: tokio::sync::Semaphore,
}

#[async_trait::async_trait]
impl shared_kernel::storage::FileStorage for SlowParts {
    async fn put(
        &self,
        key: &str,
        body: shared_kernel::storage::ByteStream,
    ) -> Result<(), shared_kernel::UseCaseError> {
        self.files.put(key, body).await
    }

    async fn get(
        &self,
        key: &str,
    ) -> Result<Option<shared_kernel::storage::StoredFile>, shared_kernel::UseCaseError> {
        if key.starts_with("upload/") {
            self.reading.add_permits(1);
            self.reads.acquire().await.unwrap().forget();
        }
        self.files.get(key).await
    }

    async fn delete(&self, key: &str) -> Result<(), shared_kernel::UseCaseError> {
        self.files.delete(key).await
    }

    async fn delete_prefix(&self, prefix: &str) -> Result<u64, shared_kernel::UseCaseError> {
        self.files.delete_prefix(prefix).await
    }
}

/// A request cut while the file is copied gives the upload back at once, not after the
/// 15-minute lease, and the retry attaches it.
#[sqlx::test]
async fn a_run_document_cut_during_the_copy_gives_the_upload_back_at_once(pool: PgPool) {
    let storage = Arc::new(SlowParts {
        files: Default::default(),
        reading: tokio::sync::Semaphore::new(0),
        reads: tokio::sync::Semaphore::new(0),
    });
    let gateways = Gateways {
        file_storage: storage.clone(),
        ..gateways()
    };
    let api = Running::start_with_gateways(pool, config(Environment::Production), gateways).await;
    let staged = StagedRun::start(&api).await;
    let id = staged.sent(&api, PDF).await;

    let request = tokio::spawn(staged.attach(&api, &id));
    tokio::time::timeout(
        std::time::Duration::from_secs(60),
        storage.reading.acquire(),
    )
    .await
    .unwrap()
    .unwrap()
    .forget();
    assert_eq!(upload_state(&api, &id).await, "claimed");
    request.abort();
    assert!(request.await.unwrap_err().is_cancelled());

    let started = std::time::Instant::now();
    while upload_state(&api, &id).await != "complete" {
        assert!(started.elapsed().as_secs() < 60, "the upload is still held");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    storage.reads.add_permits(1);
    let (status, attached) = staged.attach(&api, &id).await;
    assert_eq!(status, StatusCode::CREATED, "{attached}");
    assert_eq!(upload_state(&api, &id).await, "settled");
}
