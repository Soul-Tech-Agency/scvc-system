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
                "salary_category_id": category_id,
                "previous_month_paid": false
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
            Some(json!({ "salary": 300_000, "salary_category_id": hired.category_id, "previous_month_paid": false })),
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
    let companies = std::sync::Arc::new(crate::adapters::PartyCompanyDirectory::new(
        api.pool.clone(),
    ));
    let counts = staff::launch_salaries(api.pool.clone(), finance, companies, None)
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

/// A manual Salário of `reference` stored before the release (AC-36), written straight to the
/// tables as the old manual registration did: a registered payment with origin `manual` and its
/// single-installment payable, beside the automatic launch of the same month.
async fn seed_stored_manual_salary(api: &Running, hired: &Hired, reference: NaiveDate) {
    let company: uuid::Uuid = hired.company.parse().unwrap();
    let employee: uuid::Uuid = hired.partner_id.parse().unwrap();
    let category: uuid::Uuid = hired.category_id.parse().unwrap();
    let payment = uuid::Uuid::now_v7();
    let title = uuid::Uuid::now_v7();
    let due_on = this_month();
    let mut tx = api.pool.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO finance.employee_payments
           (id, company_id, employee_id, kind, reference_month, amount, half_days, due_on,
            category_id, notes, status, version, created_at, origin, origin_id)
         VALUES ($1, $2, $3, 'salary', $4, 150000, NULL, $5, $6, NULL, 'registered', 1, now(),
                 'manual', NULL)",
    )
    .bind(payment)
    .bind(company)
    .bind(employee)
    .bind(reference)
    .bind(due_on)
    .bind(category)
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.titles
           (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
            version, created_at, deleted_at, planting_id, fiscal_invoice_id)
         VALUES ($1, $2, 'payable', $3, 'Salário', $4, 'employee_payment', $5, 1, now(), NULL,
                 NULL, NULL)",
    )
    .bind(title)
    .bind(company)
    .bind(employee)
    .bind(category)
    .bind(payment)
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
         VALUES ($1, $2, 1, $3, 150000, 0)",
    )
    .bind(title)
    .bind(company)
    .bind(due_on)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

#[sqlx::test]
async fn qa_an_existing_duplicate_stays_as_it_is(pool: PgPool) {
    let api = Running::start(pool).await;
    let hired = hire(&api).await;
    settle(&api).await;
    let previous = this_month() - Months::new(1);
    let launched = payments(&api, &hired, "scheduled_salary").await;
    assert_eq!(launched.len(), 2, "{launched:?}");
    // AC-36 (PO ruling after S1b): the pair was stored before the release, so it is seeded in the
    // database, not registered through the API (that is AC-35's case, which cancels the launch:
    // `qa_74_s2_staff::qa_s1b_e2e_a_manual_salario_replaces_the_automatic_launch`).
    seed_stored_manual_salary(&api, &hired, previous).await;
    seed_stored_manual_salary(&api, &hired, this_month()).await;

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

// ---- Calibre, on a506cf70: CR M1 / ADR 0015 Delta A.3 end to end ----

async fn new_category(api: &Running, hired: &Hired, name: &str) -> String {
    let (status, _, category) = api
        .call(
            "POST",
            "/categories",
            Some(&hired.token),
            Some(&hired.company),
            Some(json!({ "name": name, "kind": "expense" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{category}");
    category["data"]["id"].as_str().unwrap().to_string()
}

/// Both launch requests of a new hire are refused by finance for real: the salary category is
/// removed before they are delivered (`not_found`). Returns a live category for what follows.
async fn hire_with_both_months_rejected(api: &Running) -> (Hired, String) {
    let hired = hire(api).await;
    let (status, _, body) = api
        .call(
            "DELETE",
            &format!("/categories/{}", hired.category_id),
            Some(&hired.token),
            Some(&hired.company),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    settle(api).await;
    assert_eq!(
        ledger(api).await,
        [
            (
                year_month(this_month() - Months::new(1)),
                "rejected".to_string(),
                1
            ),
            (year_month(this_month()), "rejected".to_string(), 1)
        ]
    );
    let live = new_category(api, &hired, "Salários CLT 2").await;
    (hired, live)
}

async fn pay_salary_by_hand(
    api: &Running,
    hired: &Hired,
    category: &str,
    reference: NaiveDate,
) -> String {
    let (status, _, paid) = api
        .call(
            "POST",
            "/employee-payments",
            Some(&hired.token),
            Some(&hired.company),
            Some(json!({
                "employee_id": hired.partner_id,
                "kind": "salary",
                "reference_month": year_month(reference),
                "amount": 300_000,
                "due_on": this_month().to_string(),
                "category_id": category
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{paid}");
    paid["data"]["id"].as_str().unwrap().to_string()
}

/// (reference month, status, attempts) of the staff ledger rows, by reference month.
async fn ledger(api: &Running) -> Vec<(String, String, i32)> {
    sqlx::query_as::<_, (NaiveDate, String, i32)>(
        "SELECT reference_month, status, attempts FROM staff.salary_launches ORDER BY reference_month",
    )
    .fetch_all(&api.pool)
    .await
    .unwrap()
    .into_iter()
    .map(|(month, status, attempts)| (year_month(month), status, attempts))
    .collect()
}

/// The 12 h retry delay of a rejected row, passed.
async fn age_rejections(api: &Running) {
    sqlx::query(
        "UPDATE staff.salary_launches SET last_requested_at = last_requested_at - interval '13 hours' \
         WHERE status = 'rejected'",
    )
    .execute(&api.pool)
    .await
    .unwrap();
}

async fn patch(api: &Running, hired: &Hired, body: serde_json::Value) {
    let (status, _, answer) = api
        .call(
            "PATCH",
            &format!("/employees/{}", hired.employee_id),
            Some(&hired.token),
            Some(&hired.company),
            Some(body),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    settle(api).await;
}

/// Delta A.3 tests 1, 3 and 4 with the real adapter: the daily job does not ask a rejected
/// month again while its reference month has a registered manual Salário; the unpaid one is
/// asked; once the manual payment is canceled, the month is asked again.
#[sqlx::test]
async fn qa_m1_the_job_does_not_ask_a_rejected_month_paid_by_hand_until_it_is_canceled(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let (hired, live) = hire_with_both_months_rejected(&api).await;
    let previous = this_month() - Months::new(1);
    let manual = pay_salary_by_hand(&api, &hired, &live, previous).await;
    age_rejections(&api).await;

    let paid = job(&api).await;

    assert_eq!(
        (paid.retried, paid.skipped_paid, paid.launched, paid.failed),
        (1, 1, 0, 0),
        "{paid:?}"
    );
    assert_eq!(
        ledger(&api).await,
        [
            (year_month(previous), "rejected".to_string(), 1),
            (year_month(this_month()), "rejected".to_string(), 2)
        ],
        "the paid month is not written; the unpaid one was asked (and refused again)"
    );
    assert!(payments(&api, &hired, "scheduled_salary").await.is_empty());

    cancel(&api, &hired, &manual).await;
    age_rejections(&api).await;
    let freed = job(&api).await;

    assert_eq!((freed.retried, freed.skipped_paid), (2, 0), "{freed:?}");
    assert_eq!(
        ledger(&api).await,
        [
            (year_month(previous), "rejected".to_string(), 2),
            (year_month(this_month()), "rejected".to_string(), 3)
        ]
    );
}

/// Delta A.3 test 2 with the real adapter, the reviewer's trigger: the clerk fixes the category
/// after paying the rejected month by hand. The terms change asks only the unpaid month, so no
/// second registered Salário exists for the paid one; the manual payment canceled, the next
/// terms change launches it.
#[sqlx::test]
async fn qa_m1_a_category_fix_does_not_launch_a_rejected_month_paid_by_hand(pool: PgPool) {
    let api = Running::start(pool).await;
    let (hired, live) = hire_with_both_months_rejected(&api).await;
    let previous = this_month() - Months::new(1);
    let manual = pay_salary_by_hand(&api, &hired, &live, previous).await;

    patch(&api, &hired, json!({ "salary_category_id": live })).await;

    assert_eq!(
        payments(&api, &hired, "scheduled_salary").await,
        [(year_month(this_month()), "registered".to_string())],
        "AC-33: the month paid by hand is not launched again"
    );
    assert_eq!(
        payments(&api, &hired, "manual").await,
        [(year_month(previous), "registered".to_string())]
    );
    assert_eq!(
        ledger(&api).await,
        [
            (year_month(previous), "rejected".to_string(), 1),
            (year_month(this_month()), "launched".to_string(), 2)
        ]
    );

    cancel(&api, &hired, &manual).await;
    patch(&api, &hired, json!({ "salary": 310_000 })).await;

    assert_eq!(
        payments(&api, &hired, "scheduled_salary").await,
        [
            (year_month(previous), "registered".to_string()),
            (year_month(this_month()), "registered".to_string())
        ],
        "AC-34: canceled, the month is owed again and launched once"
    );
}
