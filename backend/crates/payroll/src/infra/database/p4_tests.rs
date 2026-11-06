use std::sync::Arc;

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
use crate::application::repositories::traits::allocation_repository::AllocationRepository;
use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::application::repositories::traits::guide_repository::GuideRepository;
use crate::application::repositories::traits::revenue_code_repository::RevenueCodeRepository;
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::application::usecases::defaults::ensure::{
    EnsurePayrollDefaultsRequest, EnsurePayrollDefaultsUseCase,
};
use crate::application::usecases::fixtures::folha;
use crate::application::usecases::fixtures::october::inputs_with;
use crate::application::usecases::run::record::{RecordRunRequest, RecordRunUseCase};
use crate::application::usecases::run::{ReportedTotalsInput, SnapshotSources};
use crate::enterprise::entities::allocation::{Allocation, AllocationSplit, Share};
use crate::enterprise::entities::guide::{Guide, LineInput, TitleInput};
use crate::enterprise::entities::revenue_code::RevenueCode;
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::{
    AllocationOrigin, AllocationScope, GuideComponent, GuideKind, TitleRole,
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
    let repository = PgGuideRepository::new(pool.clone());
    let title = Uuid::now_v7();
    let mut guide = Guide::new(
        company,
        october(),
        GuideKind::DctfwebDarf,
        &[TitleInput {
            title_id: title,
            role: TitleRole::OtherTax,
        }],
        &[LineInput {
            revenue_code_id: code.id(),
            amount: 36_691,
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
                amount: 36_692,
            }]),
            Uuid::nil(),
            now(),
        )
        .unwrap();
    repository
        .save(1, &guide, &action(guide.id()))
        .await
        .unwrap();

    let stored = repository.find(company, guide.id()).await.unwrap().unwrap();
    assert_eq!(stored.version(), 2);
    assert_eq!(stored.titles().len(), 1);
    assert_eq!(stored.titles()[0].role, TitleRole::Personnel);
    assert_eq!(stored.lines()[0].amount, 36_692);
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
        repository.save(1, &guide, &action(guide.id())).await,
        Err(RepositoryError::Conflict(_))
    ));

    let other = Guide::new(
        company,
        october(),
        GuideKind::Other,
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
        .save(2, &guide, &action(guide.id()))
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
    let repository = PgAllocationRepository::new(pool.clone());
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
        .set(&[whole(admin)], &action(employee))
        .await
        .unwrap();
    repository
        .set(&[whole(admin)], &action(employee))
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
    repository.set(&[month], &action(employee)).await.unwrap();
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
    let allocations = Arc::new(PgAllocationRepository::new(pool.clone()));
    let runs = Arc::new(PgRunRepository::new(pool.clone()));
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
