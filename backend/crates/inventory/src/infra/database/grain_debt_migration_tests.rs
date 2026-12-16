use std::borrow::Cow;

use sqlx::PgPool;
use sqlx::migrate::Migrator;
use uuid::Uuid;

const GRAIN_DEBT_ACTIONS: i64 = 20_261_216_100_000;
const WIDEN_ORIGINS: i64 = 20_261_216_100_100;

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

async fn migrate_before_grain_debts(pool: &PgPool) {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(pool).await.unwrap();
    migrator(|version| version < GRAIN_DEBT_ACTIONS)
        .run(pool)
        .await
        .unwrap();
}

async fn migrate_before_widening(pool: &PgPool) {
    migrate_before_grain_debts(pool).await;
    migrator(|version| version < WIDEN_ORIGINS)
        .run(pool)
        .await
        .unwrap();
}

async fn insert_product(pool: &PgPool, company_id: Uuid, name: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO inventory.products
           (id, company_id, name, normalized_name, category, subcategory, unit, created_at)
         VALUES ($1, $2, $3, lower($3), 'grain', 'soybean', 'kilogram', now())",
    )
    .bind(id)
    .bind(company_id)
    .bind(name)
    .execute(pool)
    .await
    .unwrap();
    id
}

const EXISTING_MOVEMENTS: [(&str, &str, bool, Option<&str>); 7] = [
    ("entry", "manual", false, None),
    ("entry", "ticket", true, None),
    ("transfer", "purchase", true, Some("purchase")),
    ("transfer", "manual", false, Some("sale")),
    ("transfer", "manual", false, Some("correction")),
    ("reversal", "reversal", true, None),
    ("exit", "field_application", true, None),
];

async fn insert_existing_movements(pool: &PgPool, company_id: Uuid) {
    for (kind, origin, has_origin_id, purpose) in EXISTING_MOVEMENTS {
        sqlx::query(
            "INSERT INTO inventory.movements
               (id, company_id, kind, origin, origin_id, transfer_purpose, occurred_at, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(kind)
        .bind(origin)
        .bind(has_origin_id.then(Uuid::now_v7))
        .bind(purpose)
        .execute(pool)
        .await
        .unwrap();
    }
}

async fn fingerprint(pool: &PgPool) -> (i64, String, i64, String) {
    sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM inventory.movements),
           (SELECT COALESCE(md5(string_agg(m::text, '|' ORDER BY id)), '') FROM inventory.movements m),
           (SELECT count(*) FROM inventory.products),
           (SELECT COALESCE(md5(string_agg(
              row(id, company_id, name, normalized_name, category, subcategory, unit, created_at,
                  deleted_at)::text, '|' ORDER BY id)), '') FROM inventory.products)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn insert_movement(
    pool: &PgPool,
    company_id: Uuid,
    kind: &str,
    origin: &str,
    origin_id: Uuid,
    purpose: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO inventory.movements
           (id, company_id, kind, origin, origin_id, transfer_purpose, occurred_at, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, now(), now())",
    )
    .bind(Uuid::now_v7())
    .bind(company_id)
    .bind(kind)
    .bind(origin)
    .bind(origin_id)
    .bind(purpose)
    .execute(pool)
    .await
    .map(|_| ())
}

fn violated(result: Result<(), sqlx::Error>) -> (String, String) {
    let error = result.unwrap_err();
    let database = error.as_database_error().unwrap();
    (
        database.code().unwrap().to_string(),
        database.constraint().unwrap_or_default().to_string(),
    )
}

async fn not_validated(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT conname::text FROM pg_constraint
         WHERE connamespace = 'inventory'::regnamespace AND NOT convalidated ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_grain_debt_migrations_change_no_existing_row_and_validate_every_constraint(
    pool: PgPool,
) {
    migrate_before_grain_debts(&pool).await;
    let company_id = Uuid::now_v7();
    insert_product(&pool, company_id, "Soja").await;
    insert_existing_movements(&pool, company_id).await;
    let before = fingerprint(&pool).await;
    assert_eq!(before.0, 7);

    crate::migrate(&pool).await.unwrap();

    assert_eq!(fingerprint(&pool).await, before);
    assert!(not_validated(&pool).await.is_empty());
    let residue: (bool, Option<Uuid>) =
        sqlx::query_as("SELECT is_residue, residue_product_id FROM inventory.products")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(residue, (false, None));
    let valid_key: bool = sqlx::query_scalar(
        "SELECT x.indisvalid AND x.indisunique FROM pg_index x
         WHERE x.indexrelid = 'inventory.movements_grain_debt_key'::regclass",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(valid_key);
}

#[sqlx::test(migrations = false)]
async fn the_widened_checks_accept_the_new_origins_with_their_kind_and_nothing_else(pool: PgPool) {
    crate::infra::database::testing::migrate(&pool).await;
    let company = Uuid::now_v7();

    for (kind, origin, purpose) in [
        ("transfer", "grain_debt", "sale"),
        ("transfer", "grain_debt", "debt_waived"),
        ("transfer", "grain_debt", "correction"),
    ] {
        insert_movement(&pool, company, kind, origin, Uuid::now_v7(), Some(purpose))
            .await
            .unwrap();
    }
    insert_movement(
        &pool,
        company,
        "entry",
        "ticket_residue",
        Uuid::now_v7(),
        None,
    )
    .await
    .unwrap();

    let refused = [
        ("entry", "grain_debt", None),
        ("exit", "grain_debt", None),
        ("transfer", "ticket_residue", Some("sale")),
        ("exit", "ticket_residue", None),
        ("adjustment", "ticket_residue", None),
        ("transfer", "manual", Some("shareholder_debt_charge")),
    ];
    for (kind, origin, purpose) in refused {
        let origin_id = if origin == "manual" {
            None
        } else {
            Some(Uuid::now_v7())
        };
        let result = sqlx::query(
            "INSERT INTO inventory.movements
               (id, company_id, kind, origin, origin_id, transfer_purpose, occurred_at, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(company)
        .bind(kind)
        .bind(origin)
        .bind(origin_id)
        .bind(purpose)
        .execute(&pool)
        .await
        .map(|_| ());
        assert_eq!(violated(result).0, "23514", "{kind} {origin} {purpose:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_grain_debt_action_has_one_movement_but_a_ticket_may_leave_residue_again(pool: PgPool) {
    crate::infra::database::testing::migrate(&pool).await;
    let company = Uuid::now_v7();
    let action = Uuid::now_v7();
    let ticket = Uuid::now_v7();

    insert_movement(
        &pool,
        company,
        "transfer",
        "grain_debt",
        action,
        Some("sale"),
    )
    .await
    .unwrap();
    let duplicate = insert_movement(
        &pool,
        company,
        "transfer",
        "grain_debt",
        action,
        Some("debt_waived"),
    )
    .await;
    insert_movement(&pool, company, "entry", "ticket_residue", ticket, None)
        .await
        .unwrap();
    insert_movement(&pool, company, "entry", "ticket_residue", ticket, None)
        .await
        .unwrap();

    assert_eq!(
        violated(duplicate),
        ("23505".to_string(), "movements_grain_debt_key".to_string())
    );
}

#[sqlx::test(migrations = false)]
async fn the_widening_aborts_on_a_check_in_a_shape_it_does_not_know(pool: PgPool) {
    migrate_before_widening(&pool).await;
    let company = Uuid::now_v7();
    insert_existing_movements(&pool, company).await;
    sqlx::query(
        "ALTER TABLE inventory.movements
           DROP CONSTRAINT movements_transfer_purpose_check,
           ADD CONSTRAINT movements_transfer_purpose_check CHECK (
             transfer_purpose IN ('purchase', 'sale', 'correction', 'shareholder_debt_charge'))",
    )
    .execute(&pool)
    .await
    .unwrap();
    let before = fingerprint(&pool).await;

    let error = migrator(|_| true).run(&pool).await.unwrap_err();

    assert!(
        error
            .to_string()
            .contains("movements_transfer_purpose_check is not in a known shape")
    );
    assert_eq!(fingerprint(&pool).await, before);
    let widened: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_constraint
         WHERE conname = 'movements_origin_check' AND pg_get_constraintdef(oid) LIKE '%grain_debt%'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(widened, 0);
    let table: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('inventory.movements_grain_debt_key')::text")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(table, None);
}

#[sqlx::test(migrations = false)]
async fn the_down_migrations_restore_the_schema_and_the_up_migrations_run_again(pool: PgPool) {
    migrate_before_grain_debts(&pool).await;
    let company = Uuid::now_v7();
    insert_product(&pool, company, "Soja").await;
    insert_existing_movements(&pool, company).await;
    let before = fingerprint(&pool).await;
    crate::migrate(&pool).await.unwrap();

    sqlx::migrate!()
        .undo(&pool, GRAIN_DEBT_ACTIONS - 1)
        .await
        .unwrap();

    assert_eq!(fingerprint(&pool).await, before);
    let left: (Option<String>, Option<String>, i64) = sqlx::query_as(
        "SELECT to_regclass('inventory.grain_debt_actions')::text,
                to_regclass('inventory.movements_grain_debt_key')::text,
                (SELECT count(*) FROM information_schema.columns
                 WHERE table_schema = 'inventory' AND table_name = 'products'
                   AND column_name IN ('is_residue', 'residue_product_id'))",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, (None, None, 0));
    let refused = insert_movement(
        &pool,
        company,
        "transfer",
        "grain_debt",
        Uuid::now_v7(),
        Some("sale"),
    )
    .await;
    assert_eq!(violated(refused).0, "23514");

    crate::migrate(&pool).await.unwrap();

    assert_eq!(fingerprint(&pool).await, before);
    assert!(not_validated(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_widening_down_refuses_while_a_grain_debt_residue_or_waived_movement_exists(
    pool: PgPool,
) {
    crate::infra::database::testing::migrate(&pool).await;
    let company = Uuid::now_v7();
    insert_movement(
        &pool,
        company,
        "entry",
        "ticket_residue",
        Uuid::now_v7(),
        None,
    )
    .await
    .unwrap();

    let error = sqlx::migrate!()
        .undo(&pool, GRAIN_DEBT_ACTIONS - 1)
        .await
        .unwrap_err();

    assert!(
        error
            .to_string()
            .contains("has grain-debt, residue or debt-waived movements")
    );
    let widened: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_constraint
         WHERE conname = 'movements_origin_check' AND pg_get_constraintdef(oid) LIKE '%ticket_residue%'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(widened, 1);
}

#[sqlx::test(migrations = false)]
async fn a_product_is_never_its_own_residue_product_nor_one_of_another_company(pool: PgPool) {
    crate::infra::database::testing::migrate(&pool).await;
    let company = Uuid::now_v7();
    let grain = insert_product(&pool, company, "Milho").await;
    let quirera = insert_product(&pool, company, "Quirera").await;
    let foreign = insert_product(&pool, Uuid::now_v7(), "Quirera").await;
    let set = |product: Uuid, residue: Uuid| {
        sqlx::query("UPDATE inventory.products SET residue_product_id = $2 WHERE id = $1")
            .bind(product)
            .bind(residue)
            .execute(&pool)
    };

    set(grain, quirera).await.unwrap();
    let own = set(grain, grain).await.map(|_| ());
    let other_company = set(grain, foreign).await.map(|_| ());

    assert_eq!(
        violated(own),
        (
            "23514".to_string(),
            "products_residue_product_check".to_string()
        )
    );
    assert_eq!(
        violated(other_company),
        (
            "23503".to_string(),
            "products_residue_product_fkey".to_string()
        )
    );
}

#[sqlx::test(migrations = false)]
async fn the_reference_board_price_is_recorded_as_a_pair_and_the_reversal_has_its_index(
    pool: PgPool,
) {
    crate::infra::database::testing::migrate(&pool).await;
    let company = Uuid::now_v7();
    let product = insert_product(&pool, company, "Soja").await;
    let insert = |price_id: Option<Uuid>, price: Option<i64>| {
        let pool = pool.clone();
        async move {
            let movement = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO inventory.movements
                   (id, company_id, kind, origin, origin_id, transfer_purpose, occurred_at, created_at)
                 VALUES ($1, $2, 'transfer', 'grain_debt', $3, 'debt_waived', now(), now())",
            )
            .bind(movement)
            .bind(company)
            .bind(Uuid::now_v7())
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO inventory.grain_debt_actions
                   (id, company_id, kind, owner_id, product_id, quantity, reason,
                    reference_board_price_id, reference_price_per_sack, movement_id, created_by,
                    created_at)
                 VALUES ($1, $2, 'waive', $3, $4, 1000, 'Acordo com o produtor', $5, $6, $7, $8,
                         now())",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(Uuid::now_v7())
            .bind(product)
            .bind(price_id)
            .bind(price)
            .bind(movement)
            .bind(Uuid::now_v7())
            .execute(&pool)
            .await
            .map(|_| ())
        }
    };

    insert(None, None).await.unwrap();
    insert(Some(Uuid::now_v7()), Some(6_000)).await.unwrap();
    let only_id = insert(Some(Uuid::now_v7()), None).await;
    let only_price = insert(None, Some(6_000)).await;

    for refused in [only_id, only_price] {
        assert_eq!(
            violated(refused),
            (
                "23514".to_string(),
                "grain_debt_actions_reference_pair_check".to_string()
            )
        );
    }
    let index: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_indexes WHERE schemaname = 'inventory'
         AND indexname = 'grain_debt_actions_reversal_movement_idx'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(index, 1);
}
