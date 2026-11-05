use sqlx::{AssertSqlSafe, Connection, PgConnection, PgPool};
use uuid::Uuid;

use super::purge_repository::{PURGE_ORDER, authorize_purge};
use super::testing::migrate;

const RESTRICT_VIOLATION: &str = "23001";
const CHECK_VIOLATION: &str = "23514";

fn seed_sql(company: Uuid) -> String {
    let id = |_: &str| Uuid::now_v7();
    let (document, profile, rubric, center, code) = (id("d"), id("p"), id("r"), id("c"), id("rc"));
    let (mapping, import, run, version, employee) = (id("m"), id("i"), id("run"), id("v"), id("e"));
    let (guide, allocation) = (id("g"), id("a"));
    format!(
        "INSERT INTO payroll.documents (id, company_id, purpose, storage_key, media_type, size_bytes,
            sha256, document_date, uploaded_by, uploaded_at)
         VALUES ('{document}', '{company}', 'accountant_report', 'payroll/{company}/{document}',
            'application/pdf', 10, repeat('a', 64), '2026-10-31', '{company}', now());
         INSERT INTO payroll.charge_profiles (id, company_id, valid_from, employer_type, tax_regime,
            fpas, employer_inss_rate, rat_rate, fap_factor, fgts_rate, fgts_rounding,
            inss_substitution, pending_confirmation, created_by, created_at)
         VALUES ('{profile}', '{company}', '2026-01-01', 'rural_individual', 'rural_individual',
            '604', 0, 0, 10000, 800, 'truncate', 'funrural', true, '{company}', now());
         INSERT INTO payroll.charge_profile_third_parties (company_id, profile_id, entity, rate)
         VALUES ('{company}', '{profile}', 'incra', 20);
         INSERT INTO payroll.rubrics (id, company_id, code, description, nature, in_inss_base,
            in_fgts_base, in_irrf_base, management_category, in_provision_average, version, created_at)
         VALUES ('{rubric}', '{company}', '8781', 'Dias normais', 'earning', true, true, true,
            'salary', false, 1, now());
         INSERT INTO payroll.cost_centers (id, company_id, kind, name, name_key, version, created_at)
         VALUES ('{center}', '{company}', 'silo', 'Silo 3', 'silo 3', 1, now());
         INSERT INTO payroll.revenue_codes (id, company_id, code, description, component, version,
            created_at)
         VALUES ('{code}', '{company}', '1082', 'Fictício', 'third_parties', 1, now());
         INSERT INTO payroll.import_mappings (id, company_id, name, columns, version, created_at)
         VALUES ('{mapping}', '{company}', 'Contador', '{{}}', 1, now());
         INSERT INTO payroll.imports (id, company_id, format, file_id, mapping_id, mapping_snapshot,
            run_type, competence, status, validated_at, created_by, created_at)
         VALUES ('{import}', '{company}', 'csv', '{document}', '{mapping}', '{{}}', 'monthly',
            '2026-10-01', 'validated', now(), '{company}', now());
         INSERT INTO payroll.runs (id, company_id, competence, run_type, created_by, created_at)
         VALUES ('{run}', '{company}', '2026-10-01', 'monthly', '{company}', now());
         INSERT INTO payroll.run_versions (id, company_id, run_id, number, kind, source, import_id,
            reported_earnings, reported_deductions, reported_net, created_by, created_at)
         VALUES ('{version}', '{company}', '{run}', 1, 'recorded', 'file_import', '{import}',
            100, 0, 100, '{company}', now());
         INSERT INTO payroll.run_documents (id, company_id, run_id, document_id, attached_by,
            attached_at)
         VALUES ('{id1}', '{company}', '{run}', '{document}', '{company}', now());
         INSERT INTO payroll.run_employees (id, company_id, run_version_id, employee_id, partner_id,
            job_title, base_salary, monthly_hours, inss_base, fgts_base, fgts_amount, irrf_base)
         VALUES ('{employee}', '{company}', '{version}', '{id2}', '{id3}', 'Tratorista', 100, 22000,
            100, 100, 8, 100);
         INSERT INTO payroll.run_rubric_lines (id, company_id, run_employee_id, rubric_id, nature,
            reference, amount, position)
         VALUES ('{id4}', '{company}', '{employee}', '{rubric}', 'earning', 30000, 100, 0);
         INSERT INTO payroll.guides (id, company_id, competence, guide_kind, version, created_by,
            created_at)
         VALUES ('{guide}', '{company}', '2026-10-01', 'dctfweb_darf', 1, '{company}', now());
         INSERT INTO payroll.guide_titles (id, company_id, guide_id, title_id, role, linked_by,
            linked_at)
         VALUES ('{id8}', '{company}', '{guide}', '{id5}', 'personnel', '{company}', now());
         INSERT INTO payroll.guide_lines (id, company_id, guide_id, revenue_code_id, amount,
            created_by, created_at)
         VALUES ('{id6}', '{company}', '{guide}', '{code}', 36691, '{company}', now());
         INSERT INTO payroll.allocations (id, company_id, employee_id, scope, valid_from, origin,
            created_by, created_at)
         VALUES ('{allocation}', '{company}', '{id2}', 'default', '2026-10-01', 'user', '{company}',
            now());
         INSERT INTO payroll.allocation_shares (company_id, allocation_id, cost_center_id, share)
         VALUES ('{company}', '{allocation}', '{center}', 10000);
         INSERT INTO payroll.provision_openings (id, company_id, employee_id, kind, as_of, amount,
            document_id, created_by, created_at)
         VALUES ('{id7}', '{company}', '{id2}', 'vacation_due', '2026-10-01', 100, '{document}',
            '{company}', now());",
        id1 = Uuid::now_v7(),
        id2 = Uuid::now_v7(),
        id3 = Uuid::now_v7(),
        id4 = Uuid::now_v7(),
        id5 = Uuid::now_v7(),
        id6 = Uuid::now_v7(),
        id7 = Uuid::now_v7(),
        id8 = Uuid::now_v7(),
    )
}

async fn seed(pool: &PgPool, company: Uuid) {
    sqlx::raw_sql(AssertSqlSafe(seed_sql(company)))
        .execute(pool)
        .await
        .unwrap();
}

async fn sqlstate(conn: &mut PgConnection, statement: String) -> Option<String> {
    let mut tx = conn.begin().await.unwrap();
    let result = sqlx::raw_sql(AssertSqlSafe(statement))
        .execute(&mut *tx)
        .await;
    tx.rollback().await.unwrap();
    match result {
        Ok(_) => None,
        Err(error) => Some(
            error
                .as_database_error()
                .and_then(|error| error.code().map(|code| code.to_string()))
                .unwrap_or_else(|| format!("{error:?}")),
        ),
    }
}

async fn count(pool: &PgPool, table: &str, company: Uuid) -> i64 {
    sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT count(*) FROM payroll.{table} WHERE company_id = $1"
    )))
    .bind(company)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn every_table_refuses_delete_and_truncate_outside_the_purge(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    seed(&pool, company).await;
    let mut conn = pool.acquire().await.unwrap();

    for table in PURGE_ORDER {
        assert_eq!(count(&pool, table, company).await, 1, "{table} seeded");
        assert_eq!(
            sqlstate(
                &mut conn,
                format!("DELETE FROM payroll.{table} WHERE company_id = '{company}'")
            )
            .await
            .as_deref(),
            Some(RESTRICT_VIOLATION),
            "DELETE {table}"
        );
        assert_eq!(
            sqlstate(&mut conn, format!("TRUNCATE payroll.{table} CASCADE"))
                .await
                .as_deref(),
            Some(RESTRICT_VIOLATION),
            "TRUNCATE {table}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn recorded_facts_refuse_any_update_and_state_tables_only_their_state(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    seed(&pool, company).await;
    let mut conn = pool.acquire().await.unwrap();
    let refused = [
        ("runs", "label = 'x'"),
        ("run_versions", "reason = 'x'"),
        ("run_employees", "base_salary = 1"),
        ("run_rubric_lines", "amount = 1"),
        ("charge_profile_third_parties", "rate = 30"),
        ("allocation_shares", "share = 10000"),
        ("imports", "status = 'failed', problems = '[]'"),
        ("charge_profiles", "fgts_rate = 900"),
        ("charge_profiles", "valid_from = '2026-02-01'"),
        ("allocations", "valid_from = '2026-11-01'"),
        ("provision_openings", "amount = 1"),
        ("guide_lines", "amount = 1"),
        ("guides", "competence = '2026-11-01'"),
        ("guide_titles", "role = 'other_tax'"),
        ("run_documents", "attached_by = gen_random_uuid()"),
        ("documents", "sha256 = repeat('b', 64)"),
    ];
    for (table, change) in refused {
        assert_eq!(
            sqlstate(
                &mut conn,
                format!("UPDATE payroll.{table} SET {change} WHERE company_id = '{company}'")
            )
            .await
            .as_deref(),
            Some(RESTRICT_VIOLATION),
            "UPDATE {table} SET {change}"
        );
    }
    let accepted = [
        (
            "charge_profiles",
            format!(
                "pending_confirmation = false, confirmed_at = now(), confirmed_by = '{company}'"
            ),
        ),
        (
            "charge_profiles",
            format!("superseded_at = now(), superseded_by = '{company}'"),
        ),
        ("allocations", "superseded_at = now()".to_string()),
        ("provision_openings", "superseded_at = now()".to_string()),
        ("guide_lines", "superseded_at = now()".to_string()),
        (
            "guides",
            format!("removed_at = now(), removed_by = '{company}', version = 2"),
        ),
        (
            "guide_titles",
            format!("unlinked_at = now(), unlinked_by = '{company}'"),
        ),
        (
            "run_documents",
            format!("detached_at = now(), detached_by = '{company}'"),
        ),
        ("documents", "purged_at = now()".to_string()),
        (
            "rubrics",
            "description = 'Dias trabalhados', version = 2".to_string(),
        ),
        ("cost_centers", "deleted_at = now()".to_string()),
        ("revenue_codes", "description = 'Outro'".to_string()),
        ("import_mappings", "name = 'Outro'".to_string()),
    ];
    for (table, change) in accepted {
        assert_eq!(
            sqlstate(
                &mut conn,
                format!("UPDATE payroll.{table} SET {change} WHERE company_id = '{company}'")
            )
            .await,
            None,
            "UPDATE {table} SET {change}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_purge_deletes_only_its_own_company_and_only_inside_its_transaction(pool: PgPool) {
    migrate(&pool).await;
    let a = Uuid::now_v7();
    let b = Uuid::now_v7();
    seed(&pool, a).await;
    seed(&pool, b).await;
    let mut conn = pool.acquire().await.unwrap();

    let mut tx = conn.begin().await.unwrap();
    authorize_purge(&mut tx, a).await.unwrap();
    for table in PURGE_ORDER {
        sqlx::query(AssertSqlSafe(format!(
            "DELETE FROM payroll.{table} WHERE company_id = $1"
        )))
        .bind(a)
        .execute(&mut *tx)
        .await
        .unwrap_or_else(|error| panic!("purge {table}: {error}"));
    }
    let other = sqlx::query("DELETE FROM payroll.run_rubric_lines WHERE company_id = $1")
        .bind(b)
        .execute(&mut *tx)
        .await
        .unwrap_err();
    assert_eq!(
        other.as_database_error().unwrap().code().as_deref(),
        Some(RESTRICT_VIOLATION)
    );
    tx.rollback().await.unwrap();

    let mut tx = conn.begin().await.unwrap();
    authorize_purge(&mut tx, a).await.unwrap();
    for table in PURGE_ORDER {
        sqlx::query(AssertSqlSafe(format!(
            "DELETE FROM payroll.{table} WHERE company_id = $1"
        )))
        .bind(a)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();

    for table in PURGE_ORDER {
        assert_eq!(count(&pool, table, a).await, 0, "{table} of A");
        assert_eq!(count(&pool, table, b).await, 1, "{table} of B");
    }
    seed(&pool, a).await;
    assert_eq!(
        sqlstate(
            &mut conn,
            format!("DELETE FROM payroll.run_rubric_lines WHERE company_id = '{a}'")
        )
        .await
        .as_deref(),
        Some(RESTRICT_VIOLATION)
    );
}

async fn allocation_with(pool: &PgPool, company: Uuid, shares: &[i32]) -> Result<(), String> {
    let mut tx = pool.begin().await.unwrap();
    let allocation = Uuid::now_v7();
    let insert = sqlx::query(
        "INSERT INTO payroll.allocations (id, company_id, employee_id, scope, valid_from, origin,
            created_by, created_at)
         VALUES ($1, $2, $3, 'month', '2026-10-01', 'user', $2, now())",
    )
    .bind(allocation)
    .bind(company)
    .bind(Uuid::now_v7())
    .execute(&mut *tx)
    .await;
    insert.map_err(|error| error.to_string())?;
    for share in shares {
        let center = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO payroll.cost_centers (id, company_id, kind, name, name_key, version, created_at)
             VALUES ($1, $2, 'machine', $3, $3, 1, now())",
        )
        .bind(center)
        .bind(company)
        .bind(center.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO payroll.allocation_shares (company_id, allocation_id, cost_center_id, share)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(company)
        .bind(allocation)
        .bind(center)
        .bind(share)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.map_err(|error| {
        let database = error.as_database_error();
        format!(
            "{}:{}",
            database
                .and_then(|error| error.code().map(|code| code.to_string()))
                .unwrap_or_default(),
            database
                .and_then(|error| error.constraint())
                .unwrap_or_default()
        )
    })
}

#[sqlx::test(migrations = false)]
async fn an_allocation_must_sum_to_one_hundred_percent_at_commit(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    let refused = format!("{CHECK_VIOLATION}:allocation_shares_total");

    assert_eq!(
        allocation_with(&pool, company, &[]).await,
        Err(refused.clone())
    );
    assert_eq!(
        allocation_with(&pool, company, &[6000, 3000]).await,
        Err(refused)
    );
    assert_eq!(allocation_with(&pool, company, &[6000, 4000]).await, Ok(()));
    assert_eq!(count(&pool, "allocations", company).await, 1);
}

#[sqlx::test(migrations = false)]
async fn company_scoped_foreign_keys_refuse_another_company_s_parent(pool: PgPool) {
    migrate(&pool).await;
    let a = Uuid::now_v7();
    let b = Uuid::now_v7();
    seed(&pool, a).await;
    let rubric_of_a: Uuid =
        sqlx::query_scalar("SELECT id FROM payroll.rubrics WHERE company_id = $1")
            .bind(a)
            .fetch_one(&pool)
            .await
            .unwrap();
    let employee_of_a: Uuid =
        sqlx::query_scalar("SELECT id FROM payroll.run_employees WHERE company_id = $1")
            .bind(a)
            .fetch_one(&pool)
            .await
            .unwrap();

    let error = sqlx::query(
        "INSERT INTO payroll.run_rubric_lines (id, company_id, run_employee_id, rubric_id, nature,
            amount, position)
         VALUES ($1, $2, $3, $4, 'earning', 1, 9)",
    )
    .bind(Uuid::now_v7())
    .bind(b)
    .bind(employee_of_a)
    .bind(rubric_of_a)
    .execute(&pool)
    .await
    .unwrap_err();

    assert_eq!(
        error.as_database_error().unwrap().constraint(),
        Some("run_rubric_lines_employee_fkey")
    );
}

#[sqlx::test(migrations = false)]
async fn the_document_retention_is_five_years_from_its_date_or_upload(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    let insert = |date: Option<&'static str>| {
        let id = Uuid::now_v7();
        sqlx::query_scalar::<_, chrono::NaiveDate>(
            "INSERT INTO payroll.documents (id, company_id, purpose, storage_key, media_type,
                size_bytes, sha256, document_date, uploaded_by, uploaded_at)
             VALUES ($1, $2, 'import_file', 'payroll/' || $2 || '/' || $1, 'text/csv', 1,
                repeat('c', 64), $3::date, $2, '2026-11-06T01:30:00Z')
             RETURNING retain_until",
        )
        .bind(id)
        .bind(company)
        .bind(date)
    };

    assert_eq!(
        insert(Some("2026-10-31")).fetch_one(&pool).await.unwrap(),
        "2031-10-31".parse::<chrono::NaiveDate>().unwrap()
    );
    assert_eq!(
        insert(None).fetch_one(&pool).await.unwrap(),
        "2031-11-05".parse::<chrono::NaiveDate>().unwrap()
    );
}

#[sqlx::test(migrations = false)]
async fn migrations_go_down_and_up_again_and_down_refuses_recorded_runs(pool: PgPool) {
    migrate(&pool).await;
    let migrator = sqlx::migrate!();
    let mut conn = pool.acquire().await.unwrap();
    migrator.undo(&mut *conn, 0).await.unwrap();
    let tables: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.tables WHERE table_schema = 'payroll'
           AND table_name <> '_sqlx_migrations'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(tables, 0);

    migrator.run(&mut *conn).await.unwrap();
    seed(&pool, Uuid::now_v7()).await;
    assert!(migrator.undo(&mut *conn, 0).await.is_err());
    let runs: i64 = sqlx::query_scalar("SELECT count(*) FROM payroll.run_versions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(runs, 1);
}

#[sqlx::test(migrations = false)]
async fn the_config_down_migration_refuses_while_reference_data_exists(pool: PgPool) {
    migrate(&pool).await;
    sqlx::query(
        "INSERT INTO payroll.cost_centers (id, company_id, kind, name, name_key, version, created_at)
         VALUES ($1, $2, 'silo', 'Silo 3', 'silo 3', 1, now())",
    )
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    let migrator = sqlx::migrate!();
    let mut conn = pool.acquire().await.unwrap();

    assert!(migrator.undo(&mut *conn, 0).await.is_err());

    let centers: i64 = sqlx::query_scalar("SELECT count(*) FROM payroll.cost_centers")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(centers, 1);
}

#[sqlx::test(migrations = false)]
async fn a_session_level_or_unbound_purge_setting_opens_nothing(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    seed(&pool, company).await;
    let mut conn = pool.acquire().await.unwrap();

    for setting in [
        format!("SELECT set_config('payroll.purging_company', '{company}', false)"),
        format!(
            "SELECT set_config('payroll.purging_company', '{company}:' || (txid_current() - 1), true)"
        ),
    ] {
        sqlx::raw_sql(AssertSqlSafe(setting.clone()))
            .execute(&mut *conn)
            .await
            .unwrap();
        assert_eq!(
            sqlstate(
                &mut conn,
                format!("DELETE FROM payroll.run_rubric_lines WHERE company_id = '{company}'")
            )
            .await
            .as_deref(),
            Some(RESTRICT_VIOLATION),
            "{setting}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn update_stays_refused_while_the_purge_is_authorized(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    seed(&pool, company).await;
    let mut conn = pool.acquire().await.unwrap();
    let mut tx = conn.begin().await.unwrap();
    authorize_purge(&mut tx, company).await.unwrap();

    let error = sqlx::query("UPDATE payroll.run_rubric_lines SET amount = 1 WHERE company_id = $1")
        .bind(company)
        .execute(&mut *tx)
        .await
        .unwrap_err();

    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some(RESTRICT_VIOLATION)
    );
}

#[sqlx::test(migrations = false)]
async fn reference_rows_never_change_company_and_closed_versions_take_no_lines(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    seed(&pool, company).await;
    let mut conn = pool.acquire().await.unwrap();
    for table in [
        "rubrics",
        "cost_centers",
        "revenue_codes",
        "import_mappings",
    ] {
        assert_eq!(
            sqlstate(
                &mut conn,
                format!("UPDATE payroll.{table} SET company_id = gen_random_uuid() WHERE company_id = '{company}'")
            )
            .await
            .as_deref(),
            Some(RESTRICT_VIOLATION),
            "{table}"
        );
    }
    let (run, employee, rubric): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "SELECT v.run_id, e.id, (SELECT id FROM payroll.rubrics WHERE company_id = $1)
         FROM payroll.run_employees e
         JOIN payroll.run_versions v ON v.company_id = e.company_id AND v.id = e.run_version_id
         WHERE e.company_id = $1",
    )
    .bind(company)
    .fetch_one(&pool)
    .await
    .unwrap();
    let line = format!(
        "INSERT INTO payroll.run_rubric_lines (id, company_id, run_employee_id, rubric_id, nature, amount, position)
         VALUES (gen_random_uuid(), '{company}', '{employee}', '{rubric}', 'earning', 5, 7)"
    );
    assert_eq!(
        sqlstate(&mut conn, line.clone()).await,
        None,
        "the current version is open"
    );
    sqlx::query(
        "INSERT INTO payroll.run_versions (id, company_id, run_id, number, kind, source, reason, created_by, created_at)
         VALUES ($1, $2, $3, 2, 'reversal', 'manual', 'Estorno', $2, now())",
    )
    .bind(Uuid::now_v7())
    .bind(company)
    .bind(run)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        sqlstate(&mut conn, line).await.as_deref(),
        Some(RESTRICT_VIOLATION)
    );
}
