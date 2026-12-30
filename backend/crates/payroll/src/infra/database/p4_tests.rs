use std::sync::Arc;

use shared_kernel::period_lock::hold_periods;
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, RepositoryError, now};
use sqlx::PgPool;
use uuid::Uuid;

use super::allocation_repository::PgAllocationRepository;
use super::cost_center_repository::PgCostCenterRepository;
use super::defaults_repository::PgDefaultsRepository;
use super::guide_repository::PgGuideRepository;
use super::revenue_code_repository::PgRevenueCodeRepository;
use super::rubric_repository::PgRubricRepository;
use super::run_repository::PgRunRepository;
use super::testing::{action, migrate};
use crate::application::ports::fakes::FakeDirectories;
use crate::application::ports::fakes::closed_months::FakeClosedMonths;
use crate::application::repositories::traits::allocation_repository::AllocationRepository;
use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::application::repositories::traits::guide_repository::GuideRepository;
use crate::application::repositories::traits::revenue_code_repository::RevenueCodeRepository;
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::application::usecases::defaults::ensure::{
    EnsurePayrollDefaultsRequest, EnsurePayrollDefaultsUseCase,
};
use crate::application::usecases::fixtures::october::inputs_with;
use crate::application::usecases::fixtures::{closed_month, folha};
use crate::application::usecases::run::record::{RecordRunRequest, RecordRunUseCase};
use crate::application::usecases::run::{ReportedTotalsInput, SnapshotSources};
use crate::enterprise::entities::allocation::{Allocation, AllocationSplit, Share};
use crate::enterprise::entities::guide::{Guide, LineInput, TitleInput};
use crate::enterprise::entities::revenue_code::RevenueCode;
use crate::enterprise::entities::run::RunVersion;
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::{
    AllocationOrigin, AllocationScope, GuideComponent, GuideKind, GuidePeriod, TitleRole,
};
use crate::farm_2026_10::{REPORTED_DEDUCTIONS, REPORTED_EARNINGS, REPORTED_NET};

fn october() -> Competence {
    Competence::of(2026, 10).unwrap()
}

async fn seeded(pool: &PgPool) -> (Uuid, FakeDirectories) {
    migrate(pool).await;
    let company = Uuid::now_v7();
    let directories = FakeDirectories::default().company(company, CompanyKind::Farm);
    EnsurePayrollDefaultsUseCase::new(
        Arc::new(PgDefaultsRepository::new(pool.clone())),
        Arc::new(directories.clone()),
    )
    .handle(&Actor::system(None, company), EnsurePayrollDefaultsRequest)
    .await
    .unwrap();
    (company, directories)
}

#[sqlx::test(migrations = false)]
async fn a_guide_relinks_a_title_with_another_role_in_one_save(pool: PgPool) {
    let (company, _) = seeded(&pool).await;
    let codes = PgRevenueCodeRepository::new(pool.clone());
    let code = RevenueCode::new(
        company,
        "1082",
        "Fictício",
        GuideComponent::ThirdParties,
        now(),
    )
    .unwrap();
    codes.register(&code, &action(code.id())).await.unwrap();
    let repository = PgGuideRepository::with_open_months(pool.clone());
    let title = Uuid::now_v7();
    let mut guide = Guide::new(
        company,
        october(),
        GuideKind::DctfwebDarf,
        GuidePeriod::Monthly,
        &[TitleInput {
            title_id: title,
            role: TitleRole::OtherTax,
        }],
        &[LineInput {
            revenue_code_id: code.id(),
            amount: 40_903,
        }],
        Uuid::nil(),
        now(),
    )
    .unwrap();
    repository.add(&guide, &action(guide.id())).await.unwrap();

    guide
        .replace(
            Some(&[TitleInput {
                title_id: title,
                role: TitleRole::Personnel,
            }]),
            Some(&[LineInput {
                revenue_code_id: code.id(),
                amount: 40_904,
            }]),
            Uuid::nil(),
            now(),
        )
        .unwrap();
    repository
        .save(1, &guide, Uuid::nil(), now(), &action(guide.id()))
        .await
        .unwrap();

    let stored = repository.find(company, guide.id()).await.unwrap().unwrap();
    assert_eq!(stored.version(), 2);
    assert_eq!(stored.titles().len(), 1);
    assert_eq!(stored.titles()[0].role, TitleRole::Personnel);
    assert_eq!(stored.lines()[0].amount, 40_904);
    let history: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM payroll.guide_titles WHERE company_id = $1),
                (SELECT count(*) FROM payroll.guide_lines WHERE company_id = $1)",
    )
    .bind(company)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(history, (2, 2));
    assert!(matches!(
        repository
            .save(1, &guide, Uuid::nil(), now(), &action(guide.id()))
            .await,
        Err(RepositoryError::Conflict(_))
    ));

    let other = Guide::new(
        company,
        october(),
        GuideKind::Other,
        GuidePeriod::Monthly,
        &[TitleInput {
            title_id: title,
            role: TitleRole::Personnel,
        }],
        &[],
        Uuid::nil(),
        now(),
    )
    .unwrap();
    assert!(matches!(
        repository.add(&other, &action(other.id())).await,
        Err(RepositoryError::Conflict(constraint)) if constraint == "guide_titles_title_key"
    ));
    guide.remove(Uuid::nil(), now()).unwrap();
    repository
        .save(2, &guide, Uuid::nil(), now(), &action(guide.id()))
        .await
        .unwrap();
    repository.add(&other, &action(other.id())).await.unwrap();
    assert_eq!(repository.list(company, october()).await.unwrap().len(), 1);
    assert!(
        repository
            .list(Uuid::now_v7(), october())
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn allocations_supersede_by_key_and_a_month_override_is_cleared_once(pool: PgPool) {
    let (company, _) = seeded(&pool).await;
    let centers = PgCostCenterRepository::new(pool.clone())
        .list(company)
        .await
        .unwrap();
    let admin = centers[0].id();
    let repository = PgAllocationRepository::with_open_months(pool.clone());
    let employee = Uuid::now_v7();
    let whole = |center| {
        Allocation::new(
            company,
            employee,
            AllocationScope::Default,
            october(),
            AllocationOrigin::User,
            AllocationSplit::whole(center),
            Uuid::nil(),
            now(),
        )
    };

    repository
        .set(&[whole(admin)], None, &action(employee))
        .await
        .unwrap();
    repository
        .set(&[whole(admin)], None, &action(employee))
        .await
        .unwrap();

    let live = repository.list(company, Some(&[employee])).await.unwrap();
    assert_eq!(live.len(), 1);
    let rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM payroll.allocations WHERE company_id = $1")
            .bind(company)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rows, 2);
    let month = Allocation::restore(
        Uuid::now_v7(),
        company,
        employee,
        AllocationScope::Month,
        october(),
        AllocationOrigin::User,
        AllocationSplit::new(vec![Share {
            cost_center_id: admin,
            share: 10_000,
        }])
        .unwrap(),
        Uuid::nil(),
        now(),
        None,
    );
    repository
        .set(&[month], None, &action(employee))
        .await
        .unwrap();
    assert!(
        repository
            .clear_month(company, employee, october(), &action(employee))
            .await
            .unwrap()
    );
    assert!(
        !repository
            .clear_month(company, employee, october(), &action(employee))
            .await
            .unwrap()
    );
    assert!(
        repository
            .list(Uuid::now_v7(), None)
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn recording_a_run_snapshots_allocations_once_and_reads_it_back_by_month(pool: PgPool) {
    let (company, mut directories) = seeded(&pool).await;
    let rubrics: Vec<_> = PgRubricRepository::new(pool.clone())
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
    let allocations = Arc::new(PgAllocationRepository::with_open_months(pool.clone()));
    let runs = Arc::new(PgRunRepository::with_open_months(pool.clone()));
    let usecase = RecordRunUseCase::new(
        runs.clone(),
        Arc::new(PgRubricRepository::new(pool.clone())),
        Arc::new(directories),
    )
    .with_allocations(SnapshotSources {
        allocations: allocations.clone(),
        cost_centers: Arc::new(PgCostCenterRepository::new(pool.clone())),
    });
    let request = |competence: &str| RecordRunRequest {
        competence: competence.parse().unwrap(),
        run_type: "monthly".to_string(),
        label: None,
        reported: ReportedTotalsInput {
            earnings: REPORTED_EARNINGS,
            deductions: REPORTED_DEDUCTIONS,
            net: REPORTED_NET,
        },
        employees: inputs.clone(),
    };

    let recorded = usecase
        .handle(&folha(company), request("2026-10-01"))
        .await
        .unwrap();
    usecase
        .handle(&folha(company), request("2099-01-01"))
        .await
        .unwrap();

    let snapshots = allocations.list(company, None).await.unwrap();
    assert_eq!(snapshots.len(), 5);
    assert!(snapshots.iter().all(
        |allocation| allocation.origin() == AllocationOrigin::Fallback
            && allocation.valid_from() == october()
    ));
    let shares: i64 =
        sqlx::query_scalar("SELECT count(*) FROM payroll.allocation_shares WHERE company_id = $1")
            .bind(company)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(shares, 5);

    let months = runs
        .month_versions(company, october(), october())
        .await
        .unwrap();
    assert_eq!(months.len(), 1);
    assert_eq!(months[0].1.employees().len(), 5);
    let line = recorded.data.version.employees()[0].id();
    let (run, versions) = runs.run_of_line(company, line).await.unwrap().unwrap();
    assert_eq!(run.id(), recorded.data.run.id());
    assert_eq!(versions.len(), 1);
    assert!(
        runs.run_of_line(Uuid::now_v7(), line)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = false)]
async fn a_patch_stamps_whoever_saves_keeps_unchanged_lines_and_the_period_is_frozen(pool: PgPool) {
    let (company, _) = seeded(&pool).await;
    let codes = PgRevenueCodeRepository::new(pool.clone());
    let terceiros = RevenueCode::new(
        company,
        "1082",
        "Fictício",
        GuideComponent::ThirdParties,
        now(),
    )
    .unwrap();
    let inss = RevenueCode::new(
        company,
        "1138",
        "Fictício",
        GuideComponent::EmployeeInss,
        now(),
    )
    .unwrap();
    for code in [&terceiros, &inss] {
        codes.register(code, &action(code.id())).await.unwrap();
    }
    let repository = PgGuideRepository::with_open_months(pool.clone());
    let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
    let (first, second) = (Uuid::now_v7(), Uuid::now_v7());
    let december = Competence::of(2026, 12).unwrap();
    let mut guide = Guide::new(
        company,
        december,
        GuideKind::DctfwebDarf,
        GuidePeriod::Thirteenth,
        &[TitleInput {
            title_id: first,
            role: TitleRole::Personnel,
        }],
        &[
            LineInput {
                revenue_code_id: terceiros.id(),
                amount: 100,
            },
            LineInput {
                revenue_code_id: inss.id(),
                amount: 200,
            },
        ],
        a,
        now(),
    )
    .unwrap();
    repository.add(&guide, &action(guide.id())).await.unwrap();

    guide
        .replace(
            Some(&[TitleInput {
                title_id: second,
                role: TitleRole::Personnel,
            }]),
            Some(&[
                LineInput {
                    revenue_code_id: terceiros.id(),
                    amount: 100,
                },
                LineInput {
                    revenue_code_id: inss.id(),
                    amount: 250,
                },
            ]),
            b,
            now(),
        )
        .unwrap();
    repository
        .save(1, &guide, b, now(), &action(guide.id()))
        .await
        .unwrap();

    let unlinked_by: Option<Uuid> = sqlx::query_scalar(
        "SELECT unlinked_by FROM payroll.guide_titles WHERE company_id = $1 AND title_id = $2",
    )
    .bind(company)
    .bind(first)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unlinked_by, Some(b));
    let lines: Vec<(Uuid, i64, Uuid, bool)> = sqlx::query_as(
        "SELECT revenue_code_id, amount, created_by, superseded_at IS NULL FROM payroll.guide_lines
         WHERE company_id = $1 ORDER BY created_at, amount",
    )
    .bind(company)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(lines.len(), 3);
    assert!(lines.contains(&(terceiros.id(), 100, a, true)));
    assert!(lines.contains(&(inss.id(), 200, a, false)));
    assert!(lines.contains(&(inss.id(), 250, b, true)));
    let stored = repository.find(company, guide.id()).await.unwrap().unwrap();
    assert_eq!(stored.period(), GuidePeriod::Thirteenth);

    let frozen = sqlx::query("UPDATE payroll.guides SET period = 'monthly' WHERE id = $1")
        .bind(guide.id())
        .execute(&pool)
        .await
        .unwrap_err();
    assert_eq!(
        frozen.as_database_error().unwrap().code().as_deref(),
        Some("23001")
    );
    let outside = sqlx::query(
        "INSERT INTO payroll.guides (id, company_id, competence, guide_kind, period, version, created_by, created_at)
         VALUES ($1, $2, '2026-11-01', 'dctfweb_darf', 'thirteenth', 1, $2, now())",
    )
    .bind(Uuid::now_v7())
    .bind(company)
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        outside.as_database_error().unwrap().constraint(),
        Some("guides_period_check")
    );
}

#[sqlx::test(migrations = false)]
async fn two_concurrent_sets_of_one_allocation_key_leave_one_live_and_answer_a_conflict(
    pool: PgPool,
) {
    let (company, _) = seeded(&pool).await;
    let admin = PgCostCenterRepository::new(pool.clone())
        .list(company)
        .await
        .unwrap()[0]
        .id();
    let employee = Uuid::now_v7();
    let allocation = || {
        Allocation::new(
            company,
            employee,
            AllocationScope::Month,
            october(),
            AllocationOrigin::User,
            AllocationSplit::whole(admin),
            Uuid::nil(),
            now(),
        )
    };
    let one = PgAllocationRepository::with_open_months(pool.clone());
    let two = PgAllocationRepository::with_open_months(pool.clone());
    let (a, b) = (allocation(), allocation());

    let (first_action, second_action) = (action(employee), action(employee));
    let (first, second) = tokio::join!(
        one.set(std::slice::from_ref(&a), None, &first_action),
        two.set(std::slice::from_ref(&b), None, &second_action)
    );

    let outcomes = [first, second];
    assert!(outcomes.iter().any(Result::is_ok));
    for outcome in &outcomes {
        if let Err(error) = outcome {
            assert!(
                matches!(error, RepositoryError::Conflict(constraint) if constraint == "allocations_key"),
                "{error:?}"
            );
        }
    }
    assert_eq!(one.list(company, Some(&[employee])).await.unwrap().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn of_two_changes_seen_on_the_same_division_only_the_first_is_saved(pool: PgPool) {
    let (company, _) = seeded(&pool).await;
    let admin = PgCostCenterRepository::new(pool.clone())
        .list(company)
        .await
        .unwrap()[0]
        .id();
    let employee = Uuid::now_v7();
    let of = |scope| {
        Allocation::new(
            company,
            employee,
            scope,
            october(),
            AllocationOrigin::User,
            AllocationSplit::whole(admin),
            Uuid::nil(),
            now(),
        )
    };
    let one = PgAllocationRepository::with_open_months(pool.clone());
    let two = PgAllocationRepository::with_open_months(pool.clone());
    let (month, default) = (of(AllocationScope::Month), of(AllocationScope::Default));
    let (first_action, second_action) = (action(employee), action(employee));

    let (first, second) = tokio::join!(
        one.set(std::slice::from_ref(&month), Some(None), &first_action),
        two.set(std::slice::from_ref(&default), Some(None), &second_action)
    );

    assert_eq!(
        [&first, &second]
            .iter()
            .filter(|saved| saved.is_ok())
            .count(),
        1
    );
    for error in [first, second].into_iter().filter_map(Result::err) {
        assert!(
            matches!(&error, RepositoryError::Conflict(constraint) if constraint == "allocations_key"),
            "{error:?}"
        );
    }
    let live = one.list(company, Some(&[employee])).await.unwrap();
    assert_eq!(live.len(), 1);
    let again = of(AllocationScope::Month);
    one.set(&[again], Some(Some(live[0].id())), &action(employee))
        .await
        .unwrap();
    assert!(
        one.set(
            &[of(AllocationScope::Month)],
            Some(Some(live[0].id())),
            &action(employee)
        )
        .await
        .is_err()
    );
}

#[sqlx::test(migrations = false)]
async fn a_division_keeps_its_center_in_use_only_while_the_employee_is_current(pool: PgPool) {
    let (company, _) = seeded(&pool).await;
    let centers = PgCostCenterRepository::new(pool.clone());
    let admin = centers.list(company).await.unwrap()[0].id();
    let (employee, other) = (Uuid::now_v7(), Uuid::now_v7());
    let split = Allocation::new(
        company,
        employee,
        AllocationScope::Default,
        october(),
        AllocationOrigin::User,
        AllocationSplit::whole(admin),
        Uuid::nil(),
        now(),
    );
    PgAllocationRepository::with_open_months(pool.clone())
        .set(&[split], None, &action(employee))
        .await
        .unwrap();

    let current = centers
        .in_use_from(company, admin, now(), &[employee, other])
        .await;
    let ended = centers.in_use_from(company, admin, now(), &[other]).await;

    assert!(current.unwrap());
    assert!(!ended.unwrap());
}

fn refused(result: Result<impl std::fmt::Debug, RepositoryError>) {
    match result {
        Err(RepositoryError::PeriodClosed { month, .. }) => {
            assert_eq!(month, october().first_day());
        }
        other => panic!("expected a closed month, got {other:?}"),
    }
}

async fn rows(pool: &PgPool, table: &'static str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM payroll.{table}"
    )))
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn every_write_of_a_closed_month_is_refused_and_leaves_no_row(pool: PgPool) {
    let (company, mut directories) = seeded(&pool).await;
    let rubrics: Vec<_> = PgRubricRepository::new(pool.clone())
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
    let months = Arc::new(FakeClosedMonths::default());
    let runs = Arc::new(PgRunRepository::new(pool.clone(), months.clone()));
    let guides = PgGuideRepository::new(pool.clone(), months.clone());
    let allocations = Arc::new(PgAllocationRepository::new(pool.clone(), months.clone()));
    let centers = Arc::new(PgCostCenterRepository::new(pool.clone()));
    let admin = centers.list(company).await.unwrap()[0].id();
    let employee = Uuid::now_v7();
    let split = Allocation::new(
        company,
        employee,
        AllocationScope::Month,
        october(),
        AllocationOrigin::User,
        AllocationSplit::whole(admin),
        Uuid::nil(),
        now(),
    );
    let guide = Guide::new(
        company,
        october(),
        GuideKind::DctfwebDarf,
        GuidePeriod::Monthly,
        &[TitleInput {
            title_id: Uuid::now_v7(),
            role: TitleRole::Personnel,
        }],
        &[],
        Uuid::nil(),
        now(),
    )
    .unwrap();
    let usecase = RecordRunUseCase::new(
        runs.clone(),
        Arc::new(PgRubricRepository::new(pool.clone())),
        Arc::new(directories),
    )
    .with_allocations(SnapshotSources {
        allocations: allocations.clone(),
        cost_centers: centers,
    });
    let request = || RecordRunRequest {
        competence: october().first_day(),
        run_type: "monthly".to_string(),
        label: None,
        reported: ReportedTotalsInput {
            earnings: REPORTED_EARNINGS,
            deductions: REPORTED_DEDUCTIONS,
            net: REPORTED_NET,
        },
        employees: inputs.clone(),
    };

    months.close(company, october().first_day());
    assert_eq!(
        closed_month(
            usecase
                .handle(&folha(company), request())
                .await
                .map(|response| response.data)
        ),
        "2026-10-01"
    );
    refused(guides.add(&guide, &action(guide.id())).await);
    refused(
        allocations
            .set(std::slice::from_ref(&split), None, &action(employee))
            .await,
    );
    for table in ["runs", "run_versions", "guides", "allocations"] {
        assert_eq!(rows(&pool, table).await, 0, "{table}");
    }

    months.reopen(company, october().first_day());
    let run = usecase
        .handle(&folha(company), request())
        .await
        .unwrap()
        .data
        .run;
    guides.add(&guide, &action(guide.id())).await.unwrap();
    allocations
        .set(std::slice::from_ref(&split), None, &action(employee))
        .await
        .unwrap();

    months.close(company, october().first_day());
    let reversal = RunVersion::reversal(&run, 2, Some("Em dobro"), Uuid::nil(), now()).unwrap();
    refused(runs.add_version(&reversal, &[], &action(run.id())).await);
    refused(
        guides
            .save(1, &guide, Uuid::nil(), now(), &action(guide.id()))
            .await,
    );
    refused(
        allocations
            .clear_month(company, employee, october(), &action(employee))
            .await,
    );
    assert_eq!(rows(&pool, "run_versions").await, 1);

    months.reopen(company, october().first_day());
    runs.add_version(&reversal, &[], &action(run.id()))
        .await
        .unwrap();
    let read_only = PgRunRepository::read_only(pool.clone());
    assert!(matches!(
        read_only
            .add_version(&reversal, &[], &action(run.id()))
            .await,
        Err(RepositoryError::Unexpected(_))
    ));
}

#[sqlx::test(migrations = false)]
async fn a_write_waits_for_the_close_in_progress_and_then_is_refused(pool: PgPool) {
    let (company, _) = seeded(&pool).await;
    let months = Arc::new(FakeClosedMonths::default());
    let guides = PgGuideRepository::new(pool.clone(), months.clone());
    let guide = Guide::new(
        company,
        october(),
        GuideKind::DctfwebDarf,
        GuidePeriod::Monthly,
        &[TitleInput {
            title_id: Uuid::now_v7(),
            role: TitleRole::Personnel,
        }],
        &[],
        Uuid::nil(),
        now(),
    )
    .unwrap();
    let mut closing = pool.begin().await.unwrap();
    hold_periods(&mut closing, &[(company, october().first_day())])
        .await
        .unwrap();

    let write = tokio::spawn(async move { guides.add(&guide, &action(guide.id())).await });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!write.is_finished());
    months.close(company, october().first_day());
    closing.commit().await.unwrap();

    refused(write.await.unwrap());
}
