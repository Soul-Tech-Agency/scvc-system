use sqlx::{AssertSqlSafe, PgConnection, PgPool};

use super::testing::{migrate, reapply_after, revert_after};

const BEFORE: &str = "20261227000000";
const UP: &str =
    include_str!("../../../migrations/20270107140000_add_intercompany_settlements.up.sql");
const DOWN: &str =
    include_str!("../../../migrations/20270107140000_add_intercompany_settlements.down.sql");
const BEFORE_PAYMENTS: &str = "20270202000000";
const PAYMENTS_DOWN: &str = include_str!(
    "../../../migrations/20270203100000_add_intercompany_settlement_payments.down.sql"
);
const PAIR: &str = "INSERT INTO finance.intercompany_settlements
   (id, kind, initiator_company_id, initiator_record_id, counterpart_company_id,
    counterpart_record_id, amount, settled_on, reason, initiator_company_name,
    counterpart_company_name, created_by, created_at)
 VALUES ('0f000000-0000-4000-8000-000000000001', 'not_charged', gen_random_uuid(),
         gen_random_uuid(), gen_random_uuid(), gen_random_uuid(), 100, '2026-12-14',
         'Combinado entre os donos.', 'Cerealista Exemplo', 'Fazenda Exemplo',
         gen_random_uuid(), now())";

async fn run(conn: &mut PgConnection, sql: &str) -> Result<(), String> {
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(conn)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Runs what must fail, and takes the transaction back to where it was.
async fn refusal(conn: &mut PgConnection, sql: &str) -> String {
    run(conn, "SAVEPOINT tried").await.unwrap();
    let refused = run(conn, sql).await.expect_err(sql);
    run(conn, "ROLLBACK TO SAVEPOINT tried").await.unwrap();
    refused
}

fn offset(purpose: &str, pair: &str) -> String {
    format!(
        "INSERT INTO finance.offsets
           (id, company_id, amount, settled_on, created_at, purpose, reason, created_by,
            intercompany_settlement_id)
         VALUES (gen_random_uuid(), gen_random_uuid(), 100, '2026-12-14', now(), '{purpose}',
                 'Combinado entre os donos.', gen_random_uuid(), {pair})"
    )
}

async fn checks(pool: &PgPool) -> Vec<(String, String, bool)> {
    sqlx::query_as(
        "SELECT conname::text, pg_get_constraintdef(oid), convalidated FROM pg_constraint
         WHERE conrelid = 'finance.offsets'::regclass AND contype IN ('c', 'f') ORDER BY conname",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_pair_is_added_validated_and_goes_back_to_the_checks_it_found(pool: PgPool) {
    migrate(&pool).await;
    let after = checks(&pool).await;
    for name in [
        "offsets_purpose_check",
        "offsets_intercompany_shape",
        "offsets_intercompany_settlement_fkey",
        "offsets_purchase_fkey",
    ] {
        assert!(
            after
                .iter()
                .any(|(found, _, validated)| found == name && *validated),
            "{name}: {after:?}"
        );
    }

    revert_after(&pool, BEFORE).await;
    let before = checks(&pool).await;
    assert_eq!(before.len(), after.len() - 4);
    let purposes = |found: &[(String, String, bool)]| {
        found
            .iter()
            .find(|(name, ..)| name == "offsets_purpose_check")
            .map(|(_, text, validated)| (text.contains("intercompany_not_charged"), *validated))
    };
    assert_eq!(purposes(&after), Some((true, true)));
    assert_eq!(purposes(&before), Some((false, true)));

    reapply_after(&pool, BEFORE).await;
    assert_eq!(checks(&pool).await, after);
    revert_after(&pool, BEFORE).await;
    assert_eq!(checks(&pool).await, before);
}

#[sqlx::test(migrations = false)]
async fn a_saved_offset_keeps_every_value(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE).await;
    let mut conn = pool.acquire().await.unwrap();
    run(
        &mut conn,
        "INSERT INTO finance.offsets
           (id, company_id, amount, settled_on, created_at, purpose, reason, created_by)
         VALUES (gen_random_uuid(), gen_random_uuid(), 100, '2026-12-14', now(), 'not_charged',
                 'Combinado com o dono.', gen_random_uuid())",
    )
    .await
    .unwrap();
    let saved =
        "SELECT (to_jsonb(o) - 'intercompany_settlement_id' - 'reason_code' - 'purchase_id')::text
                 FROM finance.offsets o";
    let before: String = sqlx::query_scalar(saved)
        .fetch_one(&mut *conn)
        .await
        .unwrap();

    reapply_after(&pool, BEFORE).await;

    let after: String = sqlx::query_scalar(saved)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(after, before);
}

#[sqlx::test(migrations = false)]
async fn only_an_offset_between_companies_names_a_pair_and_it_always_does(pool: PgPool) {
    migrate(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, PAIR).await.unwrap();
    let pair = "'0f000000-0000-4000-8000-000000000001'";

    for sql in [
        offset("intercompany_not_charged", "NULL"),
        offset("not_charged", pair),
    ] {
        let refused = refusal(&mut tx, &sql).await;
        assert!(refused.contains("offsets_intercompany_shape"), "{refused}");
    }
    run(&mut tx, &offset("intercompany_not_charged", pair))
        .await
        .unwrap();

    for (change, check) in [
        (
            "initiator_company_id = NULL",
            "intercompany_settlements_initiator_side",
        ),
        (
            "counterpart_record_id = NULL",
            "intercompany_settlements_counterpart_side",
        ),
        (
            "counterpart_company_id = initiator_company_id",
            "intercompany_settlements_other",
        ),
        ("deleted_at = now()", "intercompany_settlements_deleted"),
        ("amount = 0", "intercompany_settlements_amount_check"),
        ("kind = 'other'", "intercompany_settlements_kind_check"),
    ] {
        let sql = format!("UPDATE finance.intercompany_settlements SET {change}");
        let refused = refusal(&mut tx, &sql).await;
        assert!(refused.contains(check), "{change}: {refused}");
    }
}

#[sqlx::test(migrations = false)]
async fn an_unknown_purpose_list_stops_the_migration(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE).await;
    let mut tx = pool.begin().await.unwrap();
    run(
        &mut tx,
        "ALTER TABLE finance.offsets DROP CONSTRAINT offsets_purpose_check;
         ALTER TABLE finance.offsets ADD CONSTRAINT offsets_purpose_check
           CHECK (purpose IN ('barter', 'encontro'))",
    )
    .await
    .unwrap();

    let refused = run(&mut tx, UP).await.unwrap_err();

    assert!(refused.contains("not in a known shape"), "{refused}");
}

#[sqlx::test(migrations = false)]
async fn a_payment_on_both_sides_is_a_kind_and_does_not_go_back_once_saved(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE_PAYMENTS).await;
    let mut conn = pool.acquire().await.unwrap();
    let payment = PAIR.replace("'not_charged'", "'payment'");
    let refused = run(&mut conn, &payment).await.unwrap_err();
    assert!(
        refused.contains("intercompany_settlements_kind_check"),
        "{refused}"
    );
    run(&mut conn, PAIR).await.unwrap();
    drop(conn);

    reapply_after(&pool, BEFORE_PAYMENTS).await;

    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, "DELETE FROM finance.intercompany_settlements")
        .await
        .unwrap();
    run(&mut tx, &payment).await.unwrap();
    let refused = run(&mut tx, PAYMENTS_DOWN).await.unwrap_err();
    assert!(refused.contains("does not go back"), "{refused}");
}

#[sqlx::test(migrations = false)]
async fn it_does_not_go_back_over_a_saved_pair(pool: PgPool) {
    migrate(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, PAIR).await.unwrap();

    let refused = run(&mut tx, DOWN).await.unwrap_err();

    assert!(refused.contains("does not go back"), "{refused}");
}
