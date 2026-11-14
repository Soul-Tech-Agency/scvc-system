//! QA [Backend]: `find_payroll_employees` (ADR 0017 Amendment 6) on real PostgreSQL. Each
//! negative control runs the production statement with ONE predicate removed (the statement text
//! is cut out of `payroll_queries.rs` itself), on the same seed, and must return the row that
//! the real statement hides: it proves the seed can see the defect the real tests guard against.

use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

use super::payroll_queries::{PayrollEmployee, find_payroll_employees};
use super::testing::migrate;

const SOURCE: &str = include_str!("payroll_queries.rs");

/// The production statement whose text contains `marker`, with `remove` cut out of it.
fn mutated(marker: &str, remove: &str) -> String {
    let code = SOURCE.split("#[cfg(test)]").next().unwrap();
    let at = code
        .find(marker)
        .unwrap_or_else(|| panic!("no statement with {marker}"));
    let start = code[..at].rfind('"').unwrap() + 1;
    let end = at + code[at..].find('"').unwrap();
    let statement = &code[start..end];
    assert!(statement.contains(remove), "{remove} not in {statement}");
    statement.replacen(remove, "TRUE", 1)
}

fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

#[allow(clippy::too_many_arguments)]
async fn employee(
    pool: &PgPool,
    company_id: Uuid,
    partner_id: Uuid,
    kind: &str,
    job_title: &str,
    admitted_on: &str,
    terminated_on: Option<&str>,
    removed: bool,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO staff.employees
           (id, company_id, partner_id, kind, job_title, admitted_on, terminated_on,
            version, created_at, deleted_at)
         VALUES ($1, $2, $3, $4, $5, $6::date, $7::date, 1, now(),
                 CASE WHEN $8 THEN now() END)",
    )
    .bind(id)
    .bind(company_id)
    .bind(partner_id)
    .bind(kind)
    .bind(job_title)
    .bind(admitted_on)
    .bind(terminated_on)
    .bind(removed)
    .execute(pool)
    .await
    .unwrap();
    id
}

struct World {
    company: Uuid,
    elsewhere: Uuid,
    current: Uuid,
    terminated: Uuid,
    contractor: Uuid,
    removed: Uuid,
    theirs: Uuid,
    current_partner: Uuid,
}

async fn world(pool: &PgPool) -> World {
    migrate(pool).await;
    let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
    let current_partner = Uuid::now_v7();
    // admitted in a different order than inserted, so the order is the query's
    let contractor = employee(
        pool,
        company,
        Uuid::now_v7(),
        "contractor",
        "Consultor",
        "2026-02-01",
        None,
        false,
    )
    .await;
    let terminated = employee(
        pool,
        company,
        Uuid::now_v7(),
        "day_laborer",
        "Diarista",
        "2024-05-10",
        Some("2026-06-30"),
        false,
    )
    .await;
    let current = employee(
        pool,
        company,
        current_partner,
        "registered",
        "Tratorista",
        "2025-03-01",
        None,
        false,
    )
    .await;
    let removed = employee(
        pool,
        company,
        Uuid::now_v7(),
        "registered",
        "Ex-gerente",
        "2023-01-02",
        Some("2025-01-31"),
        true,
    )
    .await;
    let theirs = employee(
        pool,
        elsewhere,
        Uuid::now_v7(),
        "registered",
        "De outra empresa",
        "2024-01-01",
        None,
        false,
    )
    .await;
    World {
        company,
        elsewhere,
        current,
        terminated,
        contractor,
        removed,
        theirs,
        current_partner,
    }
}

fn ids(rows: &[PayrollEmployee]) -> Vec<Uuid> {
    rows.iter().map(|row| row.id).collect()
}

#[sqlx::test(migrations = false)]
async fn without_ids_the_company_employees_not_removed_come_in_admission_order(pool: PgPool) {
    let w = world(&pool).await;

    let rows = find_payroll_employees(&pool, w.company, None)
        .await
        .unwrap();

    // the terminated employee (not removed) stays: payroll still pays the last months
    assert_eq!(ids(&rows), [w.terminated, w.current, w.contractor]);
    assert!(!ids(&rows).contains(&w.removed), "a removed employee");
    assert!(
        !ids(&rows).contains(&w.theirs),
        "another company's employee"
    );
    assert_eq!(rows[0].terminated_on, Some(date("2026-06-30")));
    assert_eq!(rows[0].kind, "day_laborer");
    assert_eq!(rows[1].partner_id, w.current_partner);
    assert_eq!(rows[1].job_title, "Tratorista");
    assert_eq!(rows[1].admitted_on, date("2025-03-01"));
    assert_eq!(rows[2].kind, "contractor");
    // the other company sees only its own
    let theirs = find_payroll_employees(&pool, w.elsewhere, None)
        .await
        .unwrap();
    assert_eq!(ids(&theirs), [w.theirs]);
}

#[sqlx::test(migrations = false)]
async fn with_ids_the_removed_are_included_and_other_companies_and_unknown_ids_are_not(
    pool: PgPool,
) {
    let w = world(&pool).await;

    let rows = find_payroll_employees(
        &pool,
        w.company,
        Some(&[w.removed, w.current, w.theirs, Uuid::now_v7(), w.current]),
    )
    .await
    .unwrap();

    // removed IS included (history), ordered by admission, a repeated id comes back once
    assert_eq!(ids(&rows), [w.removed, w.current]);
    assert_eq!(rows[0].job_title, "Ex-gerente");
    assert_eq!(rows[0].terminated_on, Some(date("2025-01-31")));
    // an id that exists only in another company answers nothing
    let only_theirs = find_payroll_employees(&pool, w.company, Some(&[w.theirs]))
        .await
        .unwrap();
    assert!(only_theirs.is_empty());
    assert!(
        find_payroll_employees(&pool, w.company, Some(&[]))
            .await
            .unwrap()
            .is_empty()
    );
}

/// Negative control, without ids: the same statement WITHOUT `deleted_at IS NULL` returns the
/// removed employee, and without the company predicate the other company's.
#[sqlx::test(migrations = false)]
async fn control_without_ids_the_seed_would_show_a_removed_and_a_foreign_employee(pool: PgPool) {
    let w = world(&pool).await;
    let marker = "WHERE company_id = $1 AND deleted_at IS NULL";

    let no_removed_filter: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(
        mutated(marker, "deleted_at IS NULL").replace(
            "SELECT id, partner_id, kind, job_title, admitted_on, terminated_on",
            "SELECT id",
        ),
    ))
    .bind(w.company)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(no_removed_filter.contains(&w.removed));

    let no_company_filter: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(
        mutated(marker, "company_id = $1")
            .replace(
                "SELECT id, partner_id, kind, job_title, admitted_on, terminated_on",
                "SELECT id",
            )
            .replace("TRUE AND deleted_at", "$1::uuid IS NOT NULL AND deleted_at"),
    ))
    .bind(w.company)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(no_company_filter.contains(&w.theirs));
}

/// Negative control, with ids: without the company predicate another company's id is returned.
#[sqlx::test(migrations = false)]
async fn control_with_ids_the_seed_would_show_a_foreign_employee(pool: PgPool) {
    let w = world(&pool).await;
    let marker = "WHERE company_id = $1 AND id = ANY($2)";
    let statement = mutated(marker, "company_id = $1")
        .replace(
            "SELECT id, partner_id, kind, job_title, admitted_on, terminated_on",
            "SELECT id",
        )
        .replace("TRUE AND id", "$1::uuid IS NOT NULL AND id");

    let found: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(statement))
        .bind(w.company)
        .bind(vec![w.theirs])
        .fetch_all(&pool)
        .await
        .unwrap();

    assert_eq!(found, [w.theirs]);
}
