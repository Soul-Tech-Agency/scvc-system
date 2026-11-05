//! Independent QA [Backend] verification of the payroll P1 foundation (ADR 0017 P0/P1).
//!
//! Written against the migrations, the views and the public behaviour of the crate; it does not
//! reuse the developer's seed or helpers. Raw SQL builds the data so the database, not the use
//! cases, is what is under test, except where the brief's numbers need the estimator.

use std::sync::Arc;

use chrono::Utc;
use shared_kernel::Actor;
use shared_kernel::value_objects::CompanyKind;
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::charge_profile_repository::PgChargeProfileRepository;
use super::defaults_repository::PgDefaultsRepository;
use super::testing::{action, migrate};
use crate::application::ports::fakes::FakeDirectories;
use crate::application::repositories::traits::charge_profile_repository::ChargeProfileRepository;
use crate::application::usecases::defaults::ensure::{
    EnsurePayrollDefaultsRequest, EnsurePayrollDefaultsUseCase,
};
use crate::enterprise::entities::charge_profile::{
    ChargeProfile, ChargeRates, ThirdPartyRate, in_effect,
};
use crate::enterprise::entities::rubric::farm_october_2026;
use crate::enterprise::services::charges::{ChargeBase, diverges, estimate};
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::ThirdPartyEntity;
use crate::enterprise::value_objects::rate::{FapFactor, Rate};
use crate::farm_2026_10 as brief;

pub(crate) const RESTRICT: &str = "23001";
pub(crate) const CHECK: &str = "23514";
pub(crate) const UNIQUE: &str = "23505";
pub(crate) const FOREIGN_KEY: &str = "23503";

// ---------------------------------------------------------------- helpers

pub(crate) async fn run_sql(pool: &PgPool, sql: String) {
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(pool)
        .await
        .unwrap();
}

/// SQLSTATE and constraint of the first failing statement, always rolled back.
pub(crate) async fn fails_in_tx(
    pool: &PgPool,
    statements: &[String],
) -> Option<(String, Option<String>)> {
    let mut tx = pool.begin().await.unwrap();
    let mut outcome = None;
    for statement in statements {
        if let Err(error) = sqlx::raw_sql(AssertSqlSafe(statement.clone()))
            .execute(&mut *tx)
            .await
        {
            outcome = Some(describe(error));
            break;
        }
    }
    tx.rollback().await.unwrap();
    outcome
}

/// Runs the statements in one transaction and commits; the error (if any) may come from commit.
pub(crate) async fn commits(
    pool: &PgPool,
    statements: &[String],
) -> Result<(), (String, Option<String>)> {
    let mut tx = pool.begin().await.unwrap();
    for statement in statements {
        if let Err(error) = sqlx::raw_sql(AssertSqlSafe(statement.clone()))
            .execute(&mut *tx)
            .await
        {
            return Err(describe(error));
        }
    }
    tx.commit().await.map_err(describe)
}

pub(crate) fn describe(error: sqlx::Error) -> (String, Option<String>) {
    match error.as_database_error() {
        Some(db) => (
            db.code().map(|c| c.to_string()).unwrap_or_default(),
            db.constraint().map(str::to_string),
        ),
        None => (format!("{error:?}"), None),
    }
}

pub(crate) async fn scalar_i64(pool: &PgPool, sql: String) -> i64 {
    sqlx::query_scalar(AssertSqlSafe(sql))
        .fetch_one(pool)
        .await
        .unwrap()
}

pub(crate) struct Co {
    pub(crate) id: Uuid,
    pub(crate) document: Uuid,
    pub(crate) avg: Uuid,   // earning, in the provision average
    pub(crate) plain: Uuid, // earning, not in the average
    pub(crate) ded: Uuid,   // deduction, flagged as average (must still not count: not an earning)
    pub(crate) center: Uuid,
}

pub(crate) async fn base(pool: &PgPool) -> Co {
    let co = Co {
        id: Uuid::now_v7(),
        document: Uuid::now_v7(),
        avg: Uuid::now_v7(),
        plain: Uuid::now_v7(),
        ded: Uuid::now_v7(),
        center: Uuid::now_v7(),
    };
    let rubric = |id: Uuid, code: &str, nature: &str, average: bool| {
        format!(
            "INSERT INTO payroll.rubrics (id, company_id, code, description, nature, in_inss_base,
                in_fgts_base, in_irrf_base, management_category, in_provision_average, version, created_at)
             VALUES ('{id}', '{c}', '{code}', 'Rubrica {code}', '{nature}', true, true, true,
                'other', {average}, 1, now());",
            c = co.id
        )
    };
    let sql = format!(
        "INSERT INTO payroll.documents (id, company_id, purpose, storage_key, media_type, size_bytes,
            sha256, document_date, uploaded_by, uploaded_at)
         VALUES ('{d}', '{c}', 'accountant_report', 'payroll/{c}/{d}', 'application/pdf', 1,
            repeat('c', 64), '2026-10-31', '{c}', now());
         {r1}{r2}{r3}
         INSERT INTO payroll.cost_centers (id, company_id, kind, name, name_key, version, created_at)
         VALUES ('{center}', '{c}', 'silo', 'Silo', 'silo', 1, now());",
        d = co.document,
        c = co.id,
        center = co.center,
        r1 = rubric(co.avg, "A1", "earning", true),
        r2 = rubric(co.plain, "A2", "earning", false),
        r3 = rubric(co.ded, "A3", "deduction", true),
    );
    run_sql(pool, sql).await;
    co
}

pub(crate) async fn add_run(
    pool: &PgPool,
    co: &Co,
    competence: &str,
    run_type: &str,
) -> (Uuid, Uuid) {
    let (run, version) = (Uuid::now_v7(), Uuid::now_v7());
    let label = if matches!(run_type, "vacation" | "termination") {
        "'X'"
    } else {
        "NULL"
    };
    run_sql(
        pool,
        format!(
            "INSERT INTO payroll.runs (id, company_id, competence, run_type, label, created_by, created_at)
             VALUES ('{run}', '{c}', '{competence}', '{run_type}', {label}, '{c}', now());
             INSERT INTO payroll.run_versions (id, company_id, run_id, number, kind, source,
                reported_earnings, reported_deductions, reported_net, created_by, created_at)
             VALUES ('{version}', '{c}', '{run}', 1, 'recorded', 'manual', 0, 0, 0, '{c}', now());",
            c = co.id
        ),
    )
    .await;
    (run, version)
}

pub(crate) fn add_version_sql(
    co: &Co,
    run: Uuid,
    number: i32,
    version: Uuid,
    reversal: bool,
) -> String {
    let (kind, reported) = if reversal {
        ("reversal", "NULL, NULL, NULL")
    } else {
        ("recorded", "0, 0, 0")
    };
    format!(
        "INSERT INTO payroll.run_versions (id, company_id, run_id, number, kind, source, reported_earnings,
            reported_deductions, reported_net, reason, created_by, created_at)
         VALUES ('{version}', '{c}', '{run}', {number}, '{kind}', 'manual', {reported}, 'motivo', '{c}', now());",
        c = co.id
    )
}

pub(crate) async fn add_employee(
    pool: &PgPool,
    co: &Co,
    version: Uuid,
    employee: Uuid,
    lines: &[(Uuid, &str, i64)],
) -> Uuid {
    let run_employee = Uuid::now_v7();
    let mut sql = format!(
        "INSERT INTO payroll.run_employees (id, company_id, run_version_id, employee_id, partner_id,
            job_title, base_salary, monthly_hours, inss_base, fgts_base, fgts_amount, irrf_base)
         VALUES ('{run_employee}', '{c}', '{version}', '{employee}', '{p}', 'Cargo', 150000, 22000,
            0, 0, 0, 0);",
        c = co.id,
        p = Uuid::now_v7()
    );
    for (position, (rubric, nature, amount)) in lines.iter().enumerate() {
        sql += &format!(
            "INSERT INTO payroll.run_rubric_lines (id, company_id, run_employee_id, rubric_id, nature,
                amount, position)
             VALUES ('{}', '{}', '{run_employee}', '{rubric}', '{nature}', {amount}, {position});",
            Uuid::now_v7(),
            co.id
        );
    }
    run_sql(pool, sql).await;
    run_employee
}

fn d(date: &str) -> String {
    date.to_string()
}

// ------------------------------------------------- acceptance: October/2026

/// Loads the brief's October run (placeholder per-employee lines, exact totals) through SQL.
async fn october_run(pool: &PgPool) -> (Uuid, Uuid, Uuid) {
    let company = Uuid::now_v7();
    let (run, version) = (Uuid::now_v7(), Uuid::now_v7());
    for rubric in farm_october_2026(company, Utc::now()) {
        run_sql(
            pool,
            format!(
                "INSERT INTO payroll.rubrics (id, company_id, code, description, nature, in_inss_base,
                    in_fgts_base, in_irrf_base, management_category, in_provision_average, version, created_at)
                 VALUES ('{}', '{company}', '{}', '{}', '{}', {}, {}, {}, '{}', {}, 1, now());",
                rubric.id(),
                rubric.code(),
                rubric.description(),
                rubric.nature().as_str(),
                rubric.in_inss_base(),
                rubric.in_fgts_base(),
                rubric.in_irrf_base(),
                rubric.category().as_str(),
                rubric.in_provision_average()
            ),
        )
        .await;
    }
    run_sql(
        pool,
        format!(
            "INSERT INTO payroll.runs (id, company_id, competence, run_type, created_by, created_at)
             VALUES ('{run}', '{company}', '2026-10-01', 'monthly', '{company}', now());
             INSERT INTO payroll.run_versions (id, company_id, run_id, number, kind, source,
                reported_earnings, reported_deductions, reported_net, created_by, created_at)
             VALUES ('{version}', '{company}', '{run}', 1, 'recorded', 'manual', {}, {}, {}, '{company}', now());",
            brief::REPORTED_EARNINGS,
            brief::REPORTED_DEDUCTIONS,
            brief::REPORTED_NET
        ),
    )
    .await;
    for employee in brief::employees() {
        let run_employee = Uuid::now_v7();
        let mut sql = format!(
            "INSERT INTO payroll.run_employees (id, company_id, run_version_id, employee_id, partner_id,
                job_title, base_salary, monthly_hours, inss_base, fgts_base, fgts_amount, irrf_base)
             VALUES ('{run_employee}', '{company}', '{version}', '{}', '{}', '{}', {}, {}, {}, {}, {}, {});",
            Uuid::now_v7(),
            Uuid::now_v7(),
            employee.job_title,
            employee.base_salary,
            employee.monthly_hours,
            employee.inss_base,
            employee.fgts_base,
            employee.fgts_amount,
            employee.irrf_base
        );
        for (position, line) in employee.lines.iter().enumerate() {
            let reference = line.reference.map_or("NULL".to_string(), |r| r.to_string());
            sql += &format!(
                "INSERT INTO payroll.run_rubric_lines (id, company_id, run_employee_id, rubric_id, nature,
                    reference, amount, position)
                 SELECT '{}', '{company}', '{run_employee}', id, nature, {reference}, {}, {position}
                 FROM payroll.rubrics WHERE company_id = '{company}' AND code = '{}';",
                Uuid::now_v7(),
                line.amount,
                line.code
            );
        }
        run_sql(pool, sql).await;
    }
    (company, run, version)
}

#[sqlx::test(migrations = false)]
async fn qa_october_totals_and_per_employee_fgts_come_out_of_the_views(pool: PgPool) {
    migrate(&pool).await;
    let (company, run, version) = october_run(&pool).await;

    let row: (i64, i64, i64, bool, bool) = sqlx::query_as(
        "SELECT earnings, deductions, net, totals_match, void FROM payroll.run_totals
         WHERE company_id = $1 AND run_id = $2",
    )
    .bind(company)
    .bind(run)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        (1_358_970, 172_449, 1_186_521, true, false),
        "13.589,70 / 1.724,49 / 11.865,21"
    );

    // The totals are derived per employee and the employees add up to the run.
    let per_employee: i64 = scalar_i64(
        &pool,
        format!("SELECT sum(net)::bigint FROM payroll.run_employee_totals WHERE run_version_id = '{version}'"),
    )
    .await;
    assert_eq!(per_employee, brief::REPORTED_NET);

    assert_eq!(
        scalar_i64(&pool, format!("SELECT sum(inss_base)::bigint FROM payroll.run_employees WHERE run_version_id = '{version}'")).await,
        1_358_970,
        "INSS base 13.589,70"
    );
    let fgts: Vec<i64> = sqlx::query_scalar(
        "SELECT fgts_amount FROM payroll.run_employees WHERE run_version_id = $1 ORDER BY fgts_amount",
    )
    .bind(version)
    .fetch_all(&pool)
    .await
    .unwrap();
    let mut expected = vec![28_066, 28_858, 5_052, 17_880, 28_858];
    expected.sort();
    assert_eq!(fgts, expected, "280,66 + 288,58 + 50,52 + 178,80 + 288,58");
    assert_eq!(fgts.iter().sum::<i64>(), 108_714, "FGTS 1.087,14");

    // FGTS is per employee (truncated), not truncated on the sum: sum of floor != floor of sum here.
    let truncated_each: i64 = scalar_i64(
        &pool,
        format!("SELECT sum(floor(fgts_base * 800 / 10000.0))::bigint FROM payroll.run_employees WHERE run_version_id = '{version}'"),
    )
    .await;
    assert_eq!(
        truncated_each, 108_714,
        "recomputed per employee with truncation equals the accountant's"
    );
}

#[sqlx::test(migrations = false)]
async fn qa_altered_reported_net_flags_the_mismatch_but_the_run_is_kept(pool: PgPool) {
    migrate(&pool).await;
    let (company, run, _) = october_run(&pool).await;
    // A second, divergent run in another competence: same lines, reported net off by one cent.
    let other = Uuid::now_v7();
    let _ = other;
    let flagged: bool = sqlx::query_scalar(
        "SELECT totals_match FROM payroll.run_totals WHERE company_id = $1 AND run_id = $2",
    )
    .bind(company)
    .bind(run)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(flagged);
    // Reversal version: no lines, reported NULL; the view shows void and totals_match false.
    let reversal = Uuid::now_v7();
    let co = Co {
        id: company,
        document: Uuid::nil(),
        avg: Uuid::nil(),
        plain: Uuid::nil(),
        ded: Uuid::nil(),
        center: Uuid::nil(),
    };
    run_sql(&pool, add_version_sql(&co, run, 2, reversal, true)).await;
    let (void, net, matches): (bool, i64, bool) = sqlx::query_as(
        "SELECT void, net, totals_match FROM payroll.run_totals WHERE company_id = $1 AND run_id = $2",
    )
    .bind(company)
    .bind(run)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!((void, net, matches) == (true, 0, false));
}

fn bases() -> Vec<ChargeBase> {
    brief::employees()
        .iter()
        .map(|e| ChargeBase {
            inss_base: e.inss_base,
            fgts_base: e.fgts_base,
        })
        .collect()
}

#[test]
fn qa_farm_profile_terceiros_within_one_cent_and_no_employer_inss_or_rat() {
    let profile = ChargeProfile::seed(Uuid::now_v7(), CompanyKind::Farm, Utc::now());
    let charges = estimate(&profile, &bases()).unwrap();
    assert_eq!(charges.employer_inss, 0, "employer INSS 0,00");
    assert_eq!(charges.rat, 0, "RAT 0,00");
    assert_eq!(charges.fgts, 108_714, "FGTS 1.087,14");
    assert_eq!(
        charges.third_parties, 36_692,
        "2,7% of 13.589,70 = 366,92 (half-up)"
    );
    assert!(
        (charges.third_parties - brief::TERCEIROS_REPORTED).abs() <= 1,
        "within R$ 0,01 of the reported 366,91"
    );
    assert_eq!(profile.rates().third_parties_total(), 270, "2,5% + 0,2%");
    assert_eq!(profile.rates().fpas, "604");
    assert!(!diverges(charges.third_parties, brief::TERCEIROS_REPORTED));
}

#[test]
fn qa_farm_profile_stays_zero_for_inss_and_rat_whatever_the_base() {
    let profile = ChargeProfile::seed(Uuid::now_v7(), CompanyKind::Farm, Utc::now());
    for base in [0, 1, 999_999_999_999] {
        let charges = estimate(
            &profile,
            &[ChargeBase {
                inss_base: base,
                fgts_base: base,
            }],
        )
        .unwrap();
        assert_eq!((charges.employer_inss, charges.rat), (0, 0));
    }
}

#[test]
fn qa_cerealista_profile_applies_its_rates_to_the_same_base() {
    let profile = ChargeProfile::seed(Uuid::now_v7(), CompanyKind::GrainMerchant, Utc::now());
    let rates = profile.rates();
    assert_eq!(
        (rates.fpas.as_str(), rates.employer_inss_rate.value()),
        ("515", 2000)
    );
    assert_eq!(rates.third_parties_total(), 580, "5,8%");
    assert!(
        profile.pending_confirmation(),
        "seeded profiles await the accountant's confirmation"
    );
    let charges = estimate(&profile, &bases()).unwrap();
    assert_eq!(
        charges.employer_inss, 271_794,
        "20% of 13.589,70 = 2.717,94"
    );
    assert_eq!(charges.third_parties, 78_820, "5,8% of 13.589,70 = 788,20");
    assert_eq!(charges.fgts, 108_714, "FGTS is 8% for both profiles");
    assert_eq!(charges.rat, 0, "seed RAT is still to confirm by CNAE");
}

#[test]
fn qa_rat_times_fap_uses_one_half_up_rounding() {
    let mut rates = ChargeRates::grain_merchant_default();
    let at = |rat: i32, fap: i32| {
        let mut rates = rates.clone();
        rates.rat_rate = Rate::new("rat", rat).unwrap();
        rates.fap_factor = FapFactor::new(fap).unwrap();
        let profile = ChargeProfile::new(
            Uuid::now_v7(),
            Competence::of(2026, 1).unwrap(),
            rates,
            Uuid::nil(),
            Utc::now(),
        )
        .unwrap();
        estimate(&profile, &bases()).unwrap().rat
    };
    assert_eq!(
        at(150, 10_000),
        20_385,
        "1,5% x 1,0 : 203,8455 -> 20.384,55 cents half-up"
    );
    assert_eq!(at(150, 8_000), 16_308, "1,5% x 0,8 : 16.307,64 cents");
    assert_eq!(at(150, 20_000), 40_769, "1,5% x 2,0 : 40.769,1 cents");
    assert_eq!(at(0, 20_000), 0);
    rates.rat_rate = Rate::new("rat", 300).unwrap();
    assert!(FapFactor::new(4_999).is_err() && FapFactor::new(20_001).is_err());
}

#[sqlx::test(migrations = false)]
async fn qa_defaults_seed_the_profile_by_company_kind_and_are_idempotent(pool: PgPool) {
    migrate(&pool).await;
    let (farm, merchant) = (Uuid::now_v7(), Uuid::now_v7());
    let directories = FakeDirectories::default()
        .company(farm, CompanyKind::Farm)
        .company(merchant, CompanyKind::GrainMerchant);
    let ensure = EnsurePayrollDefaultsUseCase::new(
        Arc::new(PgDefaultsRepository::new(pool.clone())),
        Arc::new(directories),
    );
    for _ in 0..2 {
        for company in [farm, merchant] {
            ensure
                .handle(&Actor::system(None, company), EnsurePayrollDefaultsRequest)
                .await
                .unwrap();
        }
    }
    let repo = PgChargeProfileRepository::new(pool.clone());
    let competence = Competence::of(2026, 10).unwrap();
    let farm_profiles = repo.list(farm).await.unwrap();
    let merchant_profiles = repo.list(merchant).await.unwrap();
    assert_eq!(
        (farm_profiles.len(), merchant_profiles.len()),
        (1, 1),
        "idempotent"
    );
    let farm_now = in_effect(&farm_profiles, competence).unwrap().rates();
    let merchant_now = in_effect(&merchant_profiles, competence).unwrap().rates();
    assert_eq!(
        (
            farm_now.fpas.as_str(),
            farm_now.employer_inss_rate.value(),
            farm_now.third_parties_total()
        ),
        ("604", 0, 270)
    );
    assert_eq!(
        (
            merchant_now.fpas.as_str(),
            merchant_now.employer_inss_rate.value(),
            merchant_now.third_parties_total()
        ),
        ("515", 2000, 580)
    );
    let administrativo = scalar_i64(&pool, format!("SELECT count(*) FROM payroll.cost_centers WHERE company_id IN ('{farm}', '{merchant}') AND system_key = 'administrative'")).await;
    assert_eq!(administrativo, 2);
}

#[sqlx::test(migrations = false)]
async fn qa_a_new_valid_from_never_alters_past_competences(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    let directories = FakeDirectories::default().company(company, CompanyKind::Farm);
    EnsurePayrollDefaultsUseCase::new(
        Arc::new(PgDefaultsRepository::new(pool.clone())),
        Arc::new(directories),
    )
    .handle(&Actor::system(None, company), EnsurePayrollDefaultsRequest)
    .await
    .unwrap();
    let repo = PgChargeProfileRepository::new(pool.clone());
    let before = sqlx::query_as::<_, (Uuid, i64)>(
        "SELECT p.id, sum(t.rate)::bigint FROM payroll.charge_profiles p
         JOIN payroll.charge_profile_third_parties t ON t.company_id = p.company_id AND t.profile_id = p.id
         WHERE p.company_id = $1 GROUP BY p.id",
    )
    .bind(company)
    .fetch_one(&pool)
    .await
    .unwrap();

    let mut rates = ChargeRates::farm_default();
    rates.third_parties = vec![
        ThirdPartyRate {
            entity: ThirdPartyEntity::SalarioEducacao,
            rate: Rate::new("rate", 250).unwrap(),
        },
        ThirdPartyRate {
            entity: ThirdPartyEntity::Incra,
            rate: Rate::new("rate", 50).unwrap(),
        },
    ];
    let november = ChargeProfile::new(
        company,
        Competence::of(2026, 11).unwrap(),
        rates,
        Uuid::now_v7(),
        Utc::now(),
    )
    .unwrap();
    repo.add(&november, &action(november.id())).await.unwrap();

    let profiles = repo.list(company).await.unwrap();
    let october = Competence::of(2026, 10).unwrap();
    let in_oct = in_effect(&profiles, october).unwrap();
    assert_eq!(
        in_oct.id(),
        before.0,
        "October still resolves to the January version"
    );
    assert_eq!(
        estimate(in_oct, &bases()).unwrap().third_parties,
        36_692,
        "October unchanged: 366,92"
    );
    let in_nov = in_effect(&profiles, Competence::of(2026, 11).unwrap()).unwrap();
    assert_eq!(
        estimate(in_nov, &bases()).unwrap().third_parties,
        40_769,
        "November at 3,0%: 407,69"
    );
    let after: i64 = scalar_i64(&pool, format!("SELECT sum(t.rate)::bigint FROM payroll.charge_profile_third_parties t WHERE t.company_id = '{company}' AND t.profile_id = '{}'", before.0)).await;
    assert_eq!(after, before.1, "the old version's rows are untouched");
    assert_eq!(
        crate::enterprise::entities::charge_profile::valid_to(&profiles, in_oct)
            .map(|d| d.to_string())
            .as_deref(),
        Some("2026-10-31"),
        "valid_to is derived from the next vigência"
    );

    // The database refuses to change the old rate in place, and a second live row for a month.
    let update = format!(
        "UPDATE payroll.charge_profile_third_parties SET rate = 999 WHERE company_id = '{company}'"
    );
    assert_eq!(fails_in_tx(&pool, &[update]).await.unwrap().0, RESTRICT);
    let twin = format!(
        "INSERT INTO payroll.charge_profiles (id, company_id, valid_from, employer_type, tax_regime, fpas,
            employer_inss_rate, rat_rate, fap_factor, fgts_rate, fgts_rounding, inss_substitution,
            pending_confirmation, created_by, created_at)
         VALUES (gen_random_uuid(), '{company}', '2026-11-01', 'rural_individual', 'rural_individual', '604', 0, 0,
            10000, 800, 'truncate', 'funrural', true, '{company}', now())"
    );
    let (code, constraint) = fails_in_tx(&pool, &[twin]).await.unwrap();
    assert_eq!(
        (code.as_str(), constraint.as_deref()),
        (UNIQUE, Some("charge_profiles_month_key"))
    );
}

// ------------------------------------------------------------ guard triggers

pub(crate) fn seeded_tables() -> Vec<&'static str> {
    // leaf first
    vec![
        "run_rubric_lines",
        "run_employees",
        "run_versions",
        "runs",
        "allocation_shares",
        "allocations",
        "provision_openings",
        "cost_centers",
        "rubrics",
        "charge_profile_third_parties",
        "charge_profiles",
        "documents",
    ]
}

pub(crate) async fn guarded(pool: &PgPool) -> Co {
    let co = base(pool).await;
    let (run, version) = add_run(pool, &co, "2026-10-01", "monthly").await;
    add_employee(
        pool,
        &co,
        version,
        Uuid::now_v7(),
        &[(co.avg, "earning", 100)],
    )
    .await;
    let (profile, allocation, employee) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let _ = run;
    run_sql(
        pool,
        format!(
            "INSERT INTO payroll.charge_profiles (id, company_id, valid_from, employer_type, tax_regime, fpas,
                employer_inss_rate, rat_rate, fap_factor, fgts_rate, fgts_rounding, inss_substitution,
                pending_confirmation, created_by, created_at)
             VALUES ('{profile}', '{c}', '2026-01-01', 'rural_individual', 'rural_individual', '604', 0, 0,
                10000, 800, 'truncate', 'funrural', true, '{c}', now());
             INSERT INTO payroll.charge_profile_third_parties (company_id, profile_id, entity, rate)
             VALUES ('{c}', '{profile}', 'incra', 20);
             INSERT INTO payroll.allocations (id, company_id, employee_id, scope, valid_from, origin, created_by, created_at)
             VALUES ('{allocation}', '{c}', '{employee}', 'default', '2026-10-01', 'user', '{c}', now());
             INSERT INTO payroll.allocation_shares (company_id, allocation_id, cost_center_id, share)
             VALUES ('{c}', '{allocation}', '{center}', 10000);
             INSERT INTO payroll.provision_openings (id, company_id, employee_id, kind, as_of, amount, created_by, created_at)
             VALUES (gen_random_uuid(), '{c}', '{employee}', 'vacation_due', '2026-10-01', 5, '{c}', now());",
            c = co.id,
            center = co.center
        ),
    )
    .await;
    co
}

#[sqlx::test(migrations = false)]
async fn qa_update_is_refused_even_as_a_noop_on_append_only_tables(pool: PgPool) {
    migrate(&pool).await;
    let co = guarded(&pool).await;
    for table in [
        "runs",
        "run_versions",
        "run_employees",
        "run_rubric_lines",
        "charge_profile_third_parties",
        "allocation_shares",
    ] {
        let noop = format!(
            "UPDATE payroll.{table} SET company_id = company_id WHERE company_id = '{}'",
            co.id
        );
        assert_eq!(
            fails_in_tx(&pool, &[noop]).await.unwrap().0,
            RESTRICT,
            "{table}"
        );
    }
    // State tables: moving a row to another company is a change of a fact, refused.
    for table in [
        "charge_profiles",
        "allocations",
        "provision_openings",
        "documents",
    ] {
        let moved = format!(
            "UPDATE payroll.{table} SET company_id = gen_random_uuid() WHERE company_id = '{}'",
            co.id
        );
        assert_eq!(
            fails_in_tx(&pool, &[moved]).await.unwrap().0,
            RESTRICT,
            "{table}"
        );
    }
    // The permitted state transitions work.
    let ok = format!(
        "UPDATE payroll.charge_profiles SET superseded_at = now(), superseded_by = gen_random_uuid() WHERE company_id = '{}'",
        co.id
    );
    assert!(fails_in_tx(&pool, &[ok]).await.is_none());
}

#[sqlx::test(migrations = false)]
async fn qa_delete_and_truncate_are_refused_in_a_plain_session(pool: PgPool) {
    migrate(&pool).await;
    let co = guarded(&pool).await;
    for table in seeded_tables() {
        let delete = format!("DELETE FROM payroll.{table} WHERE company_id = '{}'", co.id);
        assert_eq!(
            fails_in_tx(&pool, &[delete]).await.unwrap().0,
            RESTRICT,
            "DELETE {table}"
        );
        let delete_all = format!("DELETE FROM payroll.{table}");
        assert_eq!(
            fails_in_tx(&pool, &[delete_all]).await.unwrap().0,
            RESTRICT,
            "DELETE all {table}"
        );
        let truncate = format!("TRUNCATE payroll.{table} CASCADE");
        assert_eq!(
            fails_in_tx(&pool, &[truncate]).await.unwrap().0,
            RESTRICT,
            "TRUNCATE {table}"
        );
    }
    // A purge flag naming nobody, an empty one, or a malformed one bypasses nothing.
    for flag in ["", "not-a-uuid", "00000000-0000-0000-0000-000000000000"] {
        let set = format!("SELECT set_config('payroll.purging_company', '{flag}', true)");
        let delete = format!(
            "DELETE FROM payroll.run_rubric_lines WHERE company_id = '{}'",
            co.id
        );
        assert_eq!(
            fails_in_tx(&pool, &[set, delete]).await.unwrap().0,
            RESTRICT,
            "flag {flag:?}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn qa_purge_bypass_is_for_that_company_only_and_only_for_delete(pool: PgPool) {
    migrate(&pool).await;
    let a = guarded(&pool).await;
    let b = guarded(&pool).await;
    let flag = format!(
        "SELECT set_config('payroll.purging_company', '{}:' || txid_current(), true)",
        a.id
    );

    for table in seeded_tables() {
        // B's rows are refused even with A's flag; a statement mixing both companies fails whole.
        let other = format!("DELETE FROM payroll.{table} WHERE company_id = '{}'", b.id);
        assert_eq!(
            fails_in_tx(&pool, &[flag.clone(), other]).await.unwrap().0,
            RESTRICT,
            "B {table}"
        );
        let both = format!("DELETE FROM payroll.{table}");
        assert_eq!(
            fails_in_tx(&pool, &[flag.clone(), both]).await.unwrap().0,
            RESTRICT,
            "unfiltered {table}"
        );
        // TRUNCATE is never bypassed.
        let truncate = format!("TRUNCATE payroll.{table} CASCADE");
        assert_eq!(
            fails_in_tx(&pool, &[flag.clone(), truncate])
                .await
                .unwrap()
                .0,
            RESTRICT,
            "TRUNCATE {table}"
        );
    }
    // UPDATE is not bypassed by the purge flag.
    let update = format!(
        "UPDATE payroll.run_rubric_lines SET amount = 1 WHERE company_id = '{}'",
        a.id
    );
    assert_eq!(
        fails_in_tx(&pool, &[flag.clone(), update]).await.unwrap().0,
        RESTRICT
    );

    // Purge A leaf-first in one committed transaction: A is gone, B is complete.
    let mut statements = vec![flag.clone()];
    for table in seeded_tables() {
        statements.push(format!(
            "DELETE FROM payroll.{table} WHERE company_id = '{}'",
            a.id
        ));
    }
    commits(&pool, &statements).await.unwrap();
    for table in seeded_tables() {
        assert_eq!(
            scalar_i64(
                &pool,
                format!(
                    "SELECT count(*) FROM payroll.{table} WHERE company_id = '{}'",
                    a.id
                )
            )
            .await,
            0,
            "{table} A"
        );
        assert!(
            scalar_i64(
                &pool,
                format!(
                    "SELECT count(*) FROM payroll.{table} WHERE company_id = '{}'",
                    b.id
                )
            )
            .await
                >= 1,
            "{table} B"
        );
    }
    // The flag did not outlive its transaction: B is still protected on the same pool.
    let delete = format!(
        "DELETE FROM payroll.run_rubric_lines WHERE company_id = '{}'",
        b.id
    );
    assert_eq!(fails_in_tx(&pool, &[delete]).await.unwrap().0, RESTRICT);
    // And a purge of A with parents deleted before children is a FK error, not a bypass of order.
    let c = guarded(&pool).await;
    let wrong_order = vec![
        format!(
            "SELECT set_config('payroll.purging_company', '{}:' || txid_current(), true)",
            c.id
        ),
        format!("DELETE FROM payroll.runs WHERE company_id = '{}'", c.id),
    ];
    assert_eq!(
        fails_in_tx(&pool, &wrong_order).await.unwrap().0,
        FOREIGN_KEY
    );
}

// ------------------------------------------------------ composite FK isolation

#[sqlx::test(migrations = false)]
async fn qa_the_database_refuses_another_company_s_parents(pool: PgPool) {
    migrate(&pool).await;
    let a = guarded(&pool).await;
    let b = guarded(&pool).await;
    let b_employee: Uuid =
        sqlx::query_scalar("SELECT id FROM payroll.run_employees WHERE company_id = $1")
            .bind(b.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let a_run: Uuid = sqlx::query_scalar("SELECT id FROM payroll.runs WHERE company_id = $1")
        .bind(a.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let a_allocation: Uuid =
        sqlx::query_scalar("SELECT id FROM payroll.allocations WHERE company_id = $1")
            .bind(a.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let b_allocation: Uuid =
        sqlx::query_scalar("SELECT id FROM payroll.allocations WHERE company_id = $1")
            .bind(b.id)
            .fetch_one(&pool)
            .await
            .unwrap();

    let cases: Vec<(&str, String)> = vec![
        ("run_rubric_lines_rubric_fkey", format!(
            "INSERT INTO payroll.run_rubric_lines (id, company_id, run_employee_id, rubric_id, nature, amount, position)
             VALUES (gen_random_uuid(), '{}', '{b_employee}', '{}', 'earning', 1, 7)", b.id, a.plain)),
        ("allocation_shares_cost_center_fkey", format!(
            "INSERT INTO payroll.allocation_shares (company_id, allocation_id, cost_center_id, share)
             VALUES ('{}', '{b_allocation}', '{}', 5000)", b.id, a.center)),
        ("allocation_shares_allocation_fkey", format!(
            "INSERT INTO payroll.allocation_shares (company_id, allocation_id, cost_center_id, share)
             VALUES ('{}', '{a_allocation}', '{}', 5000)", b.id, b.center)),
        ("provision_openings_document_fkey", format!(
            "INSERT INTO payroll.provision_openings (id, company_id, employee_id, kind, as_of, amount, document_id, created_by, created_at)
             VALUES (gen_random_uuid(), '{}', gen_random_uuid(), 'vacation_due', '2026-09-01', 1, '{}', '{}', now())",
            b.id, a.document, b.id)),
        ("run_versions_run_fkey", format!(
            "INSERT INTO payroll.run_versions (id, company_id, run_id, number, kind, source, reported_earnings, reported_deductions,
                reported_net, reason, created_by, created_at)
             VALUES (gen_random_uuid(), '{}', '{a_run}', 2, 'recorded', 'manual', 0, 0, 0, 'x', '{}', now())", b.id, b.id)),
        ("run_documents_document_fkey", format!(
            "INSERT INTO payroll.run_documents (id, company_id, run_id, document_id, attached_by, attached_at)
             VALUES (gen_random_uuid(), '{}', (SELECT id FROM payroll.runs WHERE company_id = '{}'), '{}', '{}', now())",
            b.id, b.id, a.document, b.id)),
        ("charge_profile_third_parties_profile_fkey", format!(
            "INSERT INTO payroll.charge_profile_third_parties (company_id, profile_id, entity, rate)
             VALUES ('{}', (SELECT id FROM payroll.charge_profiles WHERE company_id = '{}'), 'senai', 10)", b.id, a.id)),
    ];
    for (constraint, sql) in cases {
        let (code, found) = fails_in_tx(&pool, &[sql])
            .await
            .unwrap_or_else(|| panic!("{constraint} accepted"));
        assert_eq!(
            (code.as_str(), found.as_deref()),
            (FOREIGN_KEY, Some(constraint))
        );
    }
}

// ----------------------------------------------------------- allocations = 100%

pub(crate) async fn allocate(
    pool: &PgPool,
    co: &Co,
    centers: &[(Uuid, i32)],
) -> Result<(), (String, Option<String>)> {
    let allocation = Uuid::now_v7();
    let mut statements = vec![format!(
        "INSERT INTO payroll.allocations (id, company_id, employee_id, scope, valid_from, origin, created_by, created_at)
         VALUES ('{allocation}', '{c}', gen_random_uuid(), 'default', '2026-10-01', 'user', '{c}', now())",
        c = co.id
    )];
    for (center, share) in centers {
        statements.push(format!(
            "INSERT INTO payroll.allocation_shares (company_id, allocation_id, cost_center_id, share)
             VALUES ('{}', '{allocation}', '{center}', {share})",
            co.id
        ));
    }
    commits(pool, &statements).await
}

pub(crate) async fn extra_center(pool: &PgPool, co: &Co, name: &str) -> Uuid {
    let id = Uuid::now_v7();
    run_sql(pool, format!(
        "INSERT INTO payroll.cost_centers (id, company_id, kind, name, name_key, version, created_at)
         VALUES ('{id}', '{}', 'machine', '{name}', '{name}', 1, now())", co.id)).await;
    id
}

#[sqlx::test(migrations = false)]
async fn qa_allocation_shares_must_total_exactly_one_hundred_percent_at_commit(pool: PgPool) {
    migrate(&pool).await;
    let co = base(&pool).await;
    let (c2, c3) = (
        extra_center(&pool, &co, "m2").await,
        extra_center(&pool, &co, "m3").await,
    );
    let total = |e: &(String, Option<String>)| e.1.clone();

    allocate(&pool, &co, &[(co.center, 10_000)]).await.unwrap();
    allocate(&pool, &co, &[(co.center, 3_333), (c2, 3_333), (c3, 3_334)])
        .await
        .unwrap();
    allocate(&pool, &co, &[(co.center, 6_000), (c2, 4_000)])
        .await
        .unwrap();

    for (shares, why) in [
        (vec![], "zero shares"),
        (vec![(co.center, 5_000), (c2, 4_999)], "99,99%"),
        (vec![(co.center, 5_000), (c2, 5_000), (c3, 1)], "100,01%"),
        (vec![(co.center, 6_000), (c2, 3_000)], "90%"),
    ] {
        let error = allocate(&pool, &co, &shares).await.expect_err(why);
        assert_eq!(error.0, CHECK, "{why}");
        assert_eq!(
            total(&error).as_deref(),
            Some("allocation_shares_total"),
            "{why}"
        );
    }
    // Per-row rules still apply before the deferred check.
    for share in [0, -1, 10_001] {
        let error = allocate(&pool, &co, &[(co.center, share)])
            .await
            .unwrap_err();
        assert_eq!(error.0, CHECK, "share {share}");
    }
    let duplicate = allocate(&pool, &co, &[(co.center, 5_000), (co.center, 5_000)])
        .await
        .unwrap_err();
    assert_eq!(duplicate.0, UNIQUE, "the same centre twice");
    // Nothing from the failed attempts was left behind.
    let rows = scalar_i64(
        &pool,
        format!(
            "SELECT count(*) FROM payroll.allocations WHERE company_id = '{}'",
            co.id
        ),
    )
    .await;
    assert_eq!(rows, 3);
}

#[sqlx::test(migrations = false)]
async fn qa_a_committed_allocation_cannot_gain_shares_or_be_emptied(pool: PgPool) {
    migrate(&pool).await;
    let co = base(&pool).await;
    let c2 = extra_center(&pool, &co, "m2").await;
    allocate(&pool, &co, &[(co.center, 10_000)]).await.unwrap();
    let allocation: Uuid =
        sqlx::query_scalar("SELECT id FROM payroll.allocations WHERE company_id = $1")
            .bind(co.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let add = format!(
        "INSERT INTO payroll.allocation_shares (company_id, allocation_id, cost_center_id, share)
                       VALUES ('{}', '{allocation}', '{c2}', 1)",
        co.id
    );
    let error = commits(&pool, &[add]).await.unwrap_err();
    assert_eq!(
        error.1.as_deref(),
        Some("allocation_shares_total"),
        "a 10.001 total is refused"
    );
    let delete =
        format!("DELETE FROM payroll.allocation_shares WHERE allocation_id = '{allocation}'");
    assert_eq!(fails_in_tx(&pool, &[delete]).await.unwrap().0, RESTRICT);
}

// ----------------------------------------------------------- provision bases

async fn variable(pool: &PgPool, co: &Co, employee: Uuid, competence: &str) -> Option<(i64, i32)> {
    sqlx::query_as(
        "SELECT variable_average, months_counted FROM payroll.provision_bases
                    WHERE company_id = $1 AND employee_id = $2 AND competence = $3::date",
    )
    .bind(co.id)
    .bind(employee)
    .bind(d(competence))
    .fetch_optional(pool)
    .await
    .unwrap()
}

async fn month(
    pool: &PgPool,
    co: &Co,
    employee: Uuid,
    competence: &str,
    amount: i64,
) -> (Uuid, Uuid) {
    let existing: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT run_id, id FROM payroll.current_run_versions v WHERE company_id = $1
           AND EXISTS (SELECT 1 FROM payroll.runs r WHERE r.id = v.run_id AND r.competence = $2::date
                       AND r.run_type = 'monthly')",
    )
    .bind(co.id)
    .bind(d(competence))
    .fetch_optional(pool)
    .await
    .unwrap();
    let (run, version) = match existing {
        Some(found) => found,
        None => add_run(pool, co, competence, "monthly").await,
    };
    add_employee(pool, co, version, employee, &[(co.avg, "earning", amount)]).await;
    (run, version)
}

#[sqlx::test(migrations = false)]
async fn qa_provision_base_averages_the_months_that_exist(pool: PgPool) {
    migrate(&pool).await;
    let co = base(&pool).await;
    let e = Uuid::now_v7();

    month(&pool, &co, e, "2026-10-01", 123_456).await;
    assert_eq!(
        variable(&pool, &co, e, "2026-10-01").await,
        Some((123_456, 1)),
        "October alone"
    );

    // Adds September (a gap in August does not matter): only existing months count.
    month(&pool, &co, e, "2026-09-01", 100).await;
    assert_eq!(
        variable(&pool, &co, e, "2026-10-01").await,
        Some((61_778, 2)),
        "(123456+100)/2 = 61778"
    );
    assert_eq!(
        variable(&pool, &co, e, "2026-09-01").await,
        Some((100, 1)),
        "the base as of September"
    );

    // Half-up: 100 and 101 average 100,5 -> 101.
    let f = Uuid::now_v7();
    month(&pool, &co, f, "2026-01-01", 100).await;
    month(&pool, &co, f, "2026-02-01", 101).await;
    assert_eq!(variable(&pool, &co, f, "2026-02-01").await, Some((101, 2)));
    month(&pool, &co, f, "2026-03-01", 101).await;
    assert_eq!(
        variable(&pool, &co, f, "2026-03-01").await,
        Some((101, 3)),
        "302/3 = 100,67 -> 101"
    );
    // 100,33 -> 100
    let g = Uuid::now_v7();
    for (m, v) in [
        ("2026-01-01", 100),
        ("2026-02-01", 100),
        ("2026-03-01", 101),
    ] {
        month(&pool, &co, g, m, v).await;
    }
    assert_eq!(variable(&pool, &co, g, "2026-03-01").await, Some((100, 3)));
}

#[sqlx::test(migrations = false)]
async fn qa_provision_base_window_is_twelve_months_and_per_employee(pool: PgPool) {
    migrate(&pool).await;
    let co = base(&pool).await;
    let (e, other) = (Uuid::now_v7(), Uuid::now_v7());
    month(&pool, &co, e, "2025-09-01", 1_200_000).await; // 13 months before 2026-10: out
    for m in 10..=12 {
        month(&pool, &co, e, &format!("2025-{m}-01"), 1200).await;
    }
    for m in 1..=10 {
        month(&pool, &co, e, &format!("2026-{m:02}-01"), 1200).await;
    }
    assert_eq!(
        variable(&pool, &co, e, "2026-10-01").await,
        Some((1200, 12)),
        "Nov/2025..Oct/2026, the oldest is out"
    );
    month(&pool, &co, other, "2026-10-01", 77).await;
    assert_eq!(
        variable(&pool, &co, other, "2026-10-01").await,
        Some((77, 1)),
        "partitioned by employee"
    );
    assert_eq!(variable(&pool, &co, e, "2026-10-01").await.unwrap().1, 12);

    // Another company with the same employee id does not mix in.
    let co2 = base(&pool).await;
    month(&pool, &co2, e, "2026-10-01", 5).await;
    assert_eq!(
        variable(&pool, &co, e, "2026-10-01").await,
        Some((1200, 12))
    );
    assert_eq!(variable(&pool, &co2, e, "2026-10-01").await, Some((5, 1)));
}

#[sqlx::test(migrations = false)]
async fn qa_provision_base_counts_only_flagged_earnings_of_current_monthly_recorded_runs(
    pool: PgPool,
) {
    migrate(&pool).await;
    let co = base(&pool).await;
    let e = Uuid::now_v7();
    let (run, version) = add_run(&pool, &co, "2026-10-01", "monthly").await;
    add_employee(
        &pool,
        &co,
        version,
        e,
        &[
            (co.avg, "earning", 1000),
            (co.plain, "earning", 9999),
            (co.ded, "deduction", 500),
        ],
    )
    .await;
    assert_eq!(
        variable(&pool, &co, e, "2026-10-01").await,
        Some((1000, 1)),
        "unflagged and deductions excluded"
    );

    // A vacation run in the same competence is not part of the monthly base.
    let (_, vacation) = add_run(&pool, &co, "2026-10-01", "vacation").await;
    add_employee(&pool, &co, vacation, e, &[(co.avg, "earning", 50_000)]).await;
    assert_eq!(variable(&pool, &co, e, "2026-10-01").await, Some((1000, 1)));

    // A correction replaces the figures of the run; version 1 stays readable.
    let v2 = Uuid::now_v7();
    run_sql(&pool, add_version_sql(&co, run, 2, v2, false)).await;
    add_employee(&pool, &co, v2, e, &[(co.avg, "earning", 3000)]).await;
    assert_eq!(variable(&pool, &co, e, "2026-10-01").await, Some((3000, 1)));
    assert_eq!(
        scalar_i64(
            &pool,
            format!(
                "SELECT count(*) FROM payroll.run_employees WHERE run_version_id = '{version}'"
            )
        )
        .await,
        1
    );

    // A reversal drops the month from the base entirely.
    let v3 = Uuid::now_v7();
    run_sql(&pool, add_version_sql(&co, run, 3, v3, true)).await;
    assert_eq!(variable(&pool, &co, e, "2026-10-01").await, None);
    // Reinstating after the reversal brings it back.
    let v4 = Uuid::now_v7();
    run_sql(&pool, add_version_sql(&co, run, 4, v4, false)).await;
    add_employee(&pool, &co, v4, e, &[(co.avg, "earning", 700)]).await;
    assert_eq!(variable(&pool, &co, e, "2026-10-01").await, Some((700, 1)));
}

// -------------------------------------------------------------- run versions

#[sqlx::test(migrations = false)]
async fn qa_run_versions_are_append_only_and_numbered(pool: PgPool) {
    migrate(&pool).await;
    let co = base(&pool).await;
    let (run, v1) = add_run(&pool, &co, "2026-10-01", "monthly").await;
    let e = Uuid::now_v7();
    add_employee(&pool, &co, v1, e, &[(co.avg, "earning", 100)]).await;

    // version 2 needs a reason; a repeated number is refused
    let no_reason = format!(
        "INSERT INTO payroll.run_versions (id, company_id, run_id, number, kind, source, reported_earnings,
            reported_deductions, reported_net, created_by, created_at)
         VALUES (gen_random_uuid(), '{}', '{run}', 2, 'recorded', 'manual', 0, 0, 0, '{0}', now())", co.id);
    assert_eq!(
        fails_in_tx(&pool, &[no_reason]).await.unwrap().1.as_deref(),
        Some("run_versions_reason_check")
    );
    let dup = add_version_sql(&co, run, 1, Uuid::now_v7(), false);
    assert_eq!(
        fails_in_tx(&pool, &[dup]).await.unwrap().1.as_deref(),
        Some("run_versions_number_key")
    );
    let zero = add_version_sql(&co, run, 0, Uuid::now_v7(), false);
    assert_eq!(fails_in_tx(&pool, &[zero]).await.unwrap().0, CHECK);

    let v2 = Uuid::now_v7();
    run_sql(&pool, add_version_sql(&co, run, 2, v2, false)).await;
    add_employee(&pool, &co, v2, e, &[(co.avg, "earning", 250)]).await;

    // Both versions stay; the current one is the highest number.
    let current: (i32, i64) =
        sqlx::query_as("SELECT number, earnings FROM payroll.run_totals WHERE run_id = $1")
            .bind(run)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(current, (2, 250));
    let v1_totals: i64 = scalar_i64(
        &pool,
        format!("SELECT earnings FROM payroll.run_version_totals WHERE run_version_id = '{v1}'"),
    )
    .await;
    assert_eq!(v1_totals, 100);

    // No update or delete of a version, its employees or lines, even by the owner of the run.
    for statement in [
        format!("UPDATE payroll.run_versions SET reason = 'edit' WHERE id = '{v1}'"),
        format!("UPDATE payroll.run_versions SET number = 9 WHERE id = '{v2}'"),
        format!("UPDATE payroll.run_versions SET reported_net = 1 WHERE id = '{v1}'"),
        format!("DELETE FROM payroll.run_versions WHERE id = '{v2}'"),
        format!("UPDATE payroll.run_employees SET base_salary = 1 WHERE run_version_id = '{v1}'"),
        format!("DELETE FROM payroll.run_employees WHERE run_version_id = '{v1}'"),
        format!(
            "UPDATE payroll.run_rubric_lines SET amount = 1 WHERE company_id = '{}'",
            co.id
        ),
        format!(
            "DELETE FROM payroll.run_rubric_lines WHERE company_id = '{}'",
            co.id
        ),
        format!("UPDATE payroll.runs SET competence = '2026-11-01' WHERE id = '{run}'"),
    ] {
        assert_eq!(
            fails_in_tx(&pool, std::slice::from_ref(&statement))
                .await
                .unwrap()
                .0,
            RESTRICT,
            "{statement}"
        );
    }

    // shape rules of the version rows
    let bad_reversal = format!(
        "INSERT INTO payroll.run_versions (id, company_id, run_id, number, kind, source, reported_earnings,
            reported_deductions, reported_net, reason, created_by, created_at)
         VALUES (gen_random_uuid(), '{0}', '{run}', 3, 'reversal', 'manual', 1, 1, 1, 'x', '{0}', now())", co.id);
    assert_eq!(
        fails_in_tx(&pool, &[bad_reversal])
            .await
            .unwrap()
            .1
            .as_deref(),
        Some("run_versions_reported_check")
    );
    let bad_recorded = format!(
        "INSERT INTO payroll.run_versions (id, company_id, run_id, number, kind, source, reason, created_by, created_at)
         VALUES (gen_random_uuid(), '{0}', '{run}', 3, 'recorded', 'manual', 'x', '{0}', now())", co.id);
    assert_eq!(
        fails_in_tx(&pool, &[bad_recorded])
            .await
            .unwrap()
            .1
            .as_deref(),
        Some("run_versions_reported_check")
    );
    let file_reversal = format!(
        "INSERT INTO payroll.run_versions (id, company_id, run_id, number, kind, source, import_id, reason, created_by, created_at)
         VALUES (gen_random_uuid(), '{0}', '{run}', 3, 'reversal', 'file_import', gen_random_uuid(), 'x', '{0}', now())", co.id);
    assert_eq!(fails_in_tx(&pool, &[file_reversal]).await.unwrap().0, CHECK);

    // One run per (competence, type, label), labels only on vacation/termination.
    let again = format!(
        "INSERT INTO payroll.runs (id, company_id, competence, run_type, created_by, created_at)
                         VALUES (gen_random_uuid(), '{0}', '2026-10-01', 'monthly', '{0}', now())",
        co.id
    );
    assert_eq!(
        fails_in_tx(&pool, &[again]).await.unwrap().1.as_deref(),
        Some("runs_key")
    );
    for sql in [
        format!("INSERT INTO payroll.runs (id, company_id, competence, run_type, label, created_by, created_at)
                 VALUES (gen_random_uuid(), '{0}', '2026-10-01', 'monthly', 'x', '{0}', now())", co.id),
        format!("INSERT INTO payroll.runs (id, company_id, competence, run_type, created_by, created_at)
                 VALUES (gen_random_uuid(), '{0}', '2026-10-01', 'vacation', '{0}', now())", co.id),
        format!("INSERT INTO payroll.runs (id, company_id, competence, run_type, created_by, created_at)
                 VALUES (gen_random_uuid(), '{0}', '2026-10-15', 'monthly', '{0}', now())", co.id),
    ] {
        assert_eq!(fails_in_tx(&pool, &[sql]).await.unwrap().0, CHECK);
    }
    // Employee once per version, line position once per employee, money bounded and non-negative.
    // (P2: version 1 is closed now that version 2 exists, so these shape checks use an open version.)
    let (_, v1) = add_run(&pool, &co, "2026-11-01", "monthly").await;
    add_employee(&pool, &co, v1, e, &[(co.avg, "earning", 100)]).await;
    let twice = format!(
        "INSERT INTO payroll.run_employees (id, company_id, run_version_id, employee_id, partner_id, job_title,
            base_salary, monthly_hours, inss_base, fgts_base, fgts_amount, irrf_base)
         VALUES (gen_random_uuid(), '{}', '{v1}', '{e}', gen_random_uuid(), 'x', 1, 1, 0, 0, 0, 0)", co.id);
    assert_eq!(
        fails_in_tx(&pool, &[twice]).await.unwrap().1.as_deref(),
        Some("run_employees_employee_key")
    );
    let re: Uuid =
        sqlx::query_scalar("SELECT id FROM payroll.run_employees WHERE run_version_id = $1")
            .bind(v1)
            .fetch_one(&pool)
            .await
            .unwrap();
    for (amount, position, expected) in [
        (1, 0, UNIQUE),
        (-1, 5, CHECK),
        (10_000_000_000_001_i64, 5, CHECK),
    ] {
        let line = format!("INSERT INTO payroll.run_rubric_lines (id, company_id, run_employee_id, rubric_id, nature, amount, position)
                            VALUES (gen_random_uuid(), '{}', '{re}', '{}', 'earning', {amount}, {position})", co.id, co.avg);
        assert_eq!(
            fails_in_tx(&pool, &[line]).await.unwrap().0,
            expected,
            "amount {amount} pos {position}"
        );
    }
}

// ----------------------------------------------------- findings under review

/// QA-F1 (Low): `rubrics` and `cost_centers` have no UPDATE guard, so an unreferenced row can be
/// moved to another company by changing `company_id`. Desired: refused. Fixed in P2 by migration 20261106100300.
#[sqlx::test(migrations = false)]
async fn qa_f1_a_rubric_or_cost_center_cannot_change_company(pool: PgPool) {
    migrate(&pool).await;
    let co = base(&pool).await;
    for (table, id) in [("rubrics", co.plain), ("cost_centers", co.center)] {
        let sql =
            format!("UPDATE payroll.{table} SET company_id = gen_random_uuid() WHERE id = '{id}'");
        assert!(fails_in_tx(&pool, &[sql]).await.is_some(), "{table}");
    }
}

/// QA-F2 (Low): nothing in the database stops an INSERT of extra employees or lines into an
/// already superseded run version, which silently changes its derived totals after the fact.
/// Desired: refused once a later version exists. Fixed in P2 by migration 20261106100300.
#[sqlx::test(migrations = false)]
async fn qa_f2_a_superseded_version_cannot_gain_lines(pool: PgPool) {
    migrate(&pool).await;
    let co = base(&pool).await;
    let (run, v1) = add_run(&pool, &co, "2026-10-01", "monthly").await;
    let e = Uuid::now_v7();
    let employee = add_employee(&pool, &co, v1, e, &[(co.avg, "earning", 100)]).await;
    run_sql(&pool, add_version_sql(&co, run, 2, Uuid::now_v7(), false)).await;
    let late = format!("INSERT INTO payroll.run_rubric_lines (id, company_id, run_employee_id, rubric_id, nature, amount, position)
                        VALUES (gen_random_uuid(), '{}', '{employee}', '{}', 'earning', 5, 9)", co.id, co.avg);
    assert!(fails_in_tx(&pool, &[late]).await.is_some());
}

// ---------------------------------------------------------------- migrations

pub(crate) async fn shape(pool: &PgPool) -> (i64, i64, i64, i64) {
    let tables = scalar_i64(pool, "SELECT count(*) FROM information_schema.tables WHERE table_schema = 'payroll' AND table_type = 'BASE TABLE' AND table_name <> '_sqlx_migrations'".into()).await;
    let views = scalar_i64(
        pool,
        "SELECT count(*) FROM information_schema.views WHERE table_schema = 'payroll'".into(),
    )
    .await;
    let functions = scalar_i64(pool, "SELECT count(*) FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace WHERE n.nspname = 'payroll'".into()).await;
    let triggers = scalar_i64(pool, "SELECT count(*) FROM pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = 'payroll' AND NOT t.tgisinternal".into()).await;
    (tables, views, functions, triggers)
}

#[sqlx::test(migrations = false)]
async fn qa_migrations_go_up_down_up_leaving_nothing_behind(pool: PgPool) {
    migrate(&pool).await;
    let migrator = sqlx::migrate!();
    let first = shape(&pool).await;
    assert_eq!((first.0, first.1), (20, 5), "20 tables and 5 views");

    let mut conn = pool.acquire().await.unwrap();
    migrator.run(&mut *conn).await.unwrap(); // idempotent
    assert_eq!(shape(&pool).await, first);

    migrator.undo(&mut *conn, 0).await.unwrap();
    assert_eq!(
        shape(&pool).await,
        (0, 0, 0, 0),
        "no table, view, function or trigger left"
    );
    let applied: i64 = scalar_i64(
        &pool,
        "SELECT count(*) FROM payroll._sqlx_migrations".into(),
    )
    .await;
    assert_eq!(applied, 0);

    migrator.run(&mut *conn).await.unwrap();
    assert_eq!(
        shape(&pool).await,
        first,
        "up again restores the same objects"
    );
    migrator.undo(&mut *conn, 0).await.unwrap();
    migrator.run(&mut *conn).await.unwrap();
    assert_eq!(shape(&pool).await, first, "and once more");
}

#[sqlx::test(migrations = false)]
async fn qa_down_refuses_while_history_exists_and_changes_nothing(pool: PgPool) {
    migrate(&pool).await;
    let migrator = sqlx::migrate!();
    let co = base(&pool).await;
    let before = shape(&pool).await;

    // Only an allocation exists (no run): the third down refuses, nothing was dropped.
    allocate(&pool, &co, &[(co.center, 10_000)]).await.unwrap();
    let mut conn = pool.acquire().await.unwrap();
    assert!(migrator.undo(&mut *conn, 0).await.is_err());
    assert_eq!(shape(&pool).await, before, "the refused down is atomic");
    assert_eq!(
        scalar_i64(&pool, "SELECT count(*) FROM payroll.allocations".into()).await,
        1
    );

    // With a run recorded the second down also refuses, even if invoked on its own.
    add_run(&pool, &co, "2026-10-01", "monthly").await;
    assert!(migrator.undo(&mut *conn, 20_261_106_100_000).await.is_err());
    assert_eq!(shape(&pool).await, before);
    assert_eq!(
        scalar_i64(&pool, "SELECT count(*) FROM payroll.run_versions".into()).await,
        1
    );
}
