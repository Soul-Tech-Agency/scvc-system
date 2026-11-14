use std::sync::Arc;

use axum::Router;
use axum::http::{Method, StatusCode};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::qa_http_tests::{Env, T0, full, record_october, req, send};
use super::{Ports, routes, usecases};
use crate::application::ports::clock::FixedClock;

fn router_without(env: &Env, partner_id: Uuid) -> Router {
    let partners = Arc::new(
        (*env.directories)
            .clone()
            .without_partner(env.a, partner_id),
    );
    routes(Arc::new(usecases(
        env.pool.clone(),
        Ports {
            companies: env.directories.clone(),
            employees: env.directories.clone(),
            partners,
            fields: env.directories.clone(),
            finance: env.directories.clone(),
            storage: env.storage.clone(),
        },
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
