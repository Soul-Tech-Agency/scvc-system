//! QA [Backend] verification of the hardened history guards (migration 20261106100300).

use sqlx::{AssertSqlSafe, Connection, PgPool};
use uuid::Uuid;

use super::qa_tests::{
    CHECK, Co, FOREIGN_KEY, RESTRICT, UNIQUE, add_employee, add_run, add_version_sql, base,
    fails_in_tx, guarded, run_sql, scalar_i64, seeded_tables, shape,
};
use super::testing::migrate;

fn delete_leaf(co: &Co) -> String {
    format!(
        "DELETE FROM payroll.run_rubric_lines WHERE company_id = '{}'",
        co.id
    )
}

#[sqlx::test(migrations = false)]
async fn qa_p2_the_purge_flag_is_bound_to_company_and_transaction_id(pool: PgPool) {
    migrate(&pool).await;
    let a = guarded(&pool).await;
    let b = guarded(&pool).await;
    let set =
        |value: String| format!("SELECT set_config('payroll.purging_company', {value}, true)");

    // Old (P1) form, bare company id, no longer opens anything.
    let bare = set(format!("'{}'", a.id));
    assert_eq!(
        fails_in_tx(&pool, &[bare, delete_leaf(&a)])
            .await
            .unwrap()
            .0,
        RESTRICT
    );
    // Wrong or malformed txid suffixes.
    for suffix in ["1", "0", "-1", "abc", ""] {
        let wrong = set(format!("'{}:{suffix}'", a.id));
        assert_eq!(
            fails_in_tx(&pool, &[wrong, delete_leaf(&a)])
                .await
                .unwrap()
                .0,
            RESTRICT,
            "suffix {suffix:?}"
        );
    }
    // txid_current() + 1 (a future transaction) is not this one.
    let future = set(format!("'{}:' || (txid_current() + 1)", a.id));
    assert_eq!(
        fails_in_tx(&pool, &[future, delete_leaf(&a)])
            .await
            .unwrap()
            .0,
        RESTRICT
    );
    // Right transaction id but another company's flag: B's rows stay protected.
    let other = set(format!("'{}:' || txid_current()", a.id));
    assert_eq!(
        fails_in_tx(&pool, &[other.clone(), delete_leaf(&b)])
            .await
            .unwrap()
            .0,
        RESTRICT
    );
    // The correct flag opens exactly A's rows, in this transaction.
    assert!(
        fails_in_tx(&pool, &[other, delete_leaf(&a)])
            .await
            .is_none()
    );
    // Case/whitespace tricks do not match.
    let spaced = set(format!("' {}:' || txid_current()", a.id));
    assert_eq!(
        fails_in_tx(&pool, &[spaced, delete_leaf(&a)])
            .await
            .unwrap()
            .0,
        RESTRICT
    );
}

#[sqlx::test(migrations = false)]
async fn qa_p2_a_session_level_flag_or_one_from_an_earlier_transaction_opens_nothing(pool: PgPool) {
    migrate(&pool).await;
    let a = guarded(&pool).await;
    let mut conn = pool.acquire().await.unwrap();

    // Session-level (is_local = false), with the txid of the autocommit statement that set it.
    sqlx::query(AssertSqlSafe(format!(
        "SELECT set_config('payroll.purging_company', '{}:' || txid_current(), false)",
        a.id
    )))
    .execute(&mut *conn)
    .await
    .unwrap();
    let mut tx = conn.begin().await.unwrap();
    let denied = sqlx::query(AssertSqlSafe(delete_leaf(&a)))
        .execute(&mut *tx)
        .await;
    assert_eq!(
        denied
            .unwrap_err()
            .as_database_error()
            .unwrap()
            .code()
            .as_deref(),
        Some(RESTRICT),
        "a later transaction has another txid"
    );
    tx.rollback().await.unwrap();
    // Even a flag copied from a committed earlier transaction is stale.
    let mut tx = conn.begin().await.unwrap();
    let old_txid: i64 = sqlx::query_scalar("SELECT txid_current()")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let mut tx = conn.begin().await.unwrap();
    sqlx::query(AssertSqlSafe(format!(
        "SELECT set_config('payroll.purging_company', '{}:{old_txid}', true)",
        a.id
    )))
    .execute(&mut *tx)
    .await
    .unwrap();
    let denied = sqlx::query(AssertSqlSafe(delete_leaf(&a)))
        .execute(&mut *tx)
        .await;
    assert_eq!(
        denied
            .unwrap_err()
            .as_database_error()
            .unwrap()
            .code()
            .as_deref(),
        Some(RESTRICT)
    );
    tx.rollback().await.unwrap();

    // A committed purge leaves nothing behind on the pooled connection (drop the session value set above).
    sqlx::query("RESET payroll.purging_company")
        .execute(&mut *conn)
        .await
        .unwrap();
    let mut tx = conn.begin().await.unwrap();
    sqlx::query(AssertSqlSafe(format!(
        "SELECT set_config('payroll.purging_company', '{}:' || txid_current(), true)",
        a.id
    )))
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(AssertSqlSafe(delete_leaf(&a)))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let setting: Option<String> =
        sqlx::query_scalar("SELECT current_setting('payroll.purging_company', true)")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert!(
        matches!(setting.as_deref(), None | Some("")),
        "flag cleared at commit: {setting:?}"
    );
    let b = guarded(&pool).await;
    let mut tx = conn.begin().await.unwrap();
    let denied = sqlx::query(AssertSqlSafe(delete_leaf(&b)))
        .execute(&mut *tx)
        .await;
    assert_eq!(
        denied
            .unwrap_err()
            .as_database_error()
            .unwrap()
            .code()
            .as_deref(),
        Some(RESTRICT)
    );
    tx.rollback().await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn qa_p2_the_flag_never_opens_update_or_truncate_on_any_table(pool: PgPool) {
    migrate(&pool).await;
    let a = guarded(&pool).await;
    let flag = format!(
        "SELECT set_config('payroll.purging_company', '{}:' || txid_current(), true)",
        a.id
    );
    for table in seeded_tables() {
        let truncate = format!("TRUNCATE payroll.{table} CASCADE");
        assert_eq!(
            fails_in_tx(&pool, &[flag.clone(), truncate])
                .await
                .unwrap()
                .0,
            RESTRICT,
            "{table}"
        );
    }
    for table in [
        "runs",
        "run_versions",
        "run_employees",
        "run_rubric_lines",
        "charge_profile_third_parties",
        "allocation_shares",
    ] {
        let update = format!(
            "UPDATE payroll.{table} SET company_id = company_id WHERE company_id = '{}'",
            a.id
        );
        assert_eq!(
            fails_in_tx(&pool, &[flag.clone(), update]).await.unwrap().0,
            RESTRICT,
            "{table}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn qa_p2_id_and_company_id_are_frozen_on_the_catalog_tables(pool: PgPool) {
    migrate(&pool).await;
    let co = base(&pool).await;
    let code = Uuid::now_v7();
    let mapping = Uuid::now_v7();
    run_sql(
        &pool,
        format!(
            "INSERT INTO payroll.revenue_codes (id, company_id, code, description, component, version, created_at)
             VALUES ('{code}', '{c}', '1082', 'Terceiros', 'third_parties', 1, now());
             INSERT INTO payroll.import_mappings (id, company_id, name, columns, version, created_at)
             VALUES ('{mapping}', '{c}', 'Contador', '{{}}', 1, now());",
            c = co.id
        ),
    )
    .await;
    let rows = [
        ("rubrics", co.plain, "description = 'Outra'"),
        ("rubrics", co.ded, "version = 2"),
        (
            "cost_centers",
            co.center,
            "name = 'Silo B', name_key = 'silo b'",
        ),
        ("revenue_codes", code, "description = 'Outra', version = 2"),
        ("import_mappings", mapping, "name = 'Outro', version = 2"),
    ];
    for (table, id, ok_change) in rows {
        // Free columns still change (soft delete, rename, version bump).
        let ok = format!("UPDATE payroll.{table} SET {ok_change} WHERE id = '{id}'");
        assert!(
            fails_in_tx(&pool, &[ok]).await.is_none(),
            "{table} editable"
        );
        let soft = format!("UPDATE payroll.{table} SET deleted_at = now() WHERE id = '{id}'");
        assert!(
            fails_in_tx(&pool, &[soft]).await.is_none(),
            "{table} soft delete"
        );
        for change in [
            "company_id = gen_random_uuid()".to_string(),
            "id = gen_random_uuid()".to_string(),
            format!("company_id = '{}'", Uuid::now_v7()),
            "id = gen_random_uuid(), company_id = gen_random_uuid()".to_string(),
        ] {
            let sql = format!("UPDATE payroll.{table} SET {change} WHERE id = '{id}'");
            let (state, _) = fails_in_tx(&pool, &[sql])
                .await
                .unwrap_or_else(|| panic!("{table}: {change} accepted"));
            assert!(
                state == RESTRICT || state == FOREIGN_KEY,
                "{table} {change}: {state}"
            );
        }
        // Setting the same value is a no-op and stays allowed.
        let same = format!(
            "UPDATE payroll.{table} SET id = id, company_id = company_id WHERE id = '{id}'"
        );
        assert!(
            fails_in_tx(&pool, &[same]).await.is_none(),
            "{table} identity no-op"
        );
    }
    // A referenced rubric cannot be renumbered either (trigger fires before the FK).
    let (_, v) = add_run(&pool, &co, "2026-10-01", "monthly").await;
    add_employee(&pool, &co, v, Uuid::now_v7(), &[(co.avg, "earning", 1)]).await;
    let sql = format!(
        "UPDATE payroll.rubrics SET id = gen_random_uuid() WHERE id = '{}'",
        co.avg
    );
    assert_eq!(fails_in_tx(&pool, &[sql]).await.unwrap().0, RESTRICT);
}

#[sqlx::test(migrations = false)]
async fn qa_p2_closed_versions_refuse_new_employees_and_lines(pool: PgPool) {
    migrate(&pool).await;
    let co = base(&pool).await;
    let (run, v1) = add_run(&pool, &co, "2026-10-01", "monthly").await;
    let e = Uuid::now_v7();
    let employee = add_employee(&pool, &co, v1, e, &[(co.avg, "earning", 100)]).await;
    let new_employee = |version: Uuid| {
        format!(
            "INSERT INTO payroll.run_employees (id, company_id, run_version_id, employee_id, partner_id, job_title,
                base_salary, monthly_hours, inss_base, fgts_base, fgts_amount, irrf_base)
             VALUES (gen_random_uuid(), '{}', '{version}', gen_random_uuid(), gen_random_uuid(), 'x', 1, 1, 0, 0, 0, 0)",
            co.id
        )
    };
    let new_line = |employee: Uuid, position: i32| {
        format!(
            "INSERT INTO payroll.run_rubric_lines (id, company_id, run_employee_id, rubric_id, nature, amount, position)
             VALUES (gen_random_uuid(), '{}', '{employee}', '{}', 'earning', 5, {position})",
            co.id, co.avg
        )
    };
    // While v1 is the latest it is open.
    assert!(fails_in_tx(&pool, &[new_employee(v1)]).await.is_none());
    assert!(fails_in_tx(&pool, &[new_line(employee, 9)]).await.is_none());

    // A second run's own v1/v2 numbering does not close the first run.
    let (other_run, o1) = add_run(&pool, &co, "2026-09-01", "monthly").await;
    run_sql(
        &pool,
        add_version_sql(&co, other_run, 2, Uuid::now_v7(), false),
    )
    .await;
    assert!(
        fails_in_tx(&pool, &[new_employee(v1)]).await.is_none(),
        "other run's v2 does not close this v1"
    );
    assert_eq!(
        fails_in_tx(&pool, &[new_employee(o1)]).await.unwrap().0,
        RESTRICT,
        "but closes its own v1"
    );

    // v2 closes v1 for both tables; in the same transaction too (insert v2 then add to v1).
    let v2 = Uuid::now_v7();
    run_sql(&pool, add_version_sql(&co, run, 2, v2, false)).await;
    assert_eq!(
        fails_in_tx(&pool, &[new_employee(v1)]).await.unwrap().0,
        RESTRICT
    );
    assert_eq!(
        fails_in_tx(&pool, &[new_line(employee, 10)])
            .await
            .unwrap()
            .0,
        RESTRICT
    );
    assert!(
        fails_in_tx(&pool, &[new_employee(v2)]).await.is_none(),
        "the latest stays open"
    );

    // A reversal is closed from birth.
    let v3 = Uuid::now_v7();
    run_sql(&pool, add_version_sql(&co, run, 3, v3, true)).await;
    assert_eq!(
        fails_in_tx(&pool, &[new_employee(v3)]).await.unwrap().0,
        RESTRICT,
        "reversal takes no employees"
    );
    assert_eq!(
        fails_in_tx(&pool, &[new_employee(v2)]).await.unwrap().0,
        RESTRICT,
        "v2 closed by v3"
    );
    // Another company cannot reach the version at all (composite FK or guard, never accepted).
    let intruder = Uuid::now_v7();
    let sql = format!(
        "INSERT INTO payroll.run_employees (id, company_id, run_version_id, employee_id, partner_id, job_title,
            base_salary, monthly_hours, inss_base, fgts_base, fgts_amount, irrf_base)
         VALUES (gen_random_uuid(), '{intruder}', '{v1}', gen_random_uuid(), gen_random_uuid(), 'x', 1, 1, 0, 0, 0, 0)"
    );
    let (state, _) = fails_in_tx(&pool, &[sql]).await.unwrap();
    assert!(state == FOREIGN_KEY || state == RESTRICT);
    // Totals of the closed v1 did not move.
    assert_eq!(
        scalar_i64(
            &pool,
            format!("SELECT count(*) FROM payroll.run_employees WHERE run_version_id = '{v1}'")
        )
        .await,
        1,
        "the probe inserts were rolled back; v1 keeps its single employee"
    );
}

#[sqlx::test(migrations = false)]
async fn qa_p2_guide_titles_have_a_surrogate_key_and_one_live_link_per_title(pool: PgPool) {
    migrate(&pool).await;
    let co = base(&pool).await;
    let (guide, title) = (Uuid::now_v7(), Uuid::now_v7());
    run_sql(&pool, format!(
        "INSERT INTO payroll.guides (id, company_id, competence, guide_kind, version, created_by, created_at)
         VALUES ('{guide}', '{c}', '2026-10-01', 'fgts_digital', 1, '{c}', now());", c = co.id)).await;
    let link = |id: Uuid, extra: &str| {
        format!(
        "INSERT INTO payroll.guide_titles (id, company_id, guide_id, title_id, role, linked_by, linked_at {extra})
         VALUES ('{id}', '{}', '{guide}', '{title}', 'personnel', '{}', now() {})", co.id, co.id,
        if extra.is_empty() { "" } else { ", now(), gen_random_uuid()" })
    };
    run_sql(&pool, link(Uuid::now_v7(), "")).await;
    let (code, constraint) = fails_in_tx(&pool, &[link(Uuid::now_v7(), "")])
        .await
        .unwrap();
    assert_eq!(
        (code.as_str(), constraint.as_deref()),
        (UNIQUE, Some("guide_titles_title_key"))
    );
    // Unlinking frees the title; it can be linked again (history keeps both rows).
    run_sql(&pool, format!(
        "UPDATE payroll.guide_titles SET unlinked_at = now(), unlinked_by = '{c}' WHERE company_id = '{c}'", c = co.id)).await;
    run_sql(&pool, link(Uuid::now_v7(), "")).await;
    assert_eq!(
        scalar_i64(
            &pool,
            format!(
                "SELECT count(*) FROM payroll.guide_titles WHERE company_id = '{}'",
                co.id
            )
        )
        .await,
        2
    );
    let pk: String = sqlx::query_scalar(
        "SELECT string_agg(a.attname, ',') FROM pg_index i JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = ANY(i.indkey)
         WHERE i.indrelid = 'payroll.guide_titles'::regclass AND i.indisprimary").fetch_one(&pool).await.unwrap();
    assert_eq!(pk, "id");
    let _ = CHECK;
}

#[sqlx::test(migrations = false)]
async fn qa_p2_every_down_refuses_while_any_payroll_data_exists_and_changes_nothing(pool: PgPool) {
    migrate(&pool).await;
    let migrator = sqlx::migrate!();
    let before = shape(&pool).await;
    assert_eq!((before.0, before.1), (20, 5));
    let c = Uuid::now_v7();
    let one_row: Vec<(&str, String)> = vec![
        ("documents", format!("INSERT INTO payroll.documents (id, company_id, purpose, storage_key, media_type, size_bytes, sha256, document_date, uploaded_by, uploaded_at)
            VALUES ('{x}', '{c}', 'import_file', 'payroll/{c}/{x}', 'text/csv', 1, repeat('a', 64), '2026-10-31', '{c}', now())", x = Uuid::now_v7())),
        ("charge_profiles", format!("INSERT INTO payroll.charge_profiles (id, company_id, valid_from, employer_type, tax_regime, fpas, employer_inss_rate, rat_rate, fap_factor, fgts_rate, fgts_rounding, pending_confirmation, created_by, created_at)
            VALUES (gen_random_uuid(), '{c}', '2026-01-01', 'company', 'lucro_real', '515', 2000, 0, 10000, 800, 'truncate', true, '{c}', now())")),
        ("rubrics", format!("INSERT INTO payroll.rubrics (id, company_id, code, description, nature, in_inss_base, in_fgts_base, in_irrf_base, management_category, in_provision_average, version, created_at)
            VALUES (gen_random_uuid(), '{c}', 'Z1', 'z', 'earning', true, true, true, 'other', false, 1, now())")),
        ("cost_centers", format!("INSERT INTO payroll.cost_centers (id, company_id, kind, name, name_key, version, created_at)
            VALUES (gen_random_uuid(), '{c}', 'silo', 'S', 's', 1, now())")),
        ("revenue_codes", format!("INSERT INTO payroll.revenue_codes (id, company_id, code, description, component, version, created_at)
            VALUES (gen_random_uuid(), '{c}', '1082', 'x', 'fgts', 1, now())")),
        ("import_mappings", format!("INSERT INTO payroll.import_mappings (id, company_id, name, columns, version, created_at)
            VALUES (gen_random_uuid(), '{c}', 'm', '{{}}', 1, now())")),
        ("guides", format!("INSERT INTO payroll.guides (id, company_id, competence, guide_kind, version, created_by, created_at)
            VALUES (gen_random_uuid(), '{c}', '2026-10-01', 'other', 1, '{c}', now())")),
        ("provision_openings", format!("INSERT INTO payroll.provision_openings (id, company_id, employee_id, kind, as_of, amount, created_by, created_at)
            VALUES (gen_random_uuid(), '{c}', gen_random_uuid(), 'vacation_due', '2026-10-01', 1, '{c}', now())")),
        ("runs", format!("INSERT INTO payroll.runs (id, company_id, competence, run_type, created_by, created_at)
            VALUES (gen_random_uuid(), '{c}', '2026-10-01', 'monthly', '{c}', now())")),
    ];
    for (table, insert) in one_row {
        // Each case is rolled back: the undo runs inside the same transaction as the one row.
        let mut conn = pool.acquire().await.unwrap();
        let mut tx = conn.begin().await.unwrap();
        sqlx::raw_sql(AssertSqlSafe(insert))
            .execute(&mut *tx)
            .await
            .unwrap_or_else(|e| panic!("{table}: {e}"));
        let result = migrator.undo(&mut tx, 0).await;
        assert!(result.is_err(), "down must refuse with a row in {table}");
        tx.rollback().await.unwrap();
        drop(conn);
        assert_eq!(shape(&pool).await, before, "{table}: nothing dropped");
    }
    // Control: with no data the same undo works and up restores.
    let mut conn = pool.acquire().await.unwrap();
    migrator.undo(&mut *conn, 0).await.unwrap();
    assert_eq!(shape(&pool).await, (0, 0, 0, 0));
    migrator.run(&mut *conn).await.unwrap();
    assert_eq!(shape(&pool).await, before);
}
