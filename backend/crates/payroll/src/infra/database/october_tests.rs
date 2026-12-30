use std::sync::Arc;

use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, PageRequest};
use sqlx::PgPool;
use uuid::Uuid;

use super::charge_profile_repository::PgChargeProfileRepository;
use super::defaults_repository::PgDefaultsRepository;
use super::rubric_repository::PgRubricRepository;
use super::run_repository::PgRunRepository;
use super::testing::{actions, migrate};
use crate::application::ports::fakes::FakeDirectories;
use crate::application::repositories::traits::charge_profile_repository::ChargeProfileRepository;
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::repositories::traits::run_repository::{RunFilter, RunRepository};
use crate::application::usecases::charge_profile::ChargeRatesInput;
use crate::application::usecases::charge_profile::create::{
    CreateChargeProfileRequest, CreateChargeProfileUseCase,
};
use crate::application::usecases::charge_profile::supersede::{
    SupersedeChargeProfileRequest, SupersedeChargeProfileUseCase,
};
use crate::application::usecases::defaults::ensure::{
    EnsurePayrollDefaultsRequest, EnsurePayrollDefaultsUseCase,
};
use crate::application::usecases::fixtures::folha;
use crate::application::usecases::fixtures::october::inputs_with;
use crate::application::usecases::run::correct::{CorrectRunRequest, CorrectRunUseCase};
use crate::application::usecases::run::record::{RecordRunRequest, RecordRunUseCase};
use crate::application::usecases::run::reverse::{ReverseRunRequest, ReverseRunUseCase};
use crate::application::usecases::run::{ReportedTotalsInput, RunEmployeeInput};
use crate::enterprise::entities::charge_profile::{ChargeProfile, in_effect};
use crate::enterprise::entities::rubric::{Rubric, farm_october_2026};
use crate::enterprise::services::charges::{ChargeBase, diverges, estimate};
use crate::enterprise::value_objects::competence::Competence;
use crate::farm_2026_10::{
    COMPETENCE, FGTS_PER_EMPLOYEE, FGTS_TOTAL, INSS_BASE_TOTAL, REPORTED_DEDUCTIONS,
    REPORTED_EARNINGS, REPORTED_NET, TERCEIROS_ESTIMATED, TERCEIROS_REPORTED,
};

struct Farm {
    pool: PgPool,
    company: Uuid,
    actor: Actor,
    directories: FakeDirectories,
    rubrics: Vec<Rubric>,
    inputs: Vec<RunEmployeeInput>,
}

impl Farm {
    async fn new(pool: PgPool, kind: CompanyKind) -> Self {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let mut directories = FakeDirectories::default().company(company, kind);
        EnsurePayrollDefaultsUseCase::new(
            Arc::new(PgDefaultsRepository::new(pool.clone())),
            Arc::new(directories.clone()),
        )
        .handle(&Actor::system(None, company), EnsurePayrollDefaultsRequest)
        .await
        .unwrap();
        let catalog = PgRubricRepository::new(pool.clone());
        if kind == CompanyKind::GrainMerchant {
            for rubric in farm_october_2026(company, shared_kernel::now()) {
                catalog
                    .register(&rubric, &super::testing::action(rubric.id()))
                    .await
                    .unwrap();
            }
        }
        let rubrics: Vec<Rubric> = catalog
            .list(company)
            .await
            .unwrap()
            .into_iter()
            .map(|usage| usage.rubric)
            .collect();
        let (inputs, partners) = inputs_with(&rubrics);
        for (input, partner) in inputs.iter().zip(partners) {
            directories = directories.employee(company, input.employee_id, partner);
        }
        Self {
            pool,
            company,
            actor: folha(company),
            directories,
            rubrics,
            inputs,
        }
    }

    fn record_usecase(&self) -> RecordRunUseCase {
        RecordRunUseCase::new(
            Arc::new(PgRunRepository::with_open_months(self.pool.clone())),
            Arc::new(PgRubricRepository::new(self.pool.clone())),
            Arc::new(self.directories.clone()),
        )
    }

    async fn record(&self, competence: &str, inputs: Vec<RunEmployeeInput>, net: i64) -> Uuid {
        self.record_usecase()
            .handle(
                &self.actor,
                RecordRunRequest {
                    competence: competence.parse().unwrap(),
                    run_type: "monthly".to_string(),
                    label: None,
                    reported: ReportedTotalsInput {
                        earnings: REPORTED_EARNINGS,
                        deductions: REPORTED_DEDUCTIONS,
                        net,
                    },
                    employees: inputs,
                },
            )
            .await
            .unwrap()
            .data
            .run
            .id()
    }

    async fn reverse(&self, run_id: Uuid) {
        ReverseRunUseCase::new(Arc::new(PgRunRepository::with_open_months(
            self.pool.clone(),
        )))
        .handle(
            &self.actor,
            ReverseRunRequest {
                run_id,
                base_number: 1,
                reason: "Lançada em dobro".to_string(),
            },
        )
        .await
        .unwrap();
    }

    async fn profiles(&self) -> Vec<ChargeProfile> {
        PgChargeProfileRepository::new(self.pool.clone())
            .list(self.company)
            .await
            .unwrap()
    }

    fn bases(&self) -> Vec<ChargeBase> {
        self.inputs
            .iter()
            .map(|input| ChargeBase {
                inss_base: input.inss_base,
                fgts_base: input.fgts_base,
            })
            .collect()
    }
}

fn october() -> Competence {
    Competence::of(COMPETENCE.0, COMPETENCE.1).unwrap()
}

#[derive(sqlx::FromRow, Debug, PartialEq, Eq)]
struct RunTotalsRow {
    number: i32,
    void: bool,
    earnings: i64,
    deductions: i64,
    net: i64,
    totals_match: bool,
}

async fn run_totals(pool: &PgPool, company: Uuid, run_id: Uuid) -> RunTotalsRow {
    sqlx::query_as(
        "SELECT number, void, earnings, deductions, net, totals_match FROM payroll.run_totals
         WHERE company_id = $1 AND run_id = $2",
    )
    .bind(company)
    .bind(run_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_october_run_derives_the_accountant_s_totals_and_bases(pool: PgPool) {
    let farm = Farm::new(pool, CompanyKind::Farm).await;

    let run_id = farm
        .record("2026-10-01", farm.inputs.clone(), REPORTED_NET)
        .await;

    assert_eq!(
        run_totals(&farm.pool, farm.company, run_id).await,
        RunTotalsRow {
            number: 1,
            void: false,
            earnings: 1_514_970,
            deductions: 195_249,
            net: 1_319_721,
            totals_match: true
        }
    );
    let (inss, fgts_amount): (i64, i64) = sqlx::query_as(
        "SELECT sum(inss_base)::bigint, sum(fgts_amount)::bigint FROM payroll.run_employees
         WHERE company_id = $1",
    )
    .bind(farm.company)
    .fetch_one(&farm.pool)
    .await
    .unwrap();
    assert_eq!(inss, INSS_BASE_TOTAL);
    assert_eq!(fgts_amount, FGTS_TOTAL);
    assert_eq!(FGTS_PER_EMPLOYEE.iter().sum::<i64>(), FGTS_TOTAL);
    let per_employee: Vec<i64> = sqlx::query_scalar(
        "SELECT t.net FROM payroll.run_employee_totals t
         JOIN payroll.run_employees e ON e.company_id = t.company_id AND e.id = t.run_employee_id
         WHERE t.company_id = $1 ORDER BY e.fgts_amount, e.base_salary",
    )
    .bind(farm.company)
    .fetch_all(&farm.pool)
    .await
    .unwrap();
    assert_eq!(per_employee.iter().sum::<i64>(), REPORTED_NET);
    assert_eq!(actions(&farm.pool, "payroll.run.record").await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn an_altered_reported_net_shows_in_the_view_and_the_run_is_still_saved(pool: PgPool) {
    let farm = Farm::new(pool, CompanyKind::Farm).await;

    let run_id = farm
        .record("2026-10-01", farm.inputs.clone(), REPORTED_NET - 1)
        .await;

    let totals = run_totals(&farm.pool, farm.company, run_id).await;
    assert!(!totals.totals_match);
    assert_eq!(totals.net, REPORTED_NET);
}

#[sqlx::test(migrations = false)]
async fn the_farm_profile_estimates_terceiros_within_the_tolerance_and_no_inss_or_rat(
    pool: PgPool,
) {
    let farm = Farm::new(pool, CompanyKind::Farm).await;
    let profiles = farm.profiles().await;
    let profile = in_effect(&profiles, october()).unwrap();

    let charges = estimate(profile, &farm.bases()).unwrap();

    assert_eq!(charges.third_parties, TERCEIROS_ESTIMATED);
    assert!(!diverges(charges.third_parties, TERCEIROS_REPORTED));
    assert_eq!(charges.employer_inss, 0);
    assert_eq!(charges.rat, 0);
    assert_eq!(charges.fgts, FGTS_TOTAL);
    assert!((0..=100).contains(&(FGTS_TOTAL - charges.fgts).abs()));
    assert!(diverges(charges.fgts, 122_000));
    assert_eq!(122_000 - charges.fgts, 806);
}

#[sqlx::test(migrations = false)]
async fn the_grain_merchant_profile_on_the_same_base(pool: PgPool) {
    let merchant = Farm::new(pool, CompanyKind::GrainMerchant).await;
    let profiles = merchant.profiles().await;
    let profile = in_effect(&profiles, october()).unwrap();

    let charges = estimate(profile, &merchant.bases()).unwrap();

    assert_eq!(charges.employer_inss, 302_994);
    assert_eq!(charges.third_parties, 87_868);
    assert_eq!(charges.rat, 0);
    assert_eq!(charges.fgts, FGTS_TOTAL);
}

#[sqlx::test(migrations = false)]
async fn a_new_rate_from_november_never_changes_october(pool: PgPool) {
    let farm = Farm::new(pool, CompanyKind::Farm).await;
    let repository = Arc::new(PgChargeProfileRepository::new(farm.pool.clone()));
    let mut raised = ChargeRatesInput::farm();
    raised.third_parties = vec![("salario_educacao".to_string(), 300)];
    CreateChargeProfileUseCase::new(repository.clone())
        .handle(
            &farm.actor,
            CreateChargeProfileRequest {
                valid_from: "2026-11-01".parse().unwrap(),
                rates: raised,
            },
        )
        .await
        .unwrap();
    let november = Competence::of(2026, 11).unwrap();

    let profiles = farm.profiles().await;
    let october_charges =
        estimate(in_effect(&profiles, october()).unwrap(), &farm.bases()).unwrap();
    let november_charges =
        estimate(in_effect(&profiles, november).unwrap(), &farm.bases()).unwrap();

    assert_eq!(october_charges.third_parties, TERCEIROS_ESTIMATED);
    assert_eq!(november_charges.third_parties, 45_449);

    let january = in_effect(&profiles, october()).unwrap().clone();
    let mut corrected = ChargeRatesInput::farm();
    corrected.fgts_rounding = "half_up".to_string();
    SupersedeChargeProfileUseCase::new(repository)
        .handle(
            &farm.actor,
            SupersedeChargeProfileRequest {
                id: january.id(),
                rates: corrected,
            },
        )
        .await
        .unwrap();

    let profiles = farm.profiles().await;
    assert_eq!(profiles.len(), 3);
    assert!(
        profiles
            .iter()
            .any(|profile| profile.id() == january.id() && !profile.is_live())
    );
    let corrected = estimate(in_effect(&profiles, october()).unwrap(), &farm.bases()).unwrap();
    assert_eq!(corrected.fgts, 121_198);
    assert_eq!(corrected.third_parties, TERCEIROS_ESTIMATED);
    assert_eq!(
        estimate(in_effect(&profiles, november).unwrap(), &farm.bases())
            .unwrap()
            .third_parties,
        45_449
    );
}

#[derive(sqlx::FromRow, Debug, PartialEq, Eq)]
struct BaseRow {
    base_salary: i64,
    variable_average: i64,
    months_counted: i32,
}

async fn provision_bases(pool: &PgPool, company: Uuid, competence: &str) -> Vec<BaseRow> {
    sqlx::query_as(
        "SELECT base_salary, variable_average, months_counted FROM payroll.provision_bases
         WHERE company_id = $1 AND competence = $2::date ORDER BY base_salary, variable_average",
    )
    .bind(company)
    .bind(competence)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn base(base_salary: i64, variable_average: i64, months_counted: i32) -> BaseRow {
    BaseRow {
        base_salary,
        variable_average,
        months_counted,
    }
}

#[sqlx::test(migrations = false)]
async fn october_alone_averages_october_s_variable_pay(pool: PgPool) {
    let farm = Farm::new(pool, CompanyKind::Farm).await;
    farm.record("2026-10-01", farm.inputs.clone(), REPORTED_NET)
        .await;

    assert_eq!(
        provision_bases(&farm.pool, farm.company, "2026-10-01").await,
        [
            base(163_000, 13_395, 1),
            base(190_000, 0, 1),
            base(290_000, 80_832, 1),
            base(290_000, 100_737, 1),
            base(440_730, 0, 1),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn the_average_spans_the_recorded_months_and_ignores_void_runs(pool: PgPool) {
    let farm = Farm::new(pool, CompanyKind::Farm).await;
    let overtime = farm
        .rubrics
        .iter()
        .find(|rubric| rubric.code() == "150")
        .unwrap()
        .id();
    let only_first = |amount: i64| -> Vec<RunEmployeeInput> {
        let mut first = farm.inputs[0].clone();
        first.lines.retain(|line| line.rubric_id == overtime);
        first.lines[0].amount = amount;
        first.inss_base = amount;
        vec![first]
    };
    farm.record("2026-09-01", only_first(1), REPORTED_NET).await;
    farm.record("2026-10-01", only_first(2), REPORTED_NET).await;

    assert_eq!(
        provision_bases(&farm.pool, farm.company, "2026-10-01").await,
        [base(290_000, 2, 2)]
    );

    let november = farm.record("2026-11-01", only_first(2), REPORTED_NET).await;
    farm.reverse(november).await;
    assert_eq!(
        provision_bases(&farm.pool, farm.company, "2026-11-01").await,
        []
    );
    assert!(run_totals(&farm.pool, farm.company, november).await.void);
}

#[sqlx::test(migrations = false)]
async fn the_monthly_history_leaves_out_the_months_of_void_runs(pool: PgPool) {
    let farm = Farm::new(pool, CompanyKind::Farm).await;
    let september = farm
        .record("2026-09-01", farm.inputs.clone(), REPORTED_NET)
        .await;
    farm.record("2026-10-01", farm.inputs.clone(), REPORTED_NET)
        .await;
    farm.reverse(september).await;

    let history = PgRunRepository::with_open_months(farm.pool.clone())
        .monthly_history(farm.company)
        .await
        .unwrap();

    assert_eq!(history.first_run, Competence::of(2026, 9).ok());
    assert_eq!(history.recorded_monthly, [october()].into());
}

#[sqlx::test(migrations = false)]
async fn the_list_gives_each_run_its_own_totals_page_by_page(pool: PgPool) {
    let farm = Farm::new(pool, CompanyKind::Farm).await;
    let mut newest_first = Vec::new();
    for (competence, employees) in [("2026-08-01", 1), ("2026-09-01", 3), ("2026-10-01", 5)] {
        let inputs = farm.inputs[..employees].to_vec();
        newest_first.insert(0, farm.record(competence, inputs, REPORTED_NET).await);
    }
    farm.reverse(newest_first[1]).await;
    let repository = PgRunRepository::with_open_months(farm.pool.clone());
    let filter = RunFilter {
        from: None,
        to: None,
        run_type: None,
    };

    let mut listed = Vec::new();
    for page in 1..=3 {
        let page = PageRequest::new(Some(page), Some(2)).unwrap();
        let found = repository.list(farm.company, &filter, &page).await.unwrap();
        assert_eq!(found.total, 3);
        listed.extend(found.items);
    }

    assert_eq!(
        listed.iter().map(|run| run.run.id()).collect::<Vec<_>>(),
        newest_first
    );
    assert_eq!(
        listed
            .iter()
            .map(|run| (run.current_number, run.void, run.employees))
            .collect::<Vec<_>>(),
        [(1, false, 5), (2, true, 0), (1, false, 1)]
    );
    for run in &listed {
        let totals = run_totals(&farm.pool, farm.company, run.run.id()).await;
        assert_eq!(
            (run.totals.earnings, run.totals.deductions, run.totals.net),
            (totals.earnings, totals.deductions, totals.net)
        );
        assert_eq!(run.reported.is_none(), run.void);
    }
}

#[sqlx::test(migrations = false)]
async fn a_correction_changes_the_derived_totals_and_keeps_both_versions(pool: PgPool) {
    let farm = Farm::new(pool, CompanyKind::Farm).await;
    let run_id = farm
        .record("2026-10-01", farm.inputs.clone(), REPORTED_NET)
        .await;
    let mut corrected = farm.inputs.clone();
    corrected[0].lines[1].amount += 5_000;

    CorrectRunUseCase::new(
        Arc::new(PgRunRepository::with_open_months(farm.pool.clone())),
        Arc::new(PgRubricRepository::new(farm.pool.clone())),
        Arc::new(farm.directories.clone()),
    )
    .handle(
        &farm.actor,
        CorrectRunRequest {
            run_id,
            base_number: 1,
            reason: "Horas extras a mais".to_string(),
            reported: ReportedTotalsInput {
                earnings: REPORTED_EARNINGS + 5_000,
                deductions: REPORTED_DEDUCTIONS,
                net: REPORTED_NET + 5_000,
            },
            employees: corrected,
        },
    )
    .await
    .unwrap();

    let totals = run_totals(&farm.pool, farm.company, run_id).await;
    assert_eq!(totals.number, 2);
    assert_eq!(totals.earnings, REPORTED_EARNINGS + 5_000);
    assert!(totals.totals_match);
    let versions = PgRunRepository::with_open_months(farm.pool.clone())
        .versions(farm.company, run_id)
        .await
        .unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0].totals().earnings, REPORTED_EARNINGS);
    assert_eq!(versions[0].employees().len(), 5);
    assert_eq!(
        provision_bases(&farm.pool, farm.company, "2026-10-01").await[2],
        base(290_000, 85_832, 1)
    );
}

#[sqlx::test(migrations = false)]
async fn the_repository_round_trips_a_version_and_its_lines(pool: PgPool) {
    let farm = Farm::new(pool, CompanyKind::Farm).await;
    let response = farm
        .record_usecase()
        .handle(
            &farm.actor,
            RecordRunRequest {
                competence: "2026-10-01".parse().unwrap(),
                run_type: "monthly".to_string(),
                label: None,
                reported: ReportedTotalsInput {
                    earnings: REPORTED_EARNINGS,
                    deductions: REPORTED_DEDUCTIONS,
                    net: REPORTED_NET,
                },
                employees: farm.inputs.clone(),
            },
        )
        .await
        .unwrap();
    let repository = PgRunRepository::with_open_months(farm.pool.clone());

    let mut stored = repository
        .versions(farm.company, response.data.run.id())
        .await
        .unwrap();
    let mut expected = response.data.version.clone();

    let sort = |version: &crate::enterprise::entities::run::RunVersion| {
        let mut ids: Vec<Uuid> = version.employees().iter().map(|e| e.id()).collect();
        ids.sort();
        ids
    };
    assert_eq!(stored.len(), 1);
    let stored = stored.remove(0);
    assert_eq!(sort(&stored), sort(&expected));
    assert_eq!(stored.totals(), expected.totals());
    for employee in expected.employees() {
        let twin = stored
            .employees()
            .iter()
            .find(|other| other.id() == employee.id())
            .unwrap();
        assert_eq!(twin, employee);
    }
    expected = stored.clone();
    assert_eq!(expected.reported(), response.data.version.reported());
    assert_eq!(
        repository
            .find_by_key(
                farm.company,
                october(),
                crate::enterprise::value_objects::kinds::RunType::Monthly,
                None
            )
            .await
            .unwrap()
            .map(|run| run.id()),
        Some(response.data.run.id())
    );
    assert_eq!(
        repository
            .find(Uuid::now_v7(), response.data.run.id())
            .await
            .unwrap(),
        None
    );
}

#[test]
fn fixtures_hold_no_documents() {
    fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    ["pdf", "xlsx", "xls", "csv"].contains(&extension.to_ascii_lowercase().as_str())
                })
            {
                found.push(path.display().to_string());
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    walk(&root.join("tests"), &mut found);
    walk(&root.join("src"), &mut found);

    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn the_fixture_adds_up_to_the_accountant_s_totals() {
    let employees = crate::farm_2026_10::employees();
    let earning = |code: &str| !["937", "812", "821", "998"].contains(&code);
    let earnings: i64 = employees
        .iter()
        .flat_map(|employee| employee.lines.iter())
        .filter(|line| earning(line.code))
        .map(|line| line.amount)
        .sum();
    let deductions: i64 = employees
        .iter()
        .flat_map(|employee| employee.lines.iter())
        .filter(|line| !earning(line.code))
        .map(|line| line.amount)
        .sum();

    assert_eq!(earnings, REPORTED_EARNINGS);
    assert_eq!(deductions, REPORTED_DEDUCTIONS);
    assert_eq!(earnings - deductions, REPORTED_NET);
    assert_eq!(
        employees
            .iter()
            .map(|employee| employee.fgts_amount)
            .collect::<Vec<_>>(),
        FGTS_PER_EMPLOYEE
    );
    for employee in &employees {
        assert_eq!(
            employee.fgts_base * 800 / 10_000,
            employee.fgts_amount,
            "{}",
            employee.name
        );
        assert_eq!(employee.cpf.len(), 11);
    }
    let mut cpfs: Vec<&str> = employees
        .iter()
        .map(|employee| employee.cpf.as_str())
        .collect();
    cpfs.sort();
    cpfs.dedup();
    assert_eq!(cpfs.len(), 5);
}

fn overtime_only(farm: &Farm, amount: i64) -> Vec<RunEmployeeInput> {
    let overtime = farm
        .rubrics
        .iter()
        .find(|rubric| rubric.code() == "150")
        .unwrap()
        .id();
    let mut first = farm.inputs[0].clone();
    first.lines.retain(|line| line.rubric_id == overtime);
    first.lines[0].amount = amount;
    first.inss_base = amount;
    vec![first]
}

#[sqlx::test(migrations = false)]
async fn the_window_holds_twelve_months_and_drops_the_thirteenth(pool: PgPool) {
    let farm = Farm::new(pool, CompanyKind::Farm).await;
    let mut month = Competence::of(2025, 10).unwrap();
    for index in 0..13 {
        let amount = if index == 0 { 1_300 } else { 100 };
        farm.record(
            &month.first_day().to_string(),
            overtime_only(&farm, amount),
            REPORTED_NET,
        )
        .await;
        month = month.next().unwrap();
    }

    assert_eq!(
        provision_bases(&farm.pool, farm.company, "2026-09-01").await,
        [base(290_000, 200, 12)]
    );
    assert_eq!(
        provision_bases(&farm.pool, farm.company, "2026-10-01").await,
        [base(290_000, 100, 12)]
    );
}

#[sqlx::test(migrations = false)]
async fn turning_off_the_provision_flag_re_derives_the_average(pool: PgPool) {
    let farm = Farm::new(pool, CompanyKind::Farm).await;
    farm.record("2026-10-01", farm.inputs.clone(), REPORTED_NET)
        .await;
    let overtime = farm
        .rubrics
        .iter()
        .find(|rubric| rubric.code() == "150")
        .unwrap()
        .clone();

    crate::application::usecases::rubric::update::UpdateRubricUseCase::new(Arc::new(
        PgRubricRepository::new(farm.pool.clone()),
    ))
    .handle(
        &farm.actor,
        crate::application::usecases::rubric::update::UpdateRubricRequest {
            id: overtime.id(),
            version: overtime.version(),
            terms: crate::application::usecases::rubric::RubricTermsInput {
                description: overtime.description().to_string(),
                nature: "earning".to_string(),
                in_inss_base: true,
                in_fgts_base: true,
                in_irrf_base: true,
                management_category: "overtime".to_string(),
                in_provision_average: Some(false),
            },
        },
    )
    .await
    .unwrap();

    assert_eq!(
        provision_bases(&farm.pool, farm.company, "2026-10-01").await,
        [
            base(163_000, 1_172, 1),
            base(190_000, 0, 1),
            base(290_000, 13_382, 1),
            base(290_000, 53_282, 1),
            base(440_730, 0, 1),
        ]
    );
}
