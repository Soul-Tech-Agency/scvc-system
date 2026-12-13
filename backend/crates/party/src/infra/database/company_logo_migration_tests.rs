use sqlx::PgPool;
use uuid::Uuid;

use crate::infra::database::testing::migrate;

const COMPANY_LOGOS_VERSION: i64 = 20261213120000;

async fn company(pool: &PgPool, document: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO party.companies (id, name, document, kind, version, created_at)
         VALUES ($1, 'Fazenda', $2, 'farm', 1, now())",
    )
    .bind(id)
    .bind(document)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn insert(
    pool: &PgPool,
    company_id: Uuid,
    media_type: &str,
    width_px: i32,
    height_px: i32,
    size_bytes: i32,
    sha256: &[u8],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO party.company_logos
           (company_id, file_id, media_type, width_px, height_px, size_bytes, sha256,
            updated_by, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, now())",
    )
    .bind(company_id)
    .bind(Uuid::now_v7())
    .bind(media_type)
    .bind(width_px)
    .bind(height_px)
    .bind(size_bytes)
    .bind(sha256)
    .bind(Uuid::now_v7())
    .execute(pool)
    .await
    .map(|_| ())
}

fn constraint_of(error: sqlx::Error) -> String {
    error
        .as_database_error()
        .and_then(|error| error.constraint().map(str::to_string))
        .unwrap_or_default()
}

#[sqlx::test(migrations = false)]
async fn a_company_has_at_most_one_logo(pool: PgPool) {
    migrate(&pool).await;
    let company_id = company(&pool, "11222333000181").await;
    insert(&pool, company_id, "image/png", 600, 200, 1000, &[1; 32])
        .await
        .unwrap();

    let second = insert(&pool, company_id, "image/jpeg", 600, 200, 1000, &[2; 32]).await;

    assert_eq!(constraint_of(second.unwrap_err()), "company_logos_pkey");
}

#[sqlx::test(migrations = false)]
async fn a_logo_belongs_to_an_existing_company(pool: PgPool) {
    migrate(&pool).await;

    let orphan = insert(&pool, Uuid::now_v7(), "image/png", 600, 200, 1000, &[1; 32]).await;

    assert_eq!(
        constraint_of(orphan.unwrap_err()),
        "company_logos_company_id_fkey"
    );
}

#[sqlx::test(migrations = false)]
async fn refuses_other_types_empty_sizes_and_a_digest_not_of_32_bytes(pool: PgPool) {
    migrate(&pool).await;
    let company_id = company(&pool, "11222333000181").await;

    for (media_type, width_px, height_px, size_bytes, sha256, constraint) in [
        (
            "image/webp",
            600,
            200,
            1000,
            &[1u8; 32][..],
            "company_logos_media_type_check",
        ),
        (
            "image/png",
            0,
            200,
            1000,
            &[1; 32][..],
            "company_logos_width_px_check",
        ),
        (
            "image/png",
            600,
            0,
            1000,
            &[1; 32][..],
            "company_logos_height_px_check",
        ),
        (
            "image/png",
            600,
            200,
            0,
            &[1; 32][..],
            "company_logos_size_bytes_check",
        ),
        (
            "image/png",
            600,
            200,
            1000,
            &[1; 31][..],
            "company_logos_sha256_check",
        ),
    ] {
        let refused = insert(
            &pool, company_id, media_type, width_px, height_px, size_bytes, sha256,
        )
        .await;

        assert_eq!(constraint_of(refused.unwrap_err()), constraint);
    }
}

#[sqlx::test(migrations = false)]
async fn the_migration_only_adds_the_table_and_its_down_removes_it(pool: PgPool) {
    migrate(&pool).await;
    let company_id = company(&pool, "11222333000181").await;

    sqlx::migrate!()
        .undo(&pool, COMPANY_LOGOS_VERSION - 1)
        .await
        .unwrap();

    let table: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('party.company_logos')::text")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(table.is_none());
    let companies: i64 = sqlx::query_scalar("SELECT count(*) FROM party.companies WHERE id = $1")
        .bind(company_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(companies, 1);

    crate::migrate(&pool).await.unwrap();
    insert(&pool, company_id, "image/png", 600, 200, 1000, &[1; 32])
        .await
        .unwrap();
}
