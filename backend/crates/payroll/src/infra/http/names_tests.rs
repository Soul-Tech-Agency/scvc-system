use std::sync::Arc;

use axum::Router;
use axum::http::{Method, StatusCode};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::qa_http_tests::{Env, T0, full, record_october, req, send};
use super::staged::NoStagedUploads;
use super::{Ports, routes, usecases};
use crate::application::ports::clock::FixedClock;
use crate::application::ports::fakes::FakeDirectories;
use crate::application::ports::fakes::closed_months::FakeClosedMonths;

fn router_without(env: &Env, partner_id: Uuid) -> Router {
    let partners = Arc::new(
        (*env.directories)
            .clone()
            .without_partner(env.a, partner_id),
    );
    router_with(env, env.directories.clone(), partners)
}

fn router_with(
    env: &Env,
    employees: Arc<FakeDirectories>,
    partners: Arc<FakeDirectories>,
) -> Router {
    routes(Arc::new(usecases(
        env.pool.clone(),
        Ports {
            companies: env.directories.clone(),
            employees,
            partners,
            fields: env.directories.clone(),
            finance: env.directories.clone(),
            storage: env.storage.clone(),
            closed_months: Arc::new(FakeClosedMonths::default()),
        },
        Arc::new(NoStagedUploads),
        Arc::new(FixedClock(T0.parse::<DateTime<Utc>>().unwrap())),
    )))
}

async fn run_of(router: &Router, env: &Env, run: &str) -> Value {
    let reply = send(
        router,
        Some(full(env.a)),
        req(Method::GET, &format!("/payroll/runs/{run}"), None),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    reply.json()["data"].clone()
}

fn employee_of<'a>(data: &'a Value, partner_id: &str) -> &'a Value {
    data["employees"]
        .as_array()
        .unwrap()
        .iter()
        .find(|employee| employee["partner_id"] == partner_id)
        .unwrap()
}

fn resent(data: &Value) -> Vec<Value> {
    data["employees"]
        .as_array()
        .unwrap()
        .iter()
        .map(|employee| {
            json!({
                "employee_id": employee["employee_id"],
                "job_title": employee["job_title"],
                "base_salary": employee["base_salary"],
                "monthly_hours": employee["monthly_hours"],
                "inss_base": employee["inss_base"],
                "fgts_base": employee["fgts_base"],
                "fgts_amount": employee["fgts_amount"],
                "irrf_base": employee["irrf_base"],
                "lines": employee["lines"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|line| json!({
                        "rubric_id": line["rubric_id"],
                        "reference": line["reference"],
                        "amount": line["amount"],
                    }))
                    .collect::<Vec<_>>(),
            })
        })
        .collect()
}

#[sqlx::test(migrations = false)]
async fn a_purged_partner_has_no_name_nor_job_title_and_still_counts(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let run = record_october(&env, &router, env.a).await;
    let before = run_of(&router, &env, &run).await;
    let partner = before["employees"][0]["partner_id"]
        .as_str()
        .unwrap()
        .to_string();
    let named = employee_of(&before, &partner);
    assert!(named["employee_name"].is_string(), "{named}");
    assert_eq!(named["employee_purged"], false);
    assert!(named["job_title"].is_string());

    let purged_router = router_without(&env, partner.parse().unwrap());
    let after = run_of(&purged_router, &env, &run).await;
    let purged = employee_of(&after, &partner);

    assert_eq!(purged["employee_name"], Value::Null);
    assert_eq!(purged["employee_purged"], true);
    assert_eq!(purged["job_title"], Value::Null);
    assert_eq!(after["totals"], before["totals"]);
    for other in after["employees"].as_array().unwrap() {
        if other["partner_id"] != partner.as_str() {
            assert_eq!(other["employee_purged"], false);
            assert!(other["employee_name"].is_string());
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_correction_resending_a_null_job_title_keeps_the_stored_one(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let run = record_october(&env, &router, env.a).await;
    let before = run_of(&router, &env, &run).await;
    let partner = before["employees"][0]["partner_id"]
        .as_str()
        .unwrap()
        .to_string();
    let purged_router = router_without(&env, partner.parse().unwrap());
    let shown = run_of(&purged_router, &env, &run).await;
    let uri = format!("/payroll/runs/{run}/versions");
    let body = |employees: Vec<Value>| {
        json!({
            "base_number": shown["number"],
            "reason": "Correção sem mudar valores",
            "reported": shown["reported"],
            "employees": employees,
        })
    };

    let mut without_key = resent(&shown);
    without_key[0].as_object_mut().unwrap().remove("job_title");
    let missing = send(
        &purged_router,
        Some(full(env.a)),
        req(Method::POST, &uri, Some(body(without_key))),
    )
    .await;
    assert_eq!(
        missing.status,
        StatusCode::BAD_REQUEST,
        "{}",
        missing.text()
    );
    assert_eq!(missing.json()["error"]["code"], "bad_request");

    let reply = send(
        &purged_router,
        Some(full(env.a)),
        req(Method::POST, &uri, Some(body(resent(&shown)))),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text());

    let corrected = run_of(&router, &env, &run).await;
    assert_eq!(corrected["number"], 2);
    assert_eq!(
        employee_of(&corrected, &partner)["job_title"],
        employee_of(&before, &partner)["job_title"]
    );
    assert_eq!(corrected["totals"], before["totals"]);
}

async fn get_data(router: &Router, env: &Env, uri: &str) -> Value {
    let reply = send(router, Some(full(env.a)), req(Method::GET, uri, None)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    reply.json()["data"].clone()
}

fn row_of<'a>(rows: &'a Value, employee_id: &str) -> &'a Value {
    rows.as_array()
        .unwrap()
        .iter()
        .find(|row| row["employee_id"] == employee_id)
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn provisions_name_each_employee_and_a_purged_one_still_counts(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let run = record_october(&env, &router, env.a).await;
    let uri = "/payroll/provisions?competence=2026-10-01";
    let before = get_data(&router, &env, uri).await;
    let employees = run_of(&router, &env, &run).await["employees"].clone();
    let first = &employees[0];
    let (employee, partner) = (
        first["employee_id"].as_str().unwrap().to_string(),
        first["partner_id"].as_str().unwrap().to_string(),
    );
    for row in before.as_array().unwrap() {
        assert!(row["employee_name"].is_string(), "{row}");
        assert_eq!(row["employee_purged"], false);
        assert_eq!(row["terminated_on"], Value::Null);
    }
    assert_eq!(
        row_of(&before, &employee)["employee_name"],
        first["employee_name"]
    );

    let without_partner = router_without(&env, partner.parse().unwrap());
    let without_employee = router_with(
        &env,
        Arc::new(
            (*env.directories)
                .clone()
                .without_employee(env.a, employee.parse().unwrap()),
        ),
        env.directories.clone(),
    );
    for purged_router in [without_partner, without_employee] {
        let after = get_data(&purged_router, &env, uri).await;
        let purged = row_of(&after, &employee);
        assert_eq!(purged["employee_name"], Value::Null);
        assert_eq!(purged["employee_purged"], true);
        assert_eq!(purged["terminated_on"], Value::Null);
        assert_eq!(purged["balance"], row_of(&before, &employee)["balance"]);
        assert_eq!(purged["month"], row_of(&before, &employee)["month"]);
        assert_eq!(
            after.as_array().unwrap().len(),
            before.as_array().unwrap().len()
        );
    }

    let mut record = env
        .directories
        .employee_of(env.a, employee.parse().unwrap())
        .unwrap();
    record.terminated_on = Some("2026-10-20".parse().unwrap());
    let terminated = router_with(
        &env,
        Arc::new((*env.directories).clone().employee_record(env.a, record)),
        env.directories.clone(),
    );
    let after = get_data(&terminated, &env, uri).await;
    assert_eq!(row_of(&after, &employee)["terminated_on"], "2026-10-20");
}

#[sqlx::test(migrations = false)]
async fn an_opening_only_employee_is_named_in_openings_and_provisions(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let employee = env.employees_a[0];
    let partner = env
        .directories
        .employee_of(env.a, employee)
        .unwrap()
        .partner_id;
    let created = send(
        &router,
        Some(full(env.a)),
        req(
            Method::POST,
            "/payroll/provision-openings",
            Some(json!({
                "employee_id": employee,
                "kind": "vacation_due",
                "as_of": "2026-10-01",
                "amount": 386_667,
                "document_id": null,
            })),
        ),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text());
    let opening = created.json()["data"].clone();
    let name = opening["employee_name"].clone();
    assert!(name.is_string(), "{opening}");
    assert_eq!(opening["employee_purged"], false);

    let updated = send(
        &router,
        Some(full(env.a)),
        req(
            Method::PATCH,
            &format!(
                "/payroll/provision-openings/{}",
                opening["id"].as_str().unwrap()
            ),
            Some(json!({ "amount": 400_000 })),
        ),
    )
    .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.text());
    assert_eq!(updated.json()["data"]["employee_name"], name);

    let openings = get_data(&router, &env, "/payroll/provision-openings").await;
    assert_eq!(openings.as_array().unwrap().len(), 1);
    assert_eq!(openings[0]["employee_name"], name);
    assert_eq!(openings[0]["employee_purged"], false);

    let provisions = get_data(&router, &env, "/payroll/provisions?competence=2026-10-01").await;
    let row = row_of(&provisions, &employee.to_string());
    assert_eq!(row["employee_name"], name);
    assert_eq!(row["employee_purged"], false);
    assert_eq!(row["balance"]["vacation"], 400_000);

    let purged = router_without(&env, partner);
    let openings = get_data(&purged, &env, "/payroll/provision-openings").await;
    assert_eq!(openings[0]["employee_name"], Value::Null);
    assert_eq!(openings[0]["employee_purged"], true);
    assert_eq!(openings[0]["amount"], 400_000);
}

#[sqlx::test(migrations = false)]
async fn an_upload_without_payroll_create_is_refused_before_its_body_is_read(pool: PgPool) {
    let env = Env::new(pool).await;
    let router = env.router_at(T0);
    let run = record_october(&env, &router, env.a).await;
    let garbled = |uri: &str| {
        axum::http::Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header("content-type", "multipart/form-data; boundary=x")
            .body(axum::body::Body::from("not a multipart body"))
            .unwrap()
    };
    let reader = super::qa_http_tests::user(env.a, &["payroll:read"]);

    for uri in [
        "/payroll/imports".to_string(),
        format!("/payroll/runs/{run}/documents"),
    ] {
        let refused = send(&router, Some(reader.clone()), garbled(&uri)).await;
        assert_eq!(
            refused.status,
            StatusCode::FORBIDDEN,
            "{uri}: {}",
            refused.text()
        );
        let read = send(&router, Some(full(env.a)), garbled(&uri)).await;
        assert!(
            read.status.is_client_error() && read.status != StatusCode::FORBIDDEN,
            "{uri}: {} {}",
            read.status,
            read.text()
        );
    }
}
