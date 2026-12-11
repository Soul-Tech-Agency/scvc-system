#![allow(clippy::unwrap_used)]

use sqlx::PgPool;
use uuid::Uuid;

const VERSION: i64 = 20_261_211_120_000;
const DOWN: &str = include_str!("../migrations/20261211120000_add_issued_invoice_basis.down.sql");

async fn down(pool: &PgPool) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(DOWN).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM fiscal._sqlx_migrations WHERE version = $1")
        .bind(VERSION)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

async fn rule(pool: &PgPool, company: Uuid) -> Uuid {
    let profile = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO fiscal.customer_tax_profiles (id, company_id, name, created_at)
         VALUES ($1, $2, 'Produtor', now())",
    )
    .bind(profile)
    .bind(company)
    .execute(pool)
    .await
    .unwrap();
    let rule = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO fiscal.tax_rules
           (id, company_id, name, operation, profile_id, destination, nature, cfop, taxes,
            created_at)
         VALUES ($1, $2, 'Venda', 'sale', $3, 'in_state', 'Venda', '5101', '{}', now())",
    )
    .bind(rule)
    .bind(company)
    .bind(profile)
    .execute(pool)
    .await
    .unwrap();
    rule
}

async fn old_note(
    pool: &PgPool,
    company: Uuid,
    rule: Uuid,
    status: &str,
    info: Option<&str>,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO fiscal.invoices
           (id, company_id, direction, kind, number, series, issuer_document, issuer_name,
            issued_on, total, created_at)
         VALUES ($1, $2, 'issued', 'nfe', $3, '1', '11222333000181', 'X', CURRENT_DATE, 100, now())",
    )
    .bind(id)
    .bind(company)
    .bind(id.to_string())
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO fiscal.issued_invoices
           (invoice_id, sale_id, status, environment, tax_rule_id, processing_since,
            additional_info)
         VALUES ($1, $2, $3, 'production', $4, now(), $5)",
    )
    .bind(id)
    .bind(Uuid::now_v7())
    .bind(status)
    .bind(rule)
    .bind(info)
    .execute(pool)
    .await
    .unwrap();
    id
}

type Row = (Uuid, String, String, Option<String>, String, Option<Uuid>);

async fn rows(pool: &PgPool) -> Vec<Row> {
    sqlx::query_as(
        "SELECT invoice_id, status, environment, additional_info, basis, part_contract_id
         FROM fiscal.issued_invoices ORDER BY invoice_id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn existing_notes_read_as_one_note_per_sale_and_keep_everything_else(pool: PgPool) {
    fiscal::migrate(&pool).await.unwrap();
    down(&pool).await.unwrap();
    let company = Uuid::now_v7();
    let rule = rule(&pool, company).await;
    let mut ids = Vec::new();
    for (status, info) in [
        ("processing", None),
        ("authorized", Some("Pedido 123")),
        ("rejected", None),
        ("denied", None),
        ("canceled", Some("x")),
    ] {
        ids.push(old_note(&pool, company, rule, status, info).await);
    }
    let before: Vec<(Uuid, String, String, Option<String>)> = sqlx::query_as(
        "SELECT invoice_id, status, environment, additional_info
         FROM fiscal.issued_invoices ORDER BY invoice_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    fiscal::migrate(&pool).await.unwrap();

    let after = rows(&pool).await;
    assert_eq!(after.len(), ids.len());
    for ((id, status, environment, info, basis, part), old) in after.into_iter().zip(before) {
        assert_eq!((id, status, environment, info), old);
        assert_eq!(basis, "ticket");
        assert_eq!(part, None);
    }
}

#[sqlx::test(migrations = false)]
async fn the_new_columns_refuse_a_part_by_ticket_and_an_unknown_basis(pool: PgPool) {
    fiscal::migrate(&pool).await.unwrap();
    let company = Uuid::now_v7();
    let rule = rule(&pool, company).await;
    let id = old_note(&pool, company, rule, "processing", None).await;

    let part_by_ticket = sqlx::query(
        "UPDATE fiscal.issued_invoices SET part_contract_id = $2 WHERE invoice_id = $1",
    )
    .bind(id)
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap_err();
    let unknown =
        sqlx::query("UPDATE fiscal.issued_invoices SET basis = 'contrato' WHERE invoice_id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap_err();
    let remainder =
        sqlx::query("UPDATE fiscal.issued_invoices SET basis = 'sacas' WHERE invoice_id = $1")
            .bind(id)
            .execute(&pool)
            .await;

    assert_eq!(
        part_by_ticket.as_database_error().unwrap().constraint(),
        Some("issued_invoices_part_check")
    );
    assert_eq!(
        unknown.as_database_error().unwrap().constraint(),
        Some("issued_invoices_basis_check")
    );
    assert!(remainder.is_ok());
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_while_a_note_by_sacas_exists_and_runs_again_after(pool: PgPool) {
    fiscal::migrate(&pool).await.unwrap();
    let company = Uuid::now_v7();
    let rule = rule(&pool, company).await;
    let id = old_note(&pool, company, rule, "authorized", None).await;
    sqlx::query("UPDATE fiscal.issued_invoices SET basis = 'sacas' WHERE invoice_id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();

    assert!(down(&pool).await.is_err());
    assert_eq!(rows(&pool).await[0].4, "sacas");

    sqlx::query("UPDATE fiscal.issued_invoices SET basis = 'ticket' WHERE invoice_id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    down(&pool).await.unwrap();
    fiscal::migrate(&pool).await.unwrap();
    assert_eq!(rows(&pool).await[0].4, "ticket");
}
