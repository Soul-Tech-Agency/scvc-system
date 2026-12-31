//! What the form asks before a Salário typed by hand is saved, with the fakes.

use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::month_salary::{MonthSalary, MonthSalaryRequest, MonthSalaryUseCase};
use super::repeating_lines::{
    RepeatingLineRequest, SetRepeatingLinesRequest, SetRepeatingLinesUseCase,
};
use super::salary_advances_tests::{launch, payment};
use super::tests::recorded;
use crate::application::ports::fakes::salary_launch_directory::FakeSalaryLaunchDirectory;
use crate::application::ports::salary_launch_directory::SalaryToLaunch;
use crate::application::usecases::fixtures::{Kit, date};

const MONTH: &str = "2026-11";
const READER: [&str; 2] = ["employee_payment:create", "employee_payment:read"];

/// José, whose salary of 3.000,00 of 11/2026 `staff` is still to ask.
fn jose(kit: &Kit) -> (Uuid, Arc<FakeSalaryLaunchDirectory>) {
    let jose = kit.employee("José");
    let launches = Arc::new(FakeSalaryLaunchDirectory::default());
    launches.set_salary(
        kit.company_id,
        jose,
        date("2026-11-01"),
        SalaryToLaunch {
            amount: 300_000,
            due_on: date("2026-12-05"),
            category_id: kit.category("Salários").id(),
        },
    );
    (jose, launches)
}

async fn asked(
    kit: &Kit,
    launches: &Arc<FakeSalaryLaunchDirectory>,
    actor: &Actor,
    employee_id: Uuid,
) -> Result<MonthSalary, UseCaseError> {
    MonthSalaryUseCase::new(
        kit.repositories.clone(),
        kit.ports.clone(),
        Some(launches.clone()),
    )
    .handle(
        actor,
        MonthSalaryRequest {
            employee_id,
            reference_month: Some(MONTH.to_string()),
        },
    )
    .await
}

#[tokio::test]
async fn it_leaves_what_the_launch_leaves_after_the_lines_and_the_advances_and_saves_nothing() {
    let kit = Kit::new();
    let (jose, launches) = jose(&kit);
    recorded(&kit, jose, "advance", MONTH, 50_000).await;
    SetRepeatingLinesUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.member(&READER),
            SetRepeatingLinesRequest {
                employee_id: jose,
                version: 0,
                first_month: MONTH.to_string(),
                lines: vec![RepeatingLineRequest {
                    name: "Plano de saúde".to_string(),
                    kind: "deduct".to_string(),
                    amount: Some(20_000),
                    rate: None,
                    notes: None,
                    last_month: None,
                }],
            },
        )
        .await
        .unwrap();
    let commits = kit.store.commits();

    let found = asked(&kit, &launches, &kit.member(&READER), jose)
        .await
        .unwrap();

    assert_eq!(
        found,
        MonthSalary {
            will_launch: true,
            has_advances: true,
            left_amount: Some(230_000),
            advances_amount: Some(50_000),
        }
    );
    assert_eq!(kit.store.commits(), commits);
    let (_, salary) = launch(&kit, jose).await;
    assert_eq!(payment(&kit, salary).amount(), 230_000);
}

#[tokio::test]
async fn who_may_not_see_the_pay_reads_no_amount() {
    let kit = Kit::new();
    let (jose, launches) = jose(&kit);
    recorded(&kit, jose, "advance", MONTH, 50_000).await;

    let found = asked(
        &kit,
        &launches,
        &kit.member(&["employee_payment:create"]),
        jose,
    )
    .await
    .unwrap();

    assert_eq!(
        found,
        MonthSalary {
            will_launch: true,
            has_advances: true,
            left_amount: None,
            advances_amount: None,
        }
    );
}

#[tokio::test]
async fn a_month_the_launch_would_refuse_or_staff_will_not_ask_is_not_to_come() {
    for case in ["typed", "launched", "closed", "not asked"] {
        let kit = Kit::new();
        let (jose, mut launches) = jose(&kit);
        match case {
            "typed" => {
                recorded(&kit, jose, "salary", MONTH, 100_000).await;
            }
            "launched" => {
                launch(&kit, jose).await;
            }
            "closed" => kit.store.close_month(kit.company_id, date("2026-11-01")),
            _ => launches = Arc::new(FakeSalaryLaunchDirectory::default()),
        }

        let found = asked(&kit, &launches, &kit.owner(), jose).await.unwrap();

        assert_eq!(
            found,
            MonthSalary {
                will_launch: false,
                has_advances: false,
                left_amount: None,
                advances_amount: Some(0),
            },
            "{case}"
        );
    }
}

#[tokio::test]
async fn it_needs_the_permission_a_person_and_the_own_company() {
    let kit = Kit::new();
    let (jose, launches) = jose(&kit);
    recorded(&kit, jose, "advance", MONTH, 50_000).await;
    let refused = asked(
        &kit,
        &launches,
        &kit.member(&["employee_payment:read"]),
        jose,
    )
    .await;
    assert!(matches!(refused, Err(UseCaseError::Forbidden(_))));

    let system = asked(&kit, &launches, &kit.system(), jose).await;
    assert!(system.is_err());

    let elsewhere = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new());
    let found = asked(&kit, &launches, &elsewhere, jose).await.unwrap();
    assert!(!found.will_launch && !found.has_advances);
}
