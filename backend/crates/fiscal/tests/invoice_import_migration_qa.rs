//! Independent QA of migration `20261107120000_add_invoice_import` (ADR 0018 S2 / K-G):
//! fresh init, up -> down -> up, the down guard, data kept across the cycle, and the table rules
//! the use cases lean on (one open batch per key, idempotency key scope, cascades, key formats).
#![allow(clippy::unwrap_used)] // test support: helpers outside #[test] fns

use chrono::{Duration, Utc};
use sqlx::PgPool;
use uuid::Uuid;

const VERSION: i64 = 20_261_107_120_000;
const DOWN: &str = include_str!("../migrations/20261107120000_add_invoice_import.down.sql");
const NUMERIC_KEY: &str = "35261107123456780001965500100000000110000000";
const NEW_TABLES: [&str; 6] = [
    "invoice_imports",
    "invoice_import_files",
    "invoice_import_idempotency",
    "received_invoice_details",
    "invoice_duplicatas",
    "pending_object_deletions",
];

async fn up(pool: &PgPool) {
    fiscal::migrate(pool).await.unwrap();
}

/// Applies the committed down migration the way `sqlx migrate revert` does: its SQL in one
/// transaction plus the history row.
async fn down(pool: &PgPool) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(DOWN).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM fiscal._sqlx_migrations WHERE version = $1")
        .bind(VERSION)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

async fn exists(pool: &PgPool, table: &str) -> bool {
    sqlx::query_scalar::<_, Option<String>>("SELECT to_regclass($1)::text")
        .bind(format!("fiscal.{table}"))
        .fetch_one(pool)
        .await
        .unwrap()
        .is_some()
}

async fn count(pool: &PgPool, table: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM fiscal.{table}"
    )))
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn invoice(pool: &PgPool, company: Uuid, key: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO fiscal.invoices
           (id, company_id, direction, kind, number, access_key, issuer_document, issuer_name,
            issued_on, total, created_at)
         VALUES ($1, $2, 'received', 'other', '1', $3, '11222333000181', 'X', CURRENT_DATE, 100, now())",
    )
    .bind(id)
    .bind(company)
    .bind(key)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn batch(
    pool: &PgPool,
    company: Uuid,
    kind: &str,
    owner: Uuid,
    status: &str,
) -> sqlx::Result<Uuid> {
    let id = Uuid::now_v7();
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO fiscal.invoice_imports
           (id, company_id, created_by_kind, created_by, status, created_at, expires_at,
            confirm_started_at, discarded_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7,
                 CASE WHEN $5 = 'confirming' THEN $6 END,
                 CASE WHEN $5 = 'discarded' THEN $6 END)",
    )
    .bind(id)
    .bind(company)
    .bind(kind)
    .bind(owner)
    .bind(status)
    .bind(now)
    .bind(now + Duration::days(1))
    .execute(pool)
    .await?;
    Ok(id)
}

fn sqlstate(error: &sqlx::Error) -> String {
    error
        .as_database_error()
        .and_then(|e| e.code().map(|c| c.to_string()))
        .unwrap_or_default()
}

#[sqlx::test(migrations = false)]
async fn fresh_initialisation_creates_the_import_tables(pool: PgPool) {
    up(&pool).await;

    for table in NEW_TABLES {
        assert!(exists(&pool, table).await, "{table}");
    }
    // idempotent re-run: nothing pending, no error
    up(&pool).await;
}

#[sqlx::test(migrations = false)]
async fn up_down_up_on_a_database_with_prior_data_keeps_every_row(pool: PgPool) {
    up(&pool).await;
    let company = Uuid::now_v7();
    let mut ids = Vec::new();
    for n in 0..5 {
        let key = format!("{}{n}", &NUMERIC_KEY[..43]);
        ids.push(invoice(&pool, company, &key).await);
    }
    sqlx::query(
        "INSERT INTO fiscal.invoice_operations (invoice_id, operation, operation_id)
         VALUES ($1, 'purchase', $2)",
    )
    .bind(ids[0])
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    let total_before: i64 = sqlx::query_scalar("SELECT sum(total)::bigint FROM fiscal.invoices")
        .fetch_one(&pool)
        .await
        .unwrap();

    down(&pool).await.unwrap();
    for table in NEW_TABLES {
        assert!(
            !exists(&pool, table).await,
            "{table} must be gone after down"
        );
    }
    assert_eq!(count(&pool, "invoices").await, 5);
    assert_eq!(count(&pool, "invoice_operations").await, 1);

    up(&pool).await;
    for table in NEW_TABLES {
        assert!(exists(&pool, table).await, "{table} must be back after up");
    }
    assert_eq!(count(&pool, "invoices").await, 5);
    let total_after: i64 = sqlx::query_scalar("SELECT sum(total)::bigint FROM fiscal.invoices")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(total_before, total_after);
    // a second full cycle is stable too
    down(&pool).await.unwrap();
    up(&pool).await;
    assert_eq!(count(&pool, "invoices").await, 5);
}

#[sqlx::test(migrations = false)]
async fn down_restores_the_previous_rules(pool: PgPool) {
    up(&pool).await;
    down(&pool).await.unwrap();
    let company = Uuid::now_v7();

    // numeric-only key (previous rule): the alphanumeric one is refused again
    let alnum = "351107AB12CD34EF5612345678901234567890123456";
    let err = sqlx::query(
        "INSERT INTO fiscal.invoices
           (id, company_id, direction, kind, number, access_key, issuer_document, issuer_name,
            issued_on, total, created_at)
         VALUES ($1, $2, 'received', 'other', '1', $3, '11222333000181', 'X', CURRENT_DATE, 1, now())",
    )
    .bind(Uuid::now_v7())
    .bind(company)
    .bind(alnum)
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(sqlstate(&err), "23514");

    // the 'title' operation is refused again
    let id = invoice(&pool, company, NUMERIC_KEY).await;
    let err = sqlx::query(
        "INSERT INTO fiscal.invoice_operations (invoice_id, operation, operation_id)
         VALUES ($1, 'title', $2)",
    )
    .bind(id)
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(sqlstate(&err), "23514");
}

#[sqlx::test(migrations = false)]
async fn down_refuses_and_loses_nothing_when_import_data_exists(pool: PgPool) {
    up(&pool).await;
    let company = Uuid::now_v7();
    batch(&pool, company, "user", Uuid::now_v7(), "open")
        .await
        .unwrap();

    let err = down(&pool).await.unwrap_err();

    assert!(
        err.to_string().contains("down migration would lose it"),
        "{err}"
    );
    assert_eq!(count(&pool, "invoice_imports").await, 1);
    for table in NEW_TABLES {
        assert!(exists(&pool, table).await, "{table}");
    }
    let applied: i64 =
        sqlx::query_scalar("SELECT count(*) FROM fiscal._sqlx_migrations WHERE version = $1")
            .bind(VERSION)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(applied, 1, "a refused down keeps the history row");
}

#[sqlx::test(migrations = false)]
async fn down_refuses_for_a_title_link_and_for_an_alphanumeric_key(pool: PgPool) {
    up(&pool).await;
    let company = Uuid::now_v7();
    let id = invoice(&pool, company, NUMERIC_KEY).await;
    sqlx::query(
        "INSERT INTO fiscal.invoice_operations (invoice_id, operation, operation_id)
         VALUES ($1, 'title', $2)",
    )
    .bind(id)
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    assert!(down(&pool).await.is_err());
    sqlx::query("DELETE FROM fiscal.invoice_operations")
        .execute(&pool)
        .await
        .unwrap();

    invoice(
        &pool,
        company,
        "351107AB12CD34EF5612345678901234567890123456",
    )
    .await;
    assert!(down(&pool).await.is_err());
    assert_eq!(count(&pool, "invoices").await, 2);
}

#[sqlx::test(migrations = false)]
async fn up_refuses_a_storage_key_the_strict_format_would_reject(pool: PgPool) {
    up(&pool).await;
    down(&pool).await.unwrap();
    let id = invoice(&pool, Uuid::now_v7(), NUMERIC_KEY).await;
    // accepted by the previous loose format `[0-9a-f-]{36}`: not a UUID shape
    let loose = format!("fiscal/{}/{}", "-".repeat(36), "a".repeat(36));
    sqlx::query(
        "INSERT INTO fiscal.invoice_files (invoice_id, kind, content_type, size, sha256, content, storage_key)
         VALUES ($1, 'received_xml', 'application/xml', 1, $2, '\\x00', $3)",
    )
    .bind(id)
    .bind("a".repeat(64))
    .bind(&loose)
    .execute(&pool)
    .await
    .unwrap();

    let err = fiscal::migrate(&pool).await.unwrap_err();

    assert!(err.to_string().contains("strict format"), "{err}");
    assert_eq!(count(&pool, "invoice_files").await, 1);
    assert!(
        !exists(&pool, "invoice_imports").await,
        "the failed up must roll back whole"
    );
}

#[sqlx::test(migrations = false)]
async fn a_key_holds_one_open_batch_and_a_member_does_not_share_that_limit(pool: PgPool) {
    up(&pool).await;
    let company = Uuid::now_v7();
    let (key, other_key, member) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());

    batch(&pool, company, "integration", key, "open")
        .await
        .unwrap();
    let err = batch(&pool, company, "integration", key, "open")
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&err), "23505");
    // other key, other company, closed batches of the same key: all fine
    batch(&pool, company, "integration", other_key, "open")
        .await
        .unwrap();
    batch(&pool, Uuid::now_v7(), "integration", key, "open")
        .await
        .unwrap();
    batch(&pool, company, "integration", key, "discarded")
        .await
        .unwrap();
    batch(&pool, company, "integration", key, "expired")
        .await
        .unwrap();
    // members are limited by the use case (3), never by this index
    for _ in 0..4 {
        batch(&pool, company, "user", member, "open").await.unwrap();
    }
    // a member's id equal to a key's id does not collide with the key's index
    batch(&pool, company, "user", key, "open").await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn batch_rules_creator_kind_assistant_connection_and_confirmation_pair(pool: PgPool) {
    up(&pool).await;
    let company = Uuid::now_v7();
    let now = Utc::now();
    let insert = |kind: &'static str,
                  assistant: Option<Uuid>,
                  status: &'static str,
                  confirmed_by: Option<(&'static str, Uuid)>| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO fiscal.invoice_imports
                   (id, company_id, created_by_kind, created_by, assistant_connection_id, status,
                    created_at, expires_at, confirm_started_at, confirmed_at, confirmed_by_kind,
                    confirmed_by)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8,
                         CASE WHEN $6 IN ('confirming','confirmed') THEN $7 END,
                         CASE WHEN $6 = 'confirmed' THEN $7 END, $9, $10)",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(kind)
            .bind(Uuid::now_v7())
            .bind(assistant)
            .bind(status)
            .bind(now)
            .bind(now + Duration::days(1))
            .bind(confirmed_by.map(|c| c.0))
            .bind(confirmed_by.map(|c| c.1))
            .execute(&pool)
            .await
        }
    };

    // an assistant connection is only ever a member's
    insert("user", Some(Uuid::now_v7()), "open", None)
        .await
        .unwrap();
    let err = insert("integration", Some(Uuid::now_v7()), "open", None)
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&err), "23514");
    // unknown creator kind
    let err = insert("robot", None, "open", None).await.unwrap_err();
    assert_eq!(sqlstate(&err), "23514");
    // confirmed needs the (kind, id) pair; either half alone is refused
    insert(
        "integration",
        None,
        "confirmed",
        Some(("integration", Uuid::now_v7())),
    )
    .await
    .unwrap();
    let err = insert("user", None, "confirmed", None).await.unwrap_err();
    assert_eq!(sqlstate(&err), "23514");
    let err = sqlx::query(
        "UPDATE fiscal.invoice_imports SET confirmed_by_kind = NULL WHERE status = 'confirmed'",
    )
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(sqlstate(&err), "23514");
}

#[sqlx::test(migrations = false)]
async fn idempotency_keys_are_scoped_per_batch_and_caller_and_die_with_the_batch(pool: PgPool) {
    up(&pool).await;
    let company = Uuid::now_v7();
    let owner = Uuid::now_v7();
    let (b1, b2) = (
        batch(&pool, company, "user", owner, "open").await.unwrap(),
        batch(&pool, company, "user", owner, "open").await.unwrap(),
    );
    let key = Uuid::now_v7();
    let put = |company: Uuid,
               import: Uuid,
               kind: &'static str,
               caller: Uuid,
               key: Uuid,
               hash: String| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO fiscal.invoice_import_idempotency
                   (company_id, import_id, caller_kind, caller_id, key, request_hash, file_id, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, now())",
            )
            .bind(company)
            .bind(import)
            .bind(kind)
            .bind(caller)
            .bind(key)
            .bind(hash)
            .bind(Uuid::now_v7())
            .execute(&pool)
            .await
        }
    };
    let hash = "a".repeat(64);

    put(company, b1, "user", owner, key, hash.clone())
        .await
        .unwrap();
    // same key in another batch = another upload; same caller kind+id differing in kind too
    put(company, b2, "user", owner, key, hash.clone())
        .await
        .unwrap();
    put(company, b1, "integration", owner, key, hash.clone())
        .await
        .unwrap();
    // the very same scope twice: refused
    let err = put(company, b1, "user", owner, key, hash.clone())
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&err), "23505");
    // a hash that is not a lowercase sha256 hex, or an unknown caller kind
    let err = put(company, b1, "user", owner, Uuid::now_v7(), "A".repeat(64))
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&err), "23514");
    let err = put(company, b1, "robot", owner, Uuid::now_v7(), hash.clone())
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&err), "23514");
    // composite FK: the batch of another company can never be named
    let err = put(
        Uuid::now_v7(),
        b1,
        "user",
        owner,
        Uuid::now_v7(),
        hash.clone(),
    )
    .await
    .unwrap_err();
    assert_eq!(sqlstate(&err), "23503");

    assert_eq!(count(&pool, "invoice_import_idempotency").await, 3);
    sqlx::query("DELETE FROM fiscal.invoice_imports WHERE id = $1")
        .bind(b1)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        count(&pool, "invoice_import_idempotency").await,
        1,
        "deleting a batch (retention / purge) takes its keys with it, not the other batch's"
    );
}

#[sqlx::test(migrations = false)]
async fn batch_files_rules_cascade_and_same_bytes_once(pool: PgPool) {
    up(&pool).await;
    let company = Uuid::now_v7();
    let import = batch(&pool, company, "user", Uuid::now_v7(), "open")
        .await
        .unwrap();
    let file = |company: Uuid,
                import: Uuid,
                sha: Option<String>,
                status: &'static str,
                code: Option<&'static str>| {
        let pool = pool.clone();
        async move {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO fiscal.invoice_import_files
                   (id, company_id, import_id, media, size_bytes, sha256, status, result_code, created_at)
                 VALUES ($1, $2, $3, 'xml', $4, $5, $6, $7, now())",
            )
            .bind(id)
            .bind(company)
            .bind(import)
            .bind(sha.as_ref().map(|_| 10_i64))
            .bind(sha)
            .bind(status)
            .bind(code)
            .execute(&pool)
            .await
            .map(|_| id)
        }
    };
    let sha = "b".repeat(64);

    file(company, import, Some(sha.clone()), "analysed", Some("new"))
        .await
        .unwrap();
    // the same bytes twice in one batch: refused, unless the first was discarded
    let err = file(company, import, Some(sha.clone()), "analysed", Some("new"))
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&err), "23505");
    file(company, import, Some("c".repeat(64)), "discarded", None)
        .await
        .unwrap();
    // a settled row needs a code; the new result codes of K-G exist
    let err = file(company, import, Some("d".repeat(64)), "refused", None)
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&err), "23514");
    for code in [
        "key_revoked",
        "removed_note_needs_member",
        "signature_not_verified",
    ] {
        file(
            company,
            import,
            Some(format!("{:0>64}", code.len() + code.as_bytes()[0] as usize)),
            "refused",
            Some(code),
        )
        .await
        .unwrap();
    }
    // a file cannot be filed under another company's batch
    let err = file(
        Uuid::now_v7(),
        import,
        Some("e".repeat(64)),
        "analysed",
        Some("new"),
    )
    .await
    .unwrap_err();
    assert_eq!(sqlstate(&err), "23503");

    let before = count(&pool, "invoice_import_files").await;
    assert_eq!(before, 5);
    sqlx::query("DELETE FROM fiscal.invoice_imports WHERE id = $1")
        .bind(import)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(count(&pool, "invoice_import_files").await, 0);
}

#[sqlx::test(migrations = false)]
async fn access_keys_accept_the_alphanumeric_cnpj_shape_only(pool: PgPool) {
    up(&pool).await;
    let company = Uuid::now_v7();
    // 6 digits + 12 [0-9A-Z] + 26 digits
    invoice(
        &pool,
        company,
        "351107AB12CD34EF5612345678901234567890123456",
    )
    .await;
    invoice(&pool, company, NUMERIC_KEY).await;
    for bad in [
        "351107ab12cd34ef5612345678901234567890123456", // lowercase
        "35110ZAB12CD34EF5612345678901234567890123456", // letter in the first block
        "351107AB12CD34EF561234567890123456789012345A", // letter in the check/last block
        "3511",                                         // short
    ] {
        let err = sqlx::query(
            "INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, number, access_key, issuer_document, issuer_name,
                issued_on, total, created_at)
             VALUES ($1, $2, 'received', 'other', '1', $3, '11222333000181', 'X', CURRENT_DATE, 1, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company)
        .bind(bad)
        .execute(&pool)
        .await
        .unwrap_err();
        assert_eq!(sqlstate(&err), "23514", "{bad}");
    }
}

#[sqlx::test(migrations = false)]
async fn pending_deletions_only_name_the_companys_own_folder(pool: PgPool) {
    up(&pool).await;
    let (company, other) = (Uuid::now_v7(), Uuid::now_v7());
    let object = |company: Uuid| format!("fiscal/{company}/{}", Uuid::now_v7());
    let put = |company: Uuid, key: String, reason: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO fiscal.pending_object_deletions (storage_key, company_id, reason, created_at)
                 VALUES ($1, $2, $3, now())",
            )
            .bind(key)
            .bind(company)
            .bind(reason)
            .execute(&pool)
            .await
        }
    };

    put(company, object(company), "batch_expiry").await.unwrap();
    for reason in ["retention", "owner_purge", "replace"] {
        put(company, object(company), reason).await.unwrap();
    }
    let err = put(company, object(other), "retention").await.unwrap_err();
    assert_eq!(sqlstate(&err), "23514", "another company's object");
    let err = put(company, object(company), "whim").await.unwrap_err();
    assert_eq!(sqlstate(&err), "23514");
    let err = put(company, format!("fiscal/{company}/../x"), "retention")
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&err), "23514", "malformed key");
}

#[sqlx::test(migrations = false)]
async fn received_details_and_duplicatas_follow_the_note_and_enforce_the_kept_rule(pool: PgPool) {
    up(&pool).await;
    let company = Uuid::now_v7();
    let note = invoice(&pool, company, NUMERIC_KEY).await;
    let details = |note: Uuid,
                   company: Uuid,
                   signature: &'static str,
                   problem: Option<&'static str>,
                   kept: bool| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO fiscal.received_invoice_details
                   (invoice_id, company_id, company_role, source, signature, signature_problem,
                    signature_kept_by, signature_kept_at, duplicatas)
                 VALUES ($1, $2, 'recipient', 'xml', $3, $4, $5, $6, 'none')",
            )
            .bind(note)
            .bind(company)
            .bind(signature)
            .bind(problem)
            .bind(kept.then(Uuid::now_v7))
            .bind(kept.then(Utc::now))
            .execute(&pool)
            .await
        }
    };

    // an unverified XML signature kept without the member's name is refused (K-1 (a))
    let err = details(note, company, "invalid", Some("digest_mismatch"), false)
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&err), "23514");
    // a problem is recorded exactly when the signature is invalid
    let err = details(note, company, "valid", Some("digest_mismatch"), false)
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&err), "23514");
    // details cannot name another company's note
    let err = details(note, Uuid::now_v7(), "valid", None, false)
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&err), "23503");
    details(note, company, "invalid", Some("digest_mismatch"), true)
        .await
        .unwrap();

    sqlx::query(
        "INSERT INTO fiscal.invoice_duplicatas (invoice_id, position, company_id, due_on, amount)
         VALUES ($1, 1, $2, CURRENT_DATE, 500)",
    )
    .bind(note)
    .bind(company)
    .execute(&pool)
    .await
    .unwrap();
    let err = sqlx::query(
        "INSERT INTO fiscal.invoice_duplicatas (invoice_id, position, company_id, due_on, amount)
         VALUES ($1, 2, $2, CURRENT_DATE, 0)",
    )
    .bind(note)
    .bind(company)
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(sqlstate(&err), "23514", "a zero duplicata");

    sqlx::query("DELETE FROM fiscal.invoices WHERE id = $1")
        .bind(note)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(count(&pool, "received_invoice_details").await, 0);
    assert_eq!(count(&pool, "invoice_duplicatas").await, 0);
}

#[sqlx::test(migrations = false)]
async fn zip_expansion_attempts_start_at_zero_and_stay_between_0_and_100(pool: PgPool) {
    up(&pool).await;
    let company = Uuid::now_v7();
    let import = batch(&pool, company, "user", Uuid::now_v7(), "open")
        .await
        .unwrap();
    let zip = |sha: String, attempts: Option<i16>| {
        let pool = pool.clone();
        async move {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO fiscal.invoice_import_files
                   (id, company_id, import_id, media, size_bytes, sha256, status, created_at,
                    expand_attempts)
                 VALUES ($1, $2, $3, 'zip', 10, $4, 'expanding', now(), COALESCE($5, 0))",
            )
            .bind(id)
            .bind(company)
            .bind(import)
            .bind(sha)
            .bind(attempts)
            .execute(&pool)
            .await
            .map(|_| id)
        }
    };

    let fresh = zip("1".repeat(64), None).await.unwrap();
    zip("2".repeat(64), Some(100)).await.unwrap();
    for (sha, bad) in [("3", -1_i16), ("4", 101)] {
        let err = zip(sha.repeat(64), Some(bad)).await.unwrap_err();
        assert_eq!(sqlstate(&err), "23514", "{bad}");
    }
    let default: i16 =
        sqlx::query_scalar("SELECT expand_attempts FROM fiscal.invoice_import_files WHERE id = $1")
            .bind(fresh)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(default, 0);
}

#[sqlx::test(migrations = false)]
async fn up_down_up_keeps_the_expanding_queue_index_and_column(pool: PgPool) {
    up(&pool).await;
    down(&pool).await.unwrap();
    up(&pool).await;

    let def: String = sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes
          WHERE schemaname = 'fiscal' AND indexname = 'invoice_import_files_expanding_idx'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(def.contains("(expand_attempts, created_at, id)"), "{def}");
    assert!(def.contains("expanding"), "{def}");
}

#[sqlx::test(migrations = false)]
async fn the_caller_idempotency_index_is_gone_and_the_primary_key_serves_the_batch_lookup(
    pool: PgPool,
) {
    // ADR 0018 Note 1: M1 edited in place; the per-caller index must not exist.
    up(&pool).await;
    let indexes: Vec<String> = sqlx::query_scalar(
        "SELECT indexname FROM pg_indexes
         WHERE schemaname = 'fiscal' AND tablename = 'invoice_import_idempotency'
         ORDER BY indexname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(
        !indexes
            .iter()
            .any(|n| n == "invoice_import_idempotency_caller_idx"),
        "removed index is back: {indexes:?}"
    );
    assert!(
        indexes.iter().any(|n| n.ends_with("_pkey")),
        "the primary key must remain: {indexes:?}"
    );
    // down then up again keeps the same shape
    down(&pool).await.unwrap();
    up(&pool).await;
    let again: Vec<String> = sqlx::query_scalar(
        "SELECT indexname FROM pg_indexes
         WHERE schemaname = 'fiscal' AND tablename = 'invoice_import_idempotency'
         ORDER BY indexname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(indexes, again);
}
