//! Independent QA (Esteio) of #74 S1, the salary duplicate guard (AC-33, AC-34, AC-36), end to
//! end: the real router, finance's real `find_salary_payment_months` through `app`'s
//! `FinanceSalaryDirectory`, and the daily job as `app` runs it. Months are relative to
//! Brasília's today, as the launcher uses the real clock here.
#![allow(clippy::unwrap_used)]

use chrono::{Datelike, Months, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;

use super::*;

fn this_month() -> NaiveDate {
    Utc::now()
        .with_timezone(&Sao_Paulo)
        .date_naive()
        .with_day(1)
        .unwrap()
}

fn year_month(month: NaiveDate) -> String {
    month.format("%Y-%m").to_string()
}

struct Hired {
    token: String,
    company: String,
    employee_id: String,
    partner_id: String,
    category_id: String,
}

async fn hire(api: &Running) -> Hired {
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    let (status, _, category) = api
        .call(
            "POST",
            "/categories",
            Some(&token),
            Some(&company),
            Some(json!({ "name": "Salários CLT", "kind": "expense" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{category}");
    let category_id = category["data"]["id"].as_str().unwrap().to_string();
    let (status, _, worker) = api
        .call(
            "POST",
            "/partners",
            Some(&token),
            Some(&company),
            Some(json!({
                "name": "Pedro do Armazém",
                "phone": "(14) 98888-6666",
                "document": "123.456.789-09",
                "types": ["employee"]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{worker}");
    let partner_id = worker["data"]["id"].as_str().unwrap().to_string();
    let (status, _, employee) = api
        .call(
            "POST",
            "/employees",
            Some(&token),
            Some(&company),
            Some(json!({
                "partner_id": partner_id,
                "kind": "registered",
                "job_title": "Operador de secador",
                "admitted_on": "2020-01-06",
                "salary": 300_000,
                "salary_category_id": category_id
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{employee}");
    Hired {
        employee_id: employee["data"]["id"].as_str().unwrap().to_string(),
        token,
        company,
        partner_id,
        category_id,
    }
}

/// The same employee as if registered before the salary feature: no terms, no launches (the
/// launch requests are dropped before finance receives them).
async fn hire_without_terms(api: &Running) -> Hired {
    let hired = hire(api).await;
    for statement in [
        "DELETE FROM staff.salary_launches",
        "DELETE FROM staff.employee_salaries",
        "DELETE FROM outbox.events WHERE event_type LIKE '%Salary%'",
    ] {
        sqlx::query(statement).execute(&api.pool).await.unwrap();
    }
    hired
}

async fn settle(api: &Running) {
    for _ in 0..4 {
        api.dispatcher.deliver_pending().await;
    }
}

async fn pay_by_hand(api: &Running, hired: &Hired, kind: &str, reference: NaiveDate) -> String {
    let (status, _, paid) = api
        .call(
            "POST",
            "/employee-payments",
            Some(&hired.token),
            Some(&hired.company),
            Some(json!({
                "employee_id": hired.partner_id,
                "kind": kind,
                "reference_month": year_month(reference),
                "amount": 150_000,
                "due_on": this_month().to_string(),
                "category_id": hired.category_id
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{kind}: {paid}");
    paid["data"]["id"].as_str().unwrap().to_string()
}

async fn cancel(api: &Running, hired: &Hired, payment_id: &str) {
    let (status, _, body) = api
        .call(
            "POST",
            &format!("/employee-payments/{payment_id}/cancel"),
            Some(&hired.token),
            Some(&hired.company),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

async fn set_salary(api: &Running, hired: &Hired) {
    let (status, _, body) = api
        .call(
            "PATCH",
            &format!("/employees/{}", hired.employee_id),
            Some(&hired.token),
            Some(&hired.company),
            Some(json!({ "salary": 300_000, "salary_category_id": hired.category_id })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    settle(api).await;
}

/// (reference month, status) of the employee's payments of `origin`, by reference month.
async fn payments(api: &Running, hired: &Hired, origin: &str) -> Vec<(String, String)> {
    let (status, _, body) = api
        .call(
            "GET",
            &format!("/employee-payments?origin={origin}&per_page=100"),
            Some(&hired.token),
            Some(&hired.company),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut items: Vec<(String, String)> = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["kind"] == "salary")
        .map(|item| {
            (
                item["reference_month"].as_str().unwrap().to_string(),
                item["status"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    items.sort();
    items
}

async fn job(api: &Running) -> staff::LaunchRunCounts {
    let finance = std::sync::Arc::new(crate::adapters::FinanceSalaryDirectory::new(
        api.pool.clone(),
    ));
    let counts = staff::launch_salaries(api.pool.clone(), finance, None)
        .await
        .unwrap();
    settle(api).await;
    counts
}

#[sqlx::test]
async fn qa_salary_set_skips_the_month_with_a_registered_salario_and_other_kinds_do_not_count(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let hired = hire_without_terms(&api).await;
    let previous = this_month() - Months::new(1);
    let current = this_month();
    pay_by_hand(&api, &hired, "salary", current).await;
    for kind in ["advance", "thirteenth_salary", "vacation", "bonus"] {
        pay_by_hand(&api, &hired, kind, previous).await;
    }
    let canceled = pay_by_hand(&api, &hired, "salary", previous).await;
    cancel(&api, &hired, &canceled).await;

    set_salary(&api, &hired).await;

    assert_eq!(
        payments(&api, &hired, "scheduled_salary").await,
        [(year_month(previous), "registered".to_string())],
        "AC-33: the month whose reference has a registered Salário is not launched; AC-34: \
         a canceled Salário and other kinds of the previous month do not block it"
    );
}

#[sqlx::test]
async fn qa_the_daily_job_skips_a_month_paid_by_hand_until_the_payment_is_canceled(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire_without_terms(&api).await;
    let current = this_month();
    let manual = pay_by_hand(&api, &hired, "salary", current).await;
    set_salary(&api, &hired).await;

    let first = job(&api).await;
    let again = job(&api).await;
    assert_eq!(
        (first.launched, first.skipped_paid, first.failed),
        (0, 1, 0),
        "{first:?}"
    );
    assert_eq!(
        (again.launched, again.skipped_paid, again.failed),
        (0, 1, 0),
        "{again:?}"
    );
    assert_eq!(payments(&api, &hired, "scheduled_salary").await.len(), 1);

    cancel(&api, &hired, &manual).await;
    let freed = job(&api).await;
    let after = job(&api).await;

    assert_eq!(
        (freed.launched, freed.skipped_paid, freed.failed),
        (1, 0, 0),
        "{freed:?}"
    );
    assert_eq!(after.launched, 0, "{after:?}");
    assert_eq!(
        payments(&api, &hired, "scheduled_salary").await,
        [
            (
                year_month(current - Months::new(1)),
                "registered".to_string()
            ),
            (year_month(current), "registered".to_string())
        ],
        "AC-34: the canceled manual payment frees the month, launched once"
    );
}

#[sqlx::test]
async fn qa_an_existing_duplicate_stays_as_it_is(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api).await;
    settle(&api).await;
    let previous = this_month() - Months::new(1);
    let launched = payments(&api, &hired, "scheduled_salary").await;
    assert_eq!(launched.len(), 2, "{launched:?}");
    pay_by_hand(&api, &hired, "salary", previous).await;
    pay_by_hand(&api, &hired, "salary", this_month()).await;

    let counts = job(&api).await;

    assert_eq!(
        (
            counts.launched,
            counts.retried,
            counts.skipped_paid,
            counts.failed
        ),
        (0, 0, 0, 0),
        "{counts:?}"
    );
    assert_eq!(
        payments(&api, &hired, "scheduled_salary").await,
        launched,
        "AC-36: launched months are neither canceled nor launched again"
    );
    assert_eq!(
        payments(&api, &hired, "manual").await,
        [
            (year_month(previous), "registered".to_string()),
            (year_month(this_month()), "registered".to_string())
        ],
        "the manual duplicates stay for the clerk (employee-pay AC-16)"
    );
}
