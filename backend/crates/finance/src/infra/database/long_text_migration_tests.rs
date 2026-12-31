use sqlx::PgPool;

use super::testing::{migrate, revert_after};

/// Inserts `length` characters where only `constraint` of `table` judges them.
async fn probe(
    pool: &PgPool,
    (table, constraint, column, also, value): (&str, &str, &str, &str, &str),
    length: usize,
) -> Option<String> {
    let sql = format!(
        "CREATE TEMP TABLE probe (LIKE {table} INCLUDING CONSTRAINTS) ON COMMIT DROP;
         DO $$ DECLARE item record; BEGIN
           FOR item IN SELECT conname FROM pg_constraint WHERE conrelid = 'probe'::regclass
               AND contype = 'c' AND conname <> '{constraint}' LOOP
             EXECUTE format('ALTER TABLE probe DROP CONSTRAINT %I', item.conname);
           END LOOP;
           FOR item IN SELECT attname FROM pg_attribute WHERE attrelid = 'probe'::regclass
               AND attnum > 0 AND attnotnull LOOP
             EXECUTE format('ALTER TABLE probe ALTER COLUMN %I DROP NOT NULL', item.attname);
           END LOOP;
         END $$;
         INSERT INTO probe ({column}{also}) VALUES (repeat('é', {length}){value});"
    );
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&mut *tx)
        .await
        .err()
        .map(|error| {
            error
                .as_database_error()
                .and_then(|error| error.constraint())
                .unwrap_or_else(|| panic!("{error}"))
                .to_string()
        })
}

#[sqlx::test(migrations = false)]
async fn every_long_text_check_takes_10000_characters_and_not_one_more(pool: PgPool) {
    migrate(&pool).await;
    for case in [
        ("finance.offsets", "offsets_reason_check", "reason", "", ""),
        (
            "finance.offsets",
            "offsets_reversal_reason_check",
            "reversal_reason",
            "",
            "",
        ),
        (
            "finance.shareholder_bill_marks",
            "shareholder_bill_marks_reason_check",
            "unmark_reason",
            "",
            "",
        ),
        (
            "finance.waiver_shortfall_charges",
            "waiver_shortfall_charges_reason_check",
            "reason",
            ", status",
            ", 'dismissed'",
        ),
        (
            "finance.sale_allocations",
            "sale_allocations_note_length_check",
            "correction_note",
            "",
            "",
        ),
        (
            "finance.withdrawal_waiver_allocations",
            "withdrawal_waiver_allocations_note_length_check",
            "correction_note",
            "",
            "",
        ),
        (
            "finance.commission_reversals",
            "commission_reversals_reason_check",
            "reason",
            ", reason_code",
            ", 'sale_canceled'",
        ),
        (
            "finance.documents",
            "documents_description_check",
            "description",
            "",
            "",
        ),
    ] {
        assert_eq!(probe(&pool, case, 10_000).await, None, "{}", case.1);
        assert_eq!(probe(&pool, case, 10_001).await.as_deref(), Some(case.1));
    }
}

#[sqlx::test(migrations = false)]
async fn the_down_brings_every_bound_back(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, "20270214100100").await;
    sqlx::raw_sql(include_str!(
        "../../../migrations/20270214100000_widen_long_texts.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    for (case, bound) in [
        (
            ("finance.offsets", "offsets_reason_check", "reason", "", ""),
            200,
        ),
        (
            (
                "finance.offsets",
                "offsets_reversal_reason_check",
                "reversal_reason",
                "",
                "",
            ),
            200,
        ),
        (
            (
                "finance.shareholder_bill_marks",
                "shareholder_bill_marks_reason_check",
                "unmark_reason",
                "",
                "",
            ),
            200,
        ),
        (
            (
                "finance.waiver_shortfall_charges",
                "waiver_shortfall_charges_reason_check",
                "reason",
                ", status",
                ", 'dismissed'",
            ),
            500,
        ),
        (
            (
                "finance.sale_allocations",
                "sale_allocations_note_length_check",
                "correction_note",
                "",
                "",
            ),
            500,
        ),
        (
            (
                "finance.withdrawal_waiver_allocations",
                "withdrawal_waiver_allocations_note_length_check",
                "correction_note",
                "",
                "",
            ),
            500,
        ),
        (
            (
                "finance.commission_reversals",
                "commission_reversals_reason_check",
                "reason",
                ", reason_code",
                ", 'sale_canceled'",
            ),
            200,
        ),
        (
            (
                "finance.documents",
                "documents_description_check",
                "description",
                "",
                "",
            ),
            200,
        ),
    ] {
        assert_eq!(probe(&pool, case, bound).await, None, "{}", case.1);
        assert_eq!(probe(&pool, case, bound + 1).await.as_deref(), Some(case.1));
    }
}
