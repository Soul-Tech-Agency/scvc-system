//! What the form asks before a Salário typed by hand is saved, with the fakes.

use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::month_salary::{MonthSalary, MonthSalaryRequest, MonthSalaryUseCase};
use super::register::{RegisterEmployeePaymentRequest, RegisterEmployeePaymentUseCase};
use super::repeating_lines::{
    RepeatingLineRequest, SetRepeatingLinesRequest, SetRepeatingLinesUseCase,
};
use super::salary_advances_tests::{launch, payment};
use super::tests::recorded;
use crate::application::ports::fakes::salary_launch_directory::FakeSalaryLaunchDirectory;
use crate::application::ports::salary_launch_directory::SalaryToLaunch;
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::not_charged::token::PreviewKey;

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
            month_seen: None,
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
            month_seen: None,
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
                month_seen: None,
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

fn key() -> PreviewKey {
    PreviewKey::new(&[7u8; 32]).unwrap()
}

async fn seen(kit: &Kit, actor: &Actor, employee_id: Uuid, month: &str) -> String {
    MonthSalaryUseCase::new(kit.repositories.clone(), kit.ports.clone(), None)
        .sealing(Some(key()))
        .handle(
            actor,
            MonthSalaryRequest {
                employee_id,
                reference_month: Some(month.to_string()),
            },
        )
        .await
        .unwrap()
        .month_seen
        .unwrap()
}

/// A Salário of 1.000,00 of 11/2026, with the yes to every other question; the code of its refusal.
async fn typed(
    kit: &Kit,
    actor: &Actor,
    employee_id: Uuid,
    month_seen: Option<String>,
) -> Result<(), &'static str> {
    let saved = RegisterEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .confirming_smaller_salary(true)
        .seeing_month(month_seen, Some(key()))
        .handle(
            actor,
            RegisterEmployeePaymentRequest {
                employee_id,
                kind: Some("salary".to_string()),
                reference_month: Some(MONTH.to_string()),
                amount: 100_000,
                days: None,
                category_id: kit.category("Salários").id(),
                notes: None,
                due_on: Some(date("2026-12-05")),
                paid_from: None,
                retry: None,
            },
        )
        .await;
    match saved {
        Ok(_) => Ok(()),
        Err(UseCaseError::Conflict { code, .. }) => Err(code),
        Err(UseCaseError::PeriodClosed { .. }) => Err("period_closed"),
        Err(other) => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_salary_is_refused_when_its_month_changed_after_it_was_seen() {
    for case in ["advance", "launch", "salary"] {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let clerk = kit.member(&["employee_payment:create"]);
        let before = seen(&kit, &clerk, jose, MONTH).await;
        match case {
            "launch" => {
                launch(&kit, jose).await;
            }
            kind => {
                recorded(&kit, jose, kind, MONTH, 50_000).await;
            }
        }
        let commits = kit.store.commits();

        let refused = typed(&kit, &clerk, jose, Some(before)).await;

        assert_eq!(refused, Err("salary_month_changed"), "{case}");
        assert_eq!(kit.store.commits(), commits, "{case}");
        let now = seen(&kit, &clerk, jose, MONTH).await;
        assert_eq!(typed(&kit, &clerk, jose, Some(now)).await, Ok(()), "{case}");
    }
}

#[tokio::test]
async fn without_what_was_seen_the_salary_is_saved_as_before() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    recorded(&kit, jose, "advance", MONTH, 50_000).await;

    assert_eq!(typed(&kit, &kit.owner(), jose, None).await, Ok(()));
}

#[tokio::test]
async fn what_was_seen_of_another_month_or_employee_is_refused() {
    let kit = Kit::new();
    let (jose, ana) = (kit.employee("José"), kit.employee("Ana"));
    let owner = kit.owner();

    for other in [
        seen(&kit, &owner, jose, "2026-10").await,
        seen(&kit, &owner, ana, MONTH).await,
        "2026-11".to_string(),
        String::new(),
    ] {
        assert_eq!(
            typed(&kit, &owner, jose, Some(other)).await,
            Err("salary_month_changed")
        );
    }
}

#[tokio::test]
async fn a_closed_month_answers_before_what_was_seen() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let before = seen(&kit, &kit.owner(), jose, MONTH).await;
    recorded(&kit, jose, "advance", MONTH, 50_000).await;
    kit.store.close_month(kit.company_id, date("2026-11-01"));

    assert_eq!(
        typed(&kit, &kit.owner(), jose, Some(before)).await,
        Err("period_closed")
    );
}
