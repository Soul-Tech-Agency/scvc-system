//! QA [Backend]: `find_field` (ADR 0017 Amendment 6) on real PostgreSQL, with a negative control
//! per predicate (the production statement with one predicate removed returns the hidden row).

use sqlx::PgPool;
use uuid::Uuid;

use super::payroll_queries::{PayrollField, find_field};
use super::testing::migrate;

const SOURCE: &str = include_str!("payroll_queries.rs");

fn mutated(remove: &str, keep_bind: &str) -> String {
    let code = SOURCE.split("#[cfg(test)]").next().unwrap();
    let at = code.find("FROM farming.fields").unwrap();
    let start = code[..at].rfind('"').unwrap() + 1;
    let end = at + code[at..].find('"').unwrap();
    let statement = &code[start..end];
    assert!(statement.contains(remove), "{remove} not in {statement}");
    statement.replacen(remove, keep_bind, 1)
}

async fn field(pool: &PgPool, company_id: Uuid, name: &str, removed: bool) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO farming.fields (id, company_id, name, area_m2, created_at, deleted_at)
         VALUES ($1, $2, $3, 10000, now(), CASE WHEN $4 THEN now() END)",
    )
    .bind(id)
    .bind(company_id)
    .bind(name)
    .bind(removed)
    .execute(pool)
    .await
    .unwrap();
    id
}

struct World {
    company: Uuid,
    elsewhere: Uuid,
    ours: Uuid,
    removed: Uuid,
    theirs: Uuid,
}

async fn world(pool: &PgPool) -> World {
    migrate(pool).await;
    let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
    let ours = field(pool, company, "Talhão Água Boa", false).await;
    let removed = field(pool, company, "Talhão antigo", true).await;
    let theirs = field(pool, elsewhere, "Talhão de outra empresa", false).await;
    World {
        company,
        elsewhere,
        ours,
        removed,
        theirs,
    }
}

#[sqlx::test(migrations = false)]
async fn only_a_field_of_the_company_not_removed_is_found(pool: PgPool) {
    let w = world(&pool).await;

    assert_eq!(
        find_field(&pool, w.company, w.ours).await.unwrap(),
        Some(PayrollField {
            id: w.ours,
            name: "Talhão Água Boa".to_string()
        })
    );
    assert_eq!(
        find_field(&pool, w.company, w.removed).await.unwrap(),
        None,
        "removed field"
    );
    assert_eq!(
        find_field(&pool, w.company, w.theirs).await.unwrap(),
        None,
        "other company's field"
    );
    assert_eq!(
        find_field(&pool, w.company, Uuid::now_v7()).await.unwrap(),
        None
    );
    // and the other company sees only its own, never ours
    assert_eq!(find_field(&pool, w.elsewhere, w.ours).await.unwrap(), None);
    assert!(
        find_field(&pool, w.elsewhere, w.theirs)
            .await
            .unwrap()
            .is_some()
    );
}

#[sqlx::test(migrations = false)]
async fn control_without_the_removed_predicate_the_seed_shows_the_removed_field(pool: PgPool) {
    let w = world(&pool).await;
    let statement = mutated(" AND deleted_at IS NULL", "");

    let found: Option<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(
        statement.replace("SELECT id, name", "SELECT id"),
    ))
    .bind(w.company)
    .bind(w.removed)
    .fetch_optional(&pool)
    .await
    .unwrap();

    assert_eq!(found, Some(w.removed));
}

#[sqlx::test(migrations = false)]
async fn control_without_the_company_predicate_the_seed_shows_the_foreign_field(pool: PgPool) {
    let w = world(&pool).await;
    let statement = mutated("company_id = $1", "$1::uuid IS NOT NULL");

    let found: Option<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(
        statement.replace("SELECT id, name", "SELECT id"),
    ))
    .bind(w.company)
    .bind(w.theirs)
    .fetch_optional(&pool)
    .await
    .unwrap();

    assert_eq!(found, Some(w.theirs));
}
