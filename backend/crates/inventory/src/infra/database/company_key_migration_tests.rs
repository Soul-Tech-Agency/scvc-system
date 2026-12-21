use std::borrow::Cow;

use sqlx::PgPool;
use sqlx::migrate::Migrator;
use uuid::Uuid;

const COMPANY_KEYS: i64 = 20_261_215_100_000;
const MOVEMENTS_INDEX: i64 = 20_261_215_100_100;

fn migrator(keep: impl Fn(i64) -> bool) -> Migrator {
    let mut migrator = sqlx::migrate!();
    migrator.migrations = Cow::Owned(
        migrator
            .migrations
            .iter()
            .filter(|migration| keep(migration.version))
            .cloned()
            .collect(),
    );
    migrator
}

async fn migrate_before_company_keys(pool: &PgPool) {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(pool).await.unwrap();
    migrator(|version| version < COMPANY_KEYS)
        .run(pool)
        .await
        .unwrap();
}

async fn insert_rows(pool: &PgPool, company_id: Uuid) -> (Uuid, Uuid, Uuid) {
    let (product, harvest, movement) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    for statement in [
        "INSERT INTO inventory.products
           (id, company_id, name, normalized_name, category, subcategory, unit, created_at)
         VALUES ($2, $1, 'Soja', 'soja', 'grain', 'soybean', 'kilogram', now())",
        "INSERT INTO inventory.harvests (id, company_id, name, crop, starts_on, ends_on, created_at)
         VALUES ($3, $1, 'Soja 2025/26', 'soybean', '2025-09-01', '2026-08-31', now())",
        "INSERT INTO inventory.movements (id, company_id, kind, origin, occurred_at, created_at)
         VALUES ($4, $1, 'entry', 'manual', now(), now())",
    ] {
        sqlx::query(statement)
            .bind(company_id)
            .bind(product)
            .bind(harvest)
            .bind(movement)
            .execute(pool)
            .await
            .unwrap();
    }
    (product, harvest, movement)
}

async fn company_keys(pool: &PgPool) -> Vec<(String, String, String, bool)> {
    sqlx::query_as(
        "SELECT c.conname::text, c.contype::text, pg_get_constraintdef(c.oid), x.indisvalid
         FROM pg_constraint c
         JOIN pg_index x ON x.indexrelid = c.conindid
         WHERE c.connamespace = 'inventory'::regnamespace
           AND c.conname IN (
             'products_company_id_id_key', 'harvests_company_id_id_key',
             'movements_company_id_id_key'
           )
         ORDER BY c.conname",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_company_keys_keep_existing_rows_and_add_valid_unique_constraints(pool: PgPool) {
    migrate_before_company_keys(&pool).await;
    let company_id = Uuid::now_v7();
    let (product, harvest, movement) = insert_rows(&pool, company_id).await;

    crate::migrate(&pool).await.unwrap();

    let kept: (i64, i64, i64) = sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM inventory.products WHERE id = $1 AND company_id = $4),
           (SELECT count(*) FROM inventory.harvests WHERE id = $2 AND company_id = $4),
           (SELECT count(*) FROM inventory.movements WHERE id = $3 AND company_id = $4)",
    )
    .bind(product)
    .bind(harvest)
    .bind(movement)
    .bind(company_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kept, (1, 1, 1));
    let unique = |name: &str| {
        (
            name.to_string(),
            "u".to_string(),
            "UNIQUE (company_id, id)".to_string(),
            true,
        )
    };
    assert_eq!(
        company_keys(&pool).await,
        [
            unique("harvests_company_id_id_key"),
            unique("movements_company_id_id_key"),
            unique("products_company_id_id_key"),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_composite_reference_refuses_a_row_of_another_company(pool: PgPool) {
    crate::infra::database::testing::migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let (product, harvest, movement) = insert_rows(&pool, company_id).await;
    sqlx::query(
        "CREATE TABLE public.company_refs (
           company_id  UUID NOT NULL,
           product_id  UUID,
           harvest_id  UUID,
           movement_id UUID,
           FOREIGN KEY (company_id, product_id) REFERENCES inventory.products (company_id, id),
           FOREIGN KEY (company_id, harvest_id) REFERENCES inventory.harvests (company_id, id),
           FOREIGN KEY (company_id, movement_id) REFERENCES inventory.movements (company_id, id)
         )",
    )
    .execute(&pool)
    .await
    .unwrap();
    let insert = |company: Uuid, product: Option<Uuid>, harvest: Option<Uuid>, movement| {
        sqlx::query(
            "INSERT INTO public.company_refs (company_id, product_id, harvest_id, movement_id)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(company)
        .bind(product)
        .bind(harvest)
        .bind(movement)
        .execute(&pool)
    };

    insert(company_id, Some(product), Some(harvest), Some(movement))
        .await
        .unwrap();
    let other = Uuid::now_v7();
    for (product, harvest, movement) in [
        (Some(product), None, None),
        (None, Some(harvest), None),
        (None, None, Some(movement)),
    ] {
        let error = insert(other, product, harvest, movement).await.unwrap_err();
        assert_eq!(
            error
                .as_database_error()
                .and_then(|database| database.code())
                .as_deref(),
            Some("23503")
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_movements_key_refuses_to_be_added_without_a_valid_index(pool: PgPool) {
    migrate_before_company_keys(&pool).await;
    insert_rows(&pool, Uuid::now_v7()).await;

    let error = migrator(|version| version != MOVEMENTS_INDEX)
        .run(&pool)
        .await
        .unwrap_err();

    assert!(
        error
            .to_string()
            .contains("movements_company_id_id_key is missing or invalid")
    );
    let movements_key: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_constraint WHERE conname = 'movements_company_id_id_key'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(movements_key, 0);
}

#[sqlx::test(migrations = false)]
async fn the_down_migrations_remove_the_company_keys(pool: PgPool) {
    crate::infra::database::testing::migrate(&pool).await;

    let migrator = sqlx::migrate!();
    migrator.undo(&pool, COMPANY_KEYS - 1).await.unwrap();

    assert!(company_keys(&pool).await.is_empty());
    let index: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_class WHERE relname = 'movements_company_id_id_key'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(index, 0);
}

async fn assert_key_refused(pool: &PgPool) {
    let error = sqlx::migrate!().run(pool).await.unwrap_err();
    assert!(
        error
            .to_string()
            .contains("movements_company_id_id_key is missing or invalid")
    );
    let movements_key: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_constraint WHERE conname = 'movements_company_id_id_key'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(movements_key, 0);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory.movements")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(rows, 1);
}

#[sqlx::test(migrations = false)]
async fn the_movements_key_refuses_an_invalid_index_left_by_a_failed_build(pool: PgPool) {
    migrate_before_company_keys(&pool).await;
    insert_rows(&pool, Uuid::now_v7()).await;
    sqlx::query(
        "CREATE UNIQUE INDEX movements_company_id_id_key ON inventory.movements (company_id, id)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE pg_index SET indisvalid = false
         WHERE indexrelid = 'inventory.movements_company_id_id_key'::regclass",
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_key_refused(&pool).await;
}

#[sqlx::test(migrations = false)]
async fn the_movements_key_refuses_a_non_unique_index_with_the_same_name(pool: PgPool) {
    migrate_before_company_keys(&pool).await;
    insert_rows(&pool, Uuid::now_v7()).await;
    sqlx::query("CREATE INDEX movements_company_id_id_key ON inventory.movements (company_id, id)")
        .execute(&pool)
        .await
        .unwrap();

    assert_key_refused(&pool).await;
}

#[sqlx::test(migrations = false)]
async fn the_company_keys_run_again_after_the_down_migrations(pool: PgPool) {
    crate::infra::database::testing::migrate(&pool).await;
    insert_rows(&pool, Uuid::now_v7()).await;

    sqlx::migrate!()
        .undo(&pool, COMPANY_KEYS - 1)
        .await
        .unwrap();
    sqlx::migrate!().run(&pool).await.unwrap();

    assert_eq!(company_keys(&pool).await.len(), 3);
}
