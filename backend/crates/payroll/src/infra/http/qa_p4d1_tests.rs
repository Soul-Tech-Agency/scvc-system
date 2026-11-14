//! QA [Backend] recheck of payroll P4 delta 1 (ADR 0017 Erratum 1): reconciliation by purpose,
//! net pay, December charges groups, provision statement history, frozen guide period and the
//! employee-field allocation level.

use std::sync::Arc;

use axum::Router;
use axum::http::{Method, StatusCode};
use chrono::NaiveDate;
use serde_json::{Value, json};
use shared_kernel::storage::InMemoryFileStorage;
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::qa_http_tests::{Env, PC, PR, PS, Reply, full, req, rubric_id, send, user};
use super::qa_p4_tests::{
    center, data, get_json, guide_at, put_split, revenue_code, row_of, shares,
};
use crate::application::ports::employee_directory::DirectoryEmployee;
use crate::application::ports::fakes::FakeDirectories;
use crate::application::ports::finance_directory::{FinancePayment, FinanceTitle, PaymentKind};
use crate::application::usecases::net_pay::NetPayPurpose;
use crate::enterprise::value_objects::adjustment_key::thirteenth_first_key;
use crate::farm_2026_10 as brief;
use crate::infra::database::qa_tests::{RESTRICT, fails_in_tx, run_sql};
use crate::infra::database::testing::migrate;

const NOW: &str = "2026-12-28T12:00:00Z";

struct Pay {
    employee: usize,
    kind: PaymentKind,
    month: &'static str,
    amount: i64,
    paid: i64,
    canceled: bool,
}

fn pay(employee: usize, kind: PaymentKind, month: &'static str, amount: i64, paid: i64) -> Pay {
    Pay {
        employee,
        kind,
        month,
        amount,
        paid,
        canceled: false,
    }
}

struct World {
    env: Env,
    partners: Vec<Uuid>,
    titles: Vec<Uuid>,
}

async fn world(
    pool: PgPool,
    payments: &[Pay],
    titles: &[i64],
    field_center: Option<(usize, Uuid)>,
) -> World {
    migrate(&pool).await;
    let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
    let mut directories = FakeDirectories::default()
        .company(a, CompanyKind::Farm)
        .company(b, CompanyKind::Farm);
    let mut employees_a = Vec::new();
    let mut partners = Vec::new();
    for company in [a, b] {
        for (index, employee) in brief::employees().iter().enumerate() {
            let (partner, id) = (Uuid::now_v7(), Uuid::now_v7());
            directories = directories.partner(company, partner, &employee.cpf, employee.name);
            let cost_center_id = field_center
                .filter(|(i, _)| *i == index && company == a)
                .map(|(_, c)| c);
            directories = directories.employee_record(
                company,
                DirectoryEmployee {
                    id,
                    partner_id: partner,
                    registered: true,
                    job_title: "Tratorista".to_string(),
                    admitted_on: "2020-01-01".parse().unwrap(),
                    terminated_on: None,
                    cost_center_id,
                },
            );
            if company == a {
                employees_a.push(id);
                partners.push(partner);
            }
        }
    }
    for item in payments {
        directories = directories.payment(
            a,
            FinancePayment {
                id: Uuid::now_v7(),
                partner_id: partners[item.employee],
                kind: item.kind,
                reference_month: item.month.parse().unwrap(),
                amount: item.amount,
                paid: item.paid,
                due_on: "2026-12-20".parse().unwrap(),
                canceled: item.canceled,
                adjustment_of: None,
            },
        );
    }
    let mut title_ids = Vec::new();
    for total in titles {
        let id = Uuid::now_v7();
        title_ids.push(id);
        directories = directories.title(
            a,
            FinanceTitle {
                id,
                total: *total,
                category_is_payroll: true,
                payee_partner_id: None,
                due_on: "2026-12-20".parse().unwrap(),
                removed: false,
            },
        );
    }
    World {
        env: Env {
            pool,
            a,
            b,
            employees_a,
            directories: Arc::new(directories),
            storage: Arc::new(InMemoryFileStorage::default()),
        },
        partners,
        titles: title_ids,
    }
}

/// (rubric, amount, is_deduction)
type Lines = Vec<(Uuid, i64, bool)>;

async fn post_staff(
    router: &Router,
    env: &Env,
    competence: &str,
    run_type: &str,
    label: Option<&str>,
    staff: &[(usize, Lines)],
) -> Reply {
    let mut earnings_total = 0;
    let mut deductions_total = 0;
    let mut employees = Vec::new();
    for (index, lines) in staff {
        let earnings: i64 = lines.iter().filter(|l| !l.2).map(|l| l.1).sum();
        let deductions: i64 = lines.iter().filter(|l| l.2).map(|l| l.1).sum();
        earnings_total += earnings;
        deductions_total += deductions;
        employees.push(json!({
            "employee_id": env.employees_a[*index], "job_title": "Tratorista", "base_salary": 150_000,
            "monthly_hours": 22_000, "inss_base": earnings, "fgts_base": earnings,
            "fgts_amount": earnings * 8 / 100, "irrf_base": earnings,
            "lines": lines.iter().map(|(r, a, _)| json!({ "rubric_id": r, "reference": null, "amount": a })).collect::<Vec<_>>()
        }));
    }
    send(
        router,
        Some(full(env.a)),
        req(
            Method::POST,
            "/payroll/runs",
            Some(json!({
                "competence": competence, "run_type": run_type, "label": label,
                "reported": { "earnings": earnings_total, "deductions": deductions_total, "net": earnings_total - deductions_total },
                "employees": employees
            })),
        ),
    )
    .await
}

struct Rubrics {
    salary: Uuid,
    vacation: Uuid,
    third: Uuid,
    inss: Uuid,
    thirteenth: Uuid,
}

async fn rubrics(router: &Router, env: &Env) -> Rubrics {
    let register = send(
        router,
        Some(full(env.a)),
        req(
            Method::POST,
            "/payroll/rubrics",
            Some(json!({
                "code": "T13", "description": "13o salario", "nature": "earning", "in_inss_base": true,
                "in_fgts_base": true, "in_irrf_base": true, "management_category": "thirteenth",
                "in_provision_average": false
            })),
        ),
    )
    .await;
    assert_eq!(register.status, StatusCode::CREATED, "{}", register.text());
    Rubrics {
        salary: rubric_id(router, env.a, "8781").await.0,
        vacation: rubric_id(router, env.a, "8783").await.0,
        third: rubric_id(router, env.a, "931").await.0,
        inss: rubric_id(router, env.a, "998").await.0,
        thirteenth: data(&register)["id"].as_str().unwrap().parse().unwrap(),
    }
}

async fn reconcile(router: &Router, env: &Env, competence: &str, run_type: &str) -> Reply {
    get_json(
        router,
        full(env.a),
        &format!("/payroll/reconciliation?competence={competence}&run_type={run_type}"),
    )
    .await
}

fn row_for<'a>(rows: &'a Value, env: &Env, employee: usize) -> &'a Value {
    rows.as_array()
        .unwrap()
        .iter()
        .find(|r| r["employee_id"] == env.employees_a[employee].to_string().as_str())
        .unwrap_or_else(|| panic!("no row for employee {employee} in {rows}"))
}

async fn line_of(env: &Env, employee: usize, competence: &str, run_type: &str) -> (Uuid, Uuid) {
    sqlx::query_as(
        "SELECT e.id, e.partner_id FROM payroll.run_employees e
         JOIN payroll.current_run_versions v ON v.company_id = e.company_id AND v.id = e.run_version_id
         JOIN payroll.runs r ON r.company_id = v.company_id AND r.id = v.run_id
         WHERE e.company_id = $1 AND e.employee_id = $2 AND r.competence = $3::date AND r.run_type = $4",
    )
    .bind(env.a)
    .bind(env.employees_a[employee])
    .bind(competence)
    .bind(run_type)
    .fetch_one(&env.pool)
    .await
    .unwrap()
}

// ----------------------------------------------------------- reconciliation

#[sqlx::test(migrations = false)]
async fn qa_p4d1_monthly_reconciliation_splits_a_line_by_purpose_and_applies_the_action_table(
    pool: PgPool,
) {
    let payments = vec![
        pay(0, PaymentKind::ThirteenthSalary, "2026-10-01", 100_000, 0),
        pay(1, PaymentKind::Salary, "2026-10-01", 150_000, 0),
        pay(2, PaymentKind::Salary, "2026-10-01", 140_000, 0),
        pay(3, PaymentKind::Salary, "2026-10-01", 100_000, 100_000),
        pay(4, PaymentKind::Salary, "2026-10-01", 160_000, 160_000),
    ];
    let w = world(pool, &payments, &[], None).await;
    let (env, router) = (&w.env, w.env.router_at(NOW));
    let r = rubrics(&router, env).await;
    let staff: Vec<(usize, Lines)> = vec![
        (
            0,
            vec![(r.salary, 200_000, false), (r.thirteenth, 100_000, false)],
        ),
        (1, vec![(r.salary, 150_000, false)]),
        (2, vec![(r.salary, 150_000, false)]),
        (3, vec![(r.salary, 150_000, false)]),
        (4, vec![(r.salary, 150_000, false)]),
    ];
    assert_eq!(
        post_staff(&router, env, "2026-10-01", "monthly", None, &staff)
            .await
            .status,
        StatusCode::CREATED
    );

    // Monthly (salary purpose): the 13th part of employee 0 is NOT in the salary net.
    let reply = reconcile(&router, env, "2026-10-01", "monthly").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    let rows = data(&reply);
    assert_eq!(rows.as_array().unwrap().len(), 5);
    let (line0, partner0) = line_of(env, 0, "2026-10-01", "monthly").await;
    let e0 = row_for(&rows, env, 0);
    assert_eq!(
        e0["net"], 200_000,
        "3.000 net with 1.000 of 13th: 2.000 salary"
    );
    assert_eq!(e0["purpose"], "salary");
    assert_eq!(
        e0["action"], "launch",
        "the 13th payment of the same employee does not count as salary"
    );
    assert_eq!(e0["payments"].as_array().unwrap().len(), 0);
    assert_eq!(e0["payment_kind"], "salary");
    assert_eq!(
        e0["adjustment_origin_id"],
        line0.to_string().as_str(),
        "salary keeps the line id as origin"
    );
    assert_eq!(e0["deadline"], "2026-11-06", "5th business day of November");
    assert_eq!(partner0, w.partners[0]);
    let expect = [
        (1, "none", Value::Null),
        (2, "replace", Value::Null),
        (3, "complement", Value::Null),
        (4, "warn_only", json!("paid_above_net")),
    ];
    for (i, action, reason) in expect {
        let row = row_for(&rows, env, i);
        assert_eq!(
            (row["action"].as_str(), &row["blocked_reason"]),
            (Some(action), &reason),
            "employee {i}"
        );
        assert_eq!(row["net"], 150_000);
    }
    assert_eq!(row_for(&rows, env, 2)["difference"], 10_000);

    // First installment of the same monthly lines: only employee 0, 1.000 of 13th, its own key.
    let reply = reconcile(&router, env, "2026-10-01", "thirteenth_first").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    let rows = data(&reply);
    assert_eq!(rows.as_array().unwrap().len(), 1);
    let e0 = row_for(&rows, env, 0);
    assert_eq!(e0["net"], 100_000);
    assert_eq!(e0["purpose"], "thirteenth_first");
    assert_eq!(e0["payment_kind"], "thirteenth_salary");
    assert_eq!(
        e0["action"], "none",
        "the 13th payment matches the 13th part"
    );
    assert_eq!(
        e0["adjustment_origin_id"],
        thirteenth_first_key(line0).to_string().as_str()
    );
    assert_ne!(e0["adjustment_origin_id"], line0.to_string().as_str());
    assert_eq!(e0["origins"][0]["source"], "paid_with_vacation");
    assert_eq!(e0["deadline"], "2026-11-30");

    // Invalid requests.
    assert_eq!(
        reconcile(&router, env, "2026-10-01", "termination")
            .await
            .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        reconcile(&router, env, "2026-12-01", "thirteenth_first")
            .await
            .status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "the 1st installment is January to November"
    );
    assert_eq!(
        reconcile(&router, env, "2026-10-01", "bogus").await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        get_json(
            &router,
            user(env.a, &[PS]),
            "/payroll/reconciliation?competence=2026-10-01"
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    // Another company sees nothing of it.
    let other = get_json(
        &router,
        full(env.b),
        "/payroll/reconciliation?competence=2026-10-01",
    )
    .await;
    assert_eq!(data(&other).as_array().unwrap().len(), 0);
}

#[sqlx::test(migrations = false)]
async fn qa_p4d1_thirteenth_first_installment_with_vacation_and_the_double_payment_warning(
    pool: PgPool,
) {
    let payments = vec![
        pay(0, PaymentKind::ThirteenthSalary, "2026-10-01", 50_000, 0),
        pay(1, PaymentKind::ThirteenthSalary, "2026-10-01", 40_000, 0),
        pay(
            2,
            PaymentKind::ThirteenthSalary,
            "2026-10-01",
            20_000,
            20_000,
        ),
    ];
    let w = world(pool, &payments, &[], None).await;
    let (env, router) = (&w.env, w.env.router_at(NOW));
    let r = rubrics(&router, env).await;
    // October vacation run: three employees, each 13th paid with the vacation (500,00); vacation pay apart.
    let staff: Vec<(usize, Lines)> = (0..3)
        .map(|i| {
            (
                i,
                vec![
                    (r.vacation, 20_000, false),
                    (r.third, 5_000, false),
                    (r.thirteenth, 50_000, false),
                ],
            )
        })
        .collect();
    assert_eq!(
        post_staff(
            &router,
            env,
            "2026-10-01",
            "vacation",
            Some("Ferias QA"),
            &staff
        )
        .await
        .status,
        StatusCode::CREATED
    );

    let reply = reconcile(&router, env, "2026-10-01", "vacation").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    let rows = data(&reply);
    assert_eq!(rows.as_array().unwrap().len(), 3);
    for i in 0..3 {
        let row = row_for(&rows, env, i);
        assert_eq!(
            row["net"], 50_000,
            "only the 13th part is reconciled, never the vacation pay"
        );
        assert_eq!(row["purpose"], "thirteenth_first");
        assert_eq!(row["origins"][0]["source"], "paid_with_vacation");
        let (line, _) = line_of(env, i, "2026-10-01", "vacation").await;
        assert_eq!(
            row["adjustment_origin_id"],
            line.to_string().as_str(),
            "vacation line keeps its own id"
        );
    }
    assert_eq!(row_for(&rows, env, 0)["action"], "none");
    assert_eq!(row_for(&rows, env, 1)["action"], "replace");
    assert_eq!(row_for(&rows, env, 2)["action"], "complement");
    assert_eq!(
        row_for(&rows, env, 0)["deadline"],
        Value::Null,
        "no default due date for a vacation 13th"
    );

    // Employee 0 also receives a real 1st-installment run in September: the same 13th paid twice.
    let first = post_staff(
        &router,
        env,
        "2026-09-01",
        "thirteenth_first",
        None,
        &[(0, vec![(r.thirteenth, 75_000, false)])],
    )
    .await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.text());
    for run_type in ["thirteenth_first", "vacation"] {
        let rows = data(
            &reconcile(
                &router,
                env,
                if run_type == "vacation" {
                    "2026-10-01"
                } else {
                    "2026-09-01"
                },
                run_type,
            )
            .await,
        );
        let row = row_for(&rows, env, 0);
        assert_eq!(row["action"], "warn_only", "{run_type}");
        assert_eq!(row["blocked_reason"], "paid_twice", "{run_type}");
        assert_eq!(row["net"], 125_000, "both sources are summed");
        assert_eq!(row["origins"].as_array().unwrap().len(), 2);
    }
    // Employees without a second source are unaffected.
    let rows = data(&reconcile(&router, env, "2026-10-01", "vacation").await);
    assert_eq!(row_for(&rows, env, 1)["action"], "replace");
}

#[sqlx::test(migrations = false)]
async fn qa_p4d1_thirteenth_second_installment_against_decembers_payments(pool: PgPool) {
    let mut canceled = pay(
        3,
        PaymentKind::ThirteenthSalary,
        "2026-12-01",
        100_000,
        100_000,
    );
    canceled.canceled = true;
    let payments = vec![
        pay(0, PaymentKind::Salary, "2026-12-01", 100_000, 100_000),
        pay(
            0,
            PaymentKind::ThirteenthSalary,
            "2026-11-01",
            100_000,
            100_000,
        ),
        pay(1, PaymentKind::ThirteenthSalary, "2026-12-01", 100_000, 0),
        pay(2, PaymentKind::ThirteenthSalary, "2026-12-01", 90_000, 0),
        pay(
            3,
            PaymentKind::ThirteenthSalary,
            "2026-12-01",
            30_000,
            30_000,
        ),
        canceled,
        pay(
            4,
            PaymentKind::ThirteenthSalary,
            "2026-12-01",
            60_000,
            60_000,
        ),
        pay(
            4,
            PaymentKind::ThirteenthSalary,
            "2026-12-01",
            40_000,
            40_000,
        ),
    ];
    let w = world(pool, &payments, &[], None).await;
    let (env, router) = (&w.env, w.env.router_at(NOW));
    let r = rubrics(&router, env).await;
    let staff: Vec<(usize, Lines)> = (0..5)
        .map(|i| (i, vec![(r.thirteenth, 100_000, false)]))
        .collect();
    assert_eq!(
        post_staff(
            &router,
            env,
            "2026-12-01",
            "thirteenth_second",
            None,
            &staff
        )
        .await
        .status,
        StatusCode::CREATED
    );

    let reply = reconcile(&router, env, "2026-12-01", "thirteenth_second").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    let rows = data(&reply);
    let want = [
        (0, "launch"),
        (1, "none"),
        (2, "replace"),
        (3, "complement"),
        (4, "warn_only"),
    ];
    for (i, action) in want {
        let row = row_for(&rows, env, i);
        assert_eq!(row["action"], action, "employee {i}: {row}");
        assert_eq!(row["purpose"], "thirteenth_second");
        assert_eq!(row["payment_kind"], "thirteenth_salary");
        assert_eq!(row["deadline"], "2026-12-20");
        assert_eq!(row["net"], 100_000);
    }
    assert_eq!(row_for(&rows, env, 4)["blocked_reason"], "several_payments");
    assert_eq!(
        row_for(&rows, env, 0)["payments"].as_array().unwrap().len(),
        0,
        "a salary payment or a November 13th is not the 2nd installment"
    );
    assert_eq!(
        row_for(&rows, env, 3)["payments"].as_array().unwrap().len(),
        1,
        "canceled payments are ignored"
    );
}

// ------------------------------------------------------------------ net pay

fn is_invalid(error: &UseCaseError) -> bool {
    format!("{error:?}").contains("Invalid")
}

#[sqlx::test(migrations = false)]
async fn qa_p4d1_net_pay_by_purpose_requires_payroll_read(pool: PgPool) {
    let w = world(pool, &[], &[], None).await;
    let (env, router) = (&w.env, w.env.router_at(NOW));
    let r = rubrics(&router, env).await;
    let monthly: Vec<(usize, Lines)> = vec![
        (
            0,
            vec![
                (r.salary, 200_000, false),
                (r.thirteenth, 100_000, false),
                (r.inss, 10_000, true),
            ],
        ),
        (1, vec![(r.salary, 150_000, false)]),
    ];
    assert_eq!(
        post_staff(&router, env, "2026-10-01", "monthly", None, &monthly)
            .await
            .status,
        StatusCode::CREATED
    );
    let vacation: Vec<(usize, Lines)> = vec![
        (
            0,
            vec![(r.vacation, 20_000, false), (r.thirteenth, 50_000, false)],
        ),
        (1, vec![(r.vacation, 20_000, false)]),
    ];
    assert_eq!(
        post_staff(
            &router,
            env,
            "2026-10-01",
            "vacation",
            Some("Ferias QA"),
            &vacation
        )
        .await
        .status,
        StatusCode::CREATED
    );
    let second = post_staff(
        &router,
        env,
        "2026-12-01",
        "thirteenth_second",
        None,
        &[(0, vec![(r.thirteenth, 80_000, false)])],
    )
    .await;
    assert_eq!(second.status, StatusCode::CREATED, "{}", second.text());
    let first = post_staff(
        &router,
        env,
        "2026-09-01",
        "thirteenth_first",
        None,
        &[(0, vec![(r.thirteenth, 60_000, false)])],
    )
    .await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.text());

    let actor = full(env.a);
    let ask = |actor: &Actor, partner: Uuid, line: Uuid, purpose: NetPayPurpose| {
        let (pool, actor) = (env.pool.clone(), actor.clone());
        async move { crate::net_pay(&pool, &actor, partner, line, purpose).await }
    };
    let (m0, p0) = line_of(env, 0, "2026-10-01", "monthly").await;
    let (m1, p1) = line_of(env, 1, "2026-10-01", "monthly").await;

    // A monthly line with a 13th part: net 3.000 - INSS 100 = 2.900; 13th 1.000; salary 1.900.
    let salary = ask(&actor, p0, m0, NetPayPurpose::Salary).await.unwrap();
    assert_eq!(
        (salary.amount, salary.purpose),
        (190_000, NetPayPurpose::Salary),
        "net minus the 13th part"
    );
    assert_eq!(salary.origin_id, m0);
    assert_eq!(salary.default_due_on, NaiveDate::from_ymd_opt(2026, 11, 7));
    assert_eq!(
        salary.reference_month,
        NaiveDate::from_ymd_opt(2026, 10, 1).unwrap()
    );
    assert!(salary.current);
    let thirteenth = ask(&actor, p0, m0, NetPayPurpose::ThirteenthFirst)
        .await
        .unwrap();
    assert_eq!(thirteenth.amount, 100_000);
    assert_eq!(thirteenth.origin_id, thirteenth_first_key(m0));
    assert_ne!(
        thirteenth.origin_id, salary.origin_id,
        "two payments, two idempotency keys"
    );
    assert_eq!(
        salary.amount + thirteenth.amount,
        290_000,
        "the two purposes add up to the line net"
    );
    // A monthly line without 13th: salary only.
    assert_eq!(
        ask(&actor, p1, m1, NetPayPurpose::Salary)
            .await
            .unwrap()
            .amount,
        150_000
    );
    assert!(is_invalid(
        &ask(&actor, p1, m1, NetPayPurpose::ThirteenthFirst)
            .await
            .unwrap_err()
    ));
    assert!(is_invalid(
        &ask(&actor, p0, m0, NetPayPurpose::ThirteenthSecond)
            .await
            .unwrap_err()
    ));

    // Vacation line: the 13th part is reconcilable, vacation pay is not, no default due date.
    let (v0, pv0) = line_of(env, 0, "2026-10-01", "vacation").await;
    let (v1, pv1) = line_of(env, 1, "2026-10-01", "vacation").await;
    let vac = ask(&actor, pv0, v0, NetPayPurpose::ThirteenthFirst)
        .await
        .unwrap();
    assert_eq!(
        (vac.amount, vac.origin_id, vac.default_due_on),
        (50_000, v0, None)
    );
    assert!(
        is_invalid(
            &ask(&actor, pv1, v1, NetPayPurpose::ThirteenthFirst)
                .await
                .unwrap_err()
        ),
        "vacation without a 13th"
    );
    assert!(
        is_invalid(
            &ask(&actor, pv0, v0, NetPayPurpose::Salary)
                .await
                .unwrap_err()
        ),
        "vacation pay is never a salary adjustment"
    );

    // 13th runs.
    let (t1, pt1) = line_of(env, 0, "2026-09-01", "thirteenth_first").await;
    let t1_pay = ask(&actor, pt1, t1, NetPayPurpose::ThirteenthFirst)
        .await
        .unwrap();
    assert_eq!(
        (t1_pay.amount, t1_pay.default_due_on),
        (60_000, NaiveDate::from_ymd_opt(2026, 11, 30))
    );
    let (t2, pt2) = line_of(env, 0, "2026-12-01", "thirteenth_second").await;
    let t2_pay = ask(&actor, pt2, t2, NetPayPurpose::ThirteenthSecond)
        .await
        .unwrap();
    assert_eq!(
        (t2_pay.amount, t2_pay.default_due_on),
        (80_000, NaiveDate::from_ymd_opt(2026, 12, 20))
    );
    assert!(is_invalid(
        &ask(&actor, pt2, t2, NetPayPurpose::ThirteenthFirst)
            .await
            .unwrap_err()
    ));

    // Permissions: payroll:read is required (create/summary alone are not enough).
    for held in [vec![], vec![PS], vec![PC], vec!["payroll:update"]] {
        let error = ask(&user(env.a, &held), p0, m0, NetPayPurpose::Salary)
            .await
            .unwrap_err();
        assert!(
            matches!(error, UseCaseError::Forbidden(_)),
            "{held:?}: {error:?}"
        );
    }
    assert!(
        ask(&user(env.a, &[PR]), p0, m0, NetPayPurpose::Salary)
            .await
            .is_ok()
    );
    // Wrong partner, unknown line and another company's actor are 404.
    for (actor, partner, line) in [
        (actor.clone(), p1, m0),
        (actor.clone(), p0, Uuid::now_v7()),
        (full(env.b), p0, m0),
    ] {
        let error = ask(&actor, partner, line, NetPayPurpose::Salary)
            .await
            .unwrap_err();
        assert!(matches!(error, UseCaseError::NotFound(_)), "{error:?}");
    }

    // After a correction the old line is no longer current.
    let correct = send(&router, Some(full(env.a)), req(Method::POST,
        &format!("/payroll/runs/{}/versions", sqlx::query_scalar::<_, Uuid>("SELECT run_id FROM payroll.run_versions WHERE company_id = $1 AND id = (SELECT run_version_id FROM payroll.run_employees WHERE id = $2)").bind(env.a).bind(m0).fetch_one(&env.pool).await.unwrap()),
        Some(json!({
            "base_number": 1, "reason": "ajuste", "reported": { "earnings": 100_000, "deductions": 0, "net": 100_000 },
            "employees": [{ "employee_id": env.employees_a[0], "job_title": "Tratorista", "base_salary": 150_000, "monthly_hours": 22_000,
                "inss_base": 100_000, "fgts_base": 100_000, "fgts_amount": 8_000, "irrf_base": 100_000,
                "lines": [{ "rubric_id": r.salary, "reference": null, "amount": 100_000 }] }]
        })))).await;
    assert_eq!(correct.status, StatusCode::CREATED, "{}", correct.text());
    let stale = ask(&actor, p0, m0, NetPayPurpose::Salary).await.unwrap();
    assert!(
        !stale.current,
        "finance must refuse an adjustment built on a superseded line"
    );
    assert_eq!(
        stale.amount, 190_000,
        "the superseded line still answers what it said"
    );
}

// ------------------------------------------------------- December charges

async fn december_charges(router: &Router, env: &Env, month: &str) -> Value {
    let reply = get_json(
        router,
        full(env.a),
        &format!("/payroll/charges?competence={month}"),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    data(&reply)
}

#[sqlx::test(migrations = false)]
async fn qa_p4d1_december_charges_have_three_groups_and_each_no_breakdown_darf_deducts_its_own_withholdings(
    pool: PgPool,
) {
    // monthly DARF = INSS 200,00 + terceiros 54,00; 13th DARF = INSS 80,00 + terceiros 27,00
    let w = world(pool, &[], &[25_400, 10_700, 40_000, 7_000], None).await;
    let (env, router) = (&w.env, w.env.router_at(NOW));
    let r = rubrics(&router, env).await;
    let monthly: Vec<(usize, Lines)> =
        vec![(0, vec![(r.salary, 200_000, false), (r.inss, 20_000, true)])];
    assert_eq!(
        post_staff(&router, env, "2026-12-01", "monthly", None, &monthly)
            .await
            .status,
        StatusCode::CREATED
    );
    let second: Vec<(usize, Lines)> = vec![(
        0,
        vec![(r.thirteenth, 100_000, false), (r.inss, 8_000, true)],
    )];
    assert_eq!(
        post_staff(
            &router,
            env,
            "2026-12-01",
            "thirteenth_second",
            None,
            &second
        )
        .await
        .status,
        StatusCode::CREATED
    );

    let before = december_charges(&router, env, "2026-12-01").await;
    assert_eq!(
        before["fgts"]["estimated"], 24_000,
        "FGTS: one group over every run of the month (160,00 + 80,00)"
    );
    assert_eq!(before["fgts"]["status"], "no_guide");
    assert_eq!(
        before["social_security"]["estimated"], 5_400,
        "monthly group: 2,7% of 2.000,00, without the 13th run"
    );
    assert_eq!(
        before["social_security_thirteenth"]["estimated"], 2_700,
        "13th group: 2,7% of the 2nd installment run"
    );
    assert_eq!(before["social_security"]["employee_inss"]["run"], 20_000);
    assert_eq!(
        before["social_security_thirteenth"]["employee_inss"]["run"],
        8_000
    );
    assert_eq!(before["social_security"]["status"], "no_guide");
    assert_eq!(before["social_security_thirteenth"]["status"], "no_guide");

    // October (not December) has no 13th group.
    let october = december_charges(&router, env, "2026-10-01").await;
    assert_eq!(october["social_security_thirteenth"], Value::Null);

    let monthly_darf = guide_at(
        &router,
        env,
        "2026-12-01",
        "dctfweb_darf",
        Some("monthly"),
        &[(w.titles[0], "personnel")],
        &[],
    )
    .await;
    assert_eq!(
        monthly_darf.status,
        StatusCode::CREATED,
        "{}",
        monthly_darf.text()
    );
    assert_eq!(data(&monthly_darf)["period"], "monthly");
    let thirteenth_darf = guide_at(
        &router,
        env,
        "2026-12-01",
        "dctfweb_darf",
        Some("thirteenth"),
        &[(w.titles[1], "personnel")],
        &[],
    )
    .await;
    assert_eq!(
        thirteenth_darf.status,
        StatusCode::CREATED,
        "{}",
        thirteenth_darf.text()
    );
    assert_eq!(data(&thirteenth_darf)["period"], "thirteenth");

    let after = december_charges(&router, env, "2026-12-01").await;
    let monthly_group = &after["social_security"];
    let thirteenth_group = &after["social_security_thirteenth"];
    assert_eq!(
        monthly_group["actual"], 5_400,
        "254,00 - 200,00 withheld, once"
    );
    assert_eq!(
        thirteenth_group["actual"], 2_700,
        "107,00 - 80,00 withheld, once"
    );
    assert_eq!(monthly_group["status"], "no_breakdown");
    assert_eq!(thirteenth_group["status"], "no_breakdown");
    assert_eq!(
        (
            monthly_group["difference"].as_i64(),
            thirteenth_group["difference"].as_i64()
        ),
        (Some(0), Some(0))
    );
    assert_eq!(monthly_group["cost_basis"], "guide");
    assert_eq!(after["guides"].as_array().unwrap().len(), 2);
    assert_eq!(
        after["fgts"]["status"], "no_guide",
        "the DARFs never feed the FGTS group"
    );

    // A third DARF in the monthly period stacks in the monthly group only.
    let extra = guide_at(
        &router,
        env,
        "2026-12-01",
        "dctfweb_darf",
        Some("monthly"),
        &[(w.titles[2], "personnel")],
        &[],
    )
    .await;
    assert_eq!(extra.status, StatusCode::CREATED);
    let stacked = december_charges(&router, env, "2026-12-01").await;
    assert_eq!(stacked["social_security_thirteenth"]["actual"], 2_700);
    assert_ne!(stacked["social_security"]["actual"], 5_400);

    // The 13th period exists only for DARFs of December.
    let spare = w.titles[3];
    for (competence, kind) in [
        ("2026-10-01", "dctfweb_darf"),
        ("2026-12-01", "fgts_digital"),
        ("2026-11-01", "darf_irrf"),
    ] {
        let reply = guide_at(
            &router,
            env,
            competence,
            kind,
            Some("thirteenth"),
            &[(spare, "personnel")],
            &[],
        )
        .await;
        assert!(
            reply.status.is_client_error(),
            "{competence} {kind}: {} {}",
            reply.status,
            reply.text()
        );
    }
    let bogus = guide_at(
        &router,
        env,
        "2026-12-01",
        "dctfweb_darf",
        Some("annual"),
        &[(spare, "personnel")],
        &[],
    )
    .await;
    assert!(bogus.status.is_client_error(), "{}", bogus.text());
    let _ = revenue_code;
}

#[sqlx::test(migrations = false)]
async fn qa_p4d1_the_guide_period_is_frozen_and_checked_by_the_database(pool: PgPool) {
    let w = world(pool, &[], &[10_000, 20_000], None).await;
    let (env, router) = (&w.env, w.env.router_at(NOW));
    let _ = rubrics(&router, env).await;
    let guide = guide_at(
        &router,
        env,
        "2026-12-01",
        "dctfweb_darf",
        Some("thirteenth"),
        &[(w.titles[0], "personnel")],
        &[],
    )
    .await;
    assert_eq!(guide.status, StatusCode::CREATED, "{}", guide.text());
    let id = data(&guide)["id"].as_str().unwrap().to_string();

    // No way to change it through the API.
    let patch = send(&router, Some(full(env.a)), req(Method::PATCH, &format!("/payroll/guides/{id}"),
        Some(json!({ "version": 1, "period": "monthly", "titles": [{ "title_id": w.titles[0], "role": "personnel" }] })))).await;
    if patch.status.is_success() {
        assert_eq!(
            data(&patch)["period"],
            "thirteenth",
            "a successful PATCH leaves the period alone"
        );
    } else {
        assert!(patch.status.is_client_error());
    }
    // The database refuses to update it, whatever the path.
    let update = format!("UPDATE payroll.guides SET period = 'monthly' WHERE id = '{id}'");
    assert_eq!(fails_in_tx(&env.pool, &[update]).await.unwrap().0, RESTRICT);
    let both = format!(
        "UPDATE payroll.guides SET period = 'monthly', version = version + 1 WHERE id = '{id}'"
    );
    assert_eq!(fails_in_tx(&env.pool, &[both]).await.unwrap().0, RESTRICT);
    // Allowed state columns still work (removal marker, version).
    let ok = format!("UPDATE payroll.guides SET version = version + 1 WHERE id = '{id}'");
    assert!(fails_in_tx(&env.pool, &[ok]).await.is_none());

    // Check constraints.
    let insert = |period: &str, kind: &str, competence: &str| {
        format!(
            "INSERT INTO payroll.guides (id, company_id, competence, guide_kind, period, version, created_by, created_at)
             VALUES (gen_random_uuid(), '{}', '{competence}', '{kind}', '{period}', 1, '{}', now())",
            env.a, env.a
        )
    };
    for (period, kind, competence, why) in [
        ("annual", "dctfweb_darf", "2026-12-01", "unknown value"),
        ("thirteenth", "dctfweb_darf", "2026-11-01", "not December"),
        (
            "thirteenth",
            "fgts_digital",
            "2026-12-01",
            "FGTS has no 13th period",
        ),
        ("thirteenth", "other", "2026-12-01", "other kind"),
    ] {
        let (code, _) = fails_in_tx(&env.pool, &[insert(period, kind, competence)])
            .await
            .unwrap_or_else(|| panic!("{why} accepted"));
        assert_eq!(code, "23514", "{why}");
    }
    assert!(
        fails_in_tx(
            &env.pool,
            &[insert("thirteenth", "darf_irrf", "2026-12-01")]
        )
        .await
        .is_none()
    );
    assert!(
        fails_in_tx(
            &env.pool,
            &[insert("monthly", "fgts_digital", "2026-03-01")]
        )
        .await
        .is_none()
    );
    // The default is monthly for guides recorded without a period.
    let plain = guide_at(
        &router,
        env,
        "2026-12-01",
        "dctfweb_darf",
        None,
        &[(w.titles[1], "personnel")],
        &[],
    )
    .await;
    assert_eq!(data(&plain)["period"], "monthly");
    let _ = run_sql;
}

// ---------------------------------------------------- provisions statement

async fn statement(router: &Router, env: &Env) -> Vec<Value> {
    let reply = get_json(
        router,
        full(env.a),
        &format!(
            "/payroll/provisions/{}?from=2026-08-01&to=2026-10-01",
            env.employees_a[0]
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    data(&reply).as_array().unwrap().clone()
}

const FIELDS: [&str; 4] = [
    "vacation",
    "vacation_charges",
    "thirteenth",
    "thirteenth_charges",
];

/// Rows are signed by kind: openings and accruals add, consumption rows subtract.
fn signed_sum(rows: &[Value]) -> [i64; 4] {
    let mut total = [0i64; 4];
    for row in rows {
        let sign = match row["kind"].as_str().unwrap() {
            "opening" | "accrual" => 1,
            "consumption" | "consumption_adjustment" | "consumption_reversal" => -1,
            other => panic!("unknown kind {other}"),
        };
        for (slot, field) in total.iter_mut().zip(FIELDS) {
            *slot += sign * row["amounts"][field].as_i64().unwrap();
        }
    }
    total
}

async fn derived_balance(router: &Router, env: &Env) -> [i64; 4] {
    let reply = get_json(
        router,
        full(env.a),
        "/payroll/provisions?competence=2026-10-01",
    )
    .await;
    let rows = data(&reply);
    let row = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["employee_id"] == env.employees_a[0].to_string().as_str())
        .unwrap()
        .clone();
    let mut out = [0i64; 4];
    for (slot, field) in out.iter_mut().zip(FIELDS) {
        *slot = row["balance"][field].as_i64().unwrap();
    }
    out
}

#[sqlx::test(migrations = false)]
async fn qa_p4d1_the_statement_rows_sum_to_the_balance_across_record_correct_reverse_and_rerecord(
    pool: PgPool,
) {
    let w = world(pool, &[], &[], None).await;
    let (env, router) = (&w.env, w.env.router_at(NOW));
    let r = rubrics(&router, env).await;
    for month in ["2026-08-01", "2026-09-01", "2026-10-01"] {
        let reply = post_staff(
            &router,
            env,
            month,
            "monthly",
            None,
            &[(0, vec![(r.salary, 150_000, false)])],
        )
        .await;
        assert_eq!(reply.status, StatusCode::CREATED);
    }
    let kinds = |rows: &[Value]| -> Vec<String> {
        rows.iter()
            .map(|r| r["kind"].as_str().unwrap().to_string())
            .collect()
    };
    let check = |rows: Vec<Value>, balance: [i64; 4], note: &'static str| {
        assert_eq!(
            signed_sum(&rows),
            balance,
            "{note}: rows sum to the derived balance"
        );
        let last = rows.last().unwrap();
        for (field, expected) in FIELDS.iter().zip(balance) {
            assert_eq!(
                last["balance"][field].as_i64().unwrap(),
                expected,
                "{note}: running balance of the last row ({field})"
            );
        }
    };
    // Accruals only.
    let rows = statement(&router, env).await;
    assert_eq!(kinds(&rows), ["accrual", "accrual", "accrual"]);
    check(rows, derived_balance(&router, env).await, "accruals");

    // Record: vacation 200,00 -> a "consumption" row sourced to the vacation run, version 1.
    let vacation = |amount: i64| vec![(0usize, vec![(r.vacation, amount, false)])];
    let created = post_staff(
        &router,
        env,
        "2026-10-01",
        "vacation",
        Some("Ferias QA"),
        &vacation(20_000),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text());
    let rows = statement(&router, env).await;
    assert_eq!(
        kinds(&rows),
        ["accrual", "accrual", "accrual", "consumption"]
    );
    let consumption = rows.last().unwrap();
    assert_eq!(
        (
            consumption["run_type"].as_str(),
            consumption["version"].as_i64()
        ),
        (Some("vacation"), Some(1))
    );
    assert!(consumption["recorded_at"].is_string());
    assert_eq!(consumption["amounts"]["vacation"], 20_000);
    check(rows, derived_balance(&router, env).await, "record");

    // Correct up to 300,00: an adjustment of +100,00 (version 2).
    let run: Uuid = sqlx::query_scalar(
        "SELECT id FROM payroll.runs WHERE company_id = $1 AND label = 'Ferias QA'",
    )
    .bind(env.a)
    .fetch_one(&env.pool)
    .await
    .unwrap();
    let body = |base: i32, amount: i64, rubric: Uuid| {
        json!({
            "base_number": base, "reason": "ajuste", "reported": { "earnings": amount, "deductions": 0, "net": amount },
            "employees": [{ "employee_id": env.employees_a[0], "job_title": "Tratorista", "base_salary": 150_000, "monthly_hours": 22_000,
                "inss_base": amount, "fgts_base": amount, "fgts_amount": amount * 8 / 100, "irrf_base": amount,
                "lines": [{ "rubric_id": rubric, "reference": null, "amount": amount }] }]
        })
    };
    let up = send(
        &router,
        Some(full(env.a)),
        req(
            Method::POST,
            &format!("/payroll/runs/{run}/versions"),
            Some(body(1, 30_000, r.vacation)),
        ),
    )
    .await;
    assert_eq!(up.status, StatusCode::CREATED, "{}", up.text());
    let rows = statement(&router, env).await;
    assert_eq!(
        kinds(&rows),
        [
            "accrual",
            "accrual",
            "accrual",
            "consumption",
            "consumption_adjustment"
        ]
    );
    let adjustment = rows.last().unwrap();
    assert_eq!(
        (
            adjustment["amounts"]["vacation"].as_i64(),
            adjustment["version"].as_i64()
        ),
        (Some(10_000), Some(2))
    );
    check(rows, derived_balance(&router, env).await, "correct up");

    // Correct down to 150,00: a negative adjustment (version 3).
    let down = send(
        &router,
        Some(full(env.a)),
        req(
            Method::POST,
            &format!("/payroll/runs/{run}/versions"),
            Some(body(2, 15_000, r.vacation)),
        ),
    )
    .await;
    assert_eq!(down.status, StatusCode::CREATED, "{}", down.text());
    let rows = statement(&router, env).await;
    assert_eq!(rows.last().unwrap()["amounts"]["vacation"], -15_000);
    assert_eq!(rows.last().unwrap()["kind"], "consumption_adjustment");
    check(rows, derived_balance(&router, env).await, "correct down");

    // Correcting the same consumption to the same value adds no row (no change).
    let same = send(
        &router,
        Some(full(env.a)),
        req(
            Method::POST,
            &format!("/payroll/runs/{run}/versions"),
            Some(body(3, 15_000, r.vacation)),
        ),
    )
    .await;
    assert_eq!(same.status, StatusCode::CREATED);
    let rows = statement(&router, env).await;
    assert_eq!(rows.len(), 6, "an unchanged consumption leaves no new row");
    check(
        rows,
        derived_balance(&router, env).await,
        "no-op correction",
    );

    // Reverse (version 5): an "estorno" row that gives the whole consumption back.
    let reversed = send(
        &router,
        Some(full(env.a)),
        req(
            Method::POST,
            &format!("/payroll/runs/{run}/reverse"),
            Some(json!({ "base_number": 4, "reason": "lancada errada" })),
        ),
    )
    .await;
    assert_eq!(reversed.status, StatusCode::CREATED, "{}", reversed.text());
    let rows = statement(&router, env).await;
    let estorno = rows.last().unwrap();
    assert_eq!(estorno["kind"], "consumption_reversal");
    assert_eq!(estorno["amounts"]["vacation"], -15_000);
    let balance = derived_balance(&router, env).await;
    check(rows.clone(), balance, "reverse");
    let before_vacation = signed_sum(&rows[..3]);
    assert_eq!(
        balance, before_vacation,
        "after the reversal the balance equals the accruals alone"
    );

    // Re-record after the reversal: a new "consumption" row, version 6.
    let again = send(
        &router,
        Some(full(env.a)),
        req(
            Method::POST,
            &format!("/payroll/runs/{run}/versions"),
            Some(body(5, 25_000, r.vacation)),
        ),
    )
    .await;
    assert_eq!(again.status, StatusCode::CREATED, "{}", again.text());
    let rows = statement(&router, env).await;
    let last = rows.last().unwrap();
    assert_eq!(
        (
            last["kind"].as_str(),
            last["amounts"]["vacation"].as_i64(),
            last["version"].as_i64()
        ),
        (Some("consumption"), Some(25_000), Some(6))
    );
    check(rows, derived_balance(&router, env).await, "re-record");

    // A 13th paid with the vacation consumes the 13th too; the invariant holds on both fields.
    let mixed = post_staff(
        &router,
        env,
        "2026-10-01",
        "advance",
        None,
        &[(
            0,
            vec![(r.thirteenth, 40_000, false), (r.vacation, 5_000, false)],
        )],
    )
    .await;
    assert_eq!(mixed.status, StatusCode::CREATED, "{}", mixed.text());
    let rows = statement(&router, env).await;
    check(
        rows,
        derived_balance(&router, env).await,
        "13th and vacation",
    );
    // Statement requires payroll:read.
    assert_eq!(
        get_json(
            &router,
            user(env.a, &[PS]),
            &format!(
                "/payroll/provisions/{}?from=2026-08-01&to=2026-10-01",
                env.employees_a[0]
            )
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
}

// ------------------------------------------ employee-field allocation level

#[sqlx::test(migrations = false)]
async fn qa_p4d1_the_employee_field_level_sits_between_the_default_and_administrativo(
    pool: PgPool,
) {
    migrate(&pool).await;
    let field_center = Uuid::now_v7();
    // The company is not known yet: insert the centre after the world is built, using its id.
    let w = {
        let w = world(pool, &[], &[], Some((0, field_center))).await;
        run_sql(
            &w.env.pool,
            format!(
                "INSERT INTO payroll.cost_centers (id, company_id, kind, name, name_key, version, created_at)
                 VALUES ('{field_center}', '{}', 'machine', 'Trator do campo', 'trator do campo', 1, now())",
                w.env.a
            ),
        )
        .await;
        w
    };
    let (env, router) = (&w.env, w.env.router_at(NOW));
    let r = rubrics(&router, env).await;
    let silo = center(&router, env, "Silo QA").await;
    let admin: Uuid = {
        let list = data(&get_json(&router, full(env.a), "/payroll/cost-centers").await);
        list.as_array()
            .unwrap()
            .iter()
            .find(|c| c["system"] == true)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap()
    };
    let (with_field, without) = (env.employees_a[0], env.employees_a[1]);

    // Nothing allocated, a future month: the staff field applies (not pending); no field falls to Administrativo (pending).
    let row = row_of(&router, env, "2027-02-01", with_field).await;
    assert_eq!(
        (row["source"].as_str(), row["pending"].as_bool()),
        (Some("employee_field"), Some(false))
    );
    assert_eq!(shares(&row), vec![(field_center.to_string(), 10_000)]);
    let row = row_of(&router, env, "2027-02-01", without).await;
    assert_eq!(
        (row["source"].as_str(), row["pending"].as_bool()),
        (Some("fallback"), Some(true))
    );
    assert_eq!(shares(&row), vec![(admin.to_string(), 10_000)]);

    // Recording October writes the month snapshot with the origin of each employee.
    let staff: Vec<(usize, Lines)> = vec![
        (0, vec![(r.salary, 100_000, false)]),
        (1, vec![(r.salary, 100_000, false)]),
    ];
    assert_eq!(
        post_staff(&router, env, "2026-10-01", "monthly", None, &staff)
            .await
            .status,
        StatusCode::CREATED
    );
    let origins: Vec<(Uuid, String)> = sqlx::query_as("SELECT employee_id, origin FROM payroll.allocations WHERE company_id = $1 AND scope = 'month' AND valid_from = '2026-10-01'")
        .bind(env.a).fetch_all(&env.pool).await.unwrap();
    assert!(
        origins.contains(&(with_field, "employee_field".to_string())),
        "{origins:?}"
    );
    assert!(
        origins.contains(&(without, "fallback".to_string())),
        "{origins:?}"
    );
    let snap = row_of(&router, env, "2026-10-01", with_field).await;
    assert_eq!(
        (snap["source"].as_str(), snap["pending"].as_bool()),
        (Some("month"), Some(false))
    );
    assert_eq!(shares(&snap), vec![(field_center.to_string(), 10_000)]);
    let snap = row_of(&router, env, "2026-10-01", without).await;
    assert_eq!(
        (snap["source"].as_str(), snap["pending"].as_bool()),
        (Some("month"), Some(true))
    );

    // A default beats the staff field; a month override beats the default; clearing returns step by step.
    let default = put_split(
        &router,
        env,
        with_field,
        "default",
        "2027-01-01",
        &[(silo, 10_000)],
    )
    .await;
    assert_eq!(default.status, StatusCode::CREATED, "{}", default.text());
    let row = row_of(&router, env, "2027-02-01", with_field).await;
    assert_eq!(row["source"], "default");
    assert_eq!(shares(&row), vec![(silo.to_string(), 10_000)]);
    // Before the default's start the field still applies.
    assert_eq!(
        row_of(&router, env, "2026-12-01", with_field).await["source"],
        "employee_field"
    );
    let month = put_split(
        &router,
        env,
        with_field,
        "month",
        "2027-02-01",
        &[(field_center, 4_000), (silo, 6_000)],
    )
    .await;
    assert_eq!(month.status, StatusCode::CREATED, "{}", month.text());
    assert_eq!(
        row_of(&router, env, "2027-02-01", with_field).await["source"],
        "month"
    );
    let cleared = send(
        &router,
        Some(full(env.a)),
        req(
            Method::DELETE,
            &format!("/payroll/allocations/{with_field}/months/2027-02-01"),
            None,
        ),
    )
    .await;
    assert!(cleared.status.is_success(), "{}", cleared.text());
    assert_eq!(
        row_of(&router, env, "2027-02-01", with_field).await["source"],
        "default"
    );

    // A removed field cost centre no longer applies: the employee falls to Administrativo, pending.
    let removed = send(
        &router,
        Some(full(env.a)),
        req(
            Method::DELETE,
            &format!("/payroll/cost-centers/{field_center}"),
            None,
        ),
    )
    .await;
    assert!(removed.status.is_success(), "{}", removed.text());
    let row = row_of(&router, env, "2026-12-01", with_field).await;
    assert_eq!(
        (row["source"].as_str(), row["pending"].as_bool()),
        (Some("fallback"), Some(true))
    );
    assert_eq!(shares(&row), vec![(admin.to_string(), 10_000)]);
}
