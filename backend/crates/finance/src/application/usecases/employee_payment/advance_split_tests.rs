//! #183, AC-1 and AC-4 with the fakes: what the form says before an advance is saved.

use std::sync::Arc;

use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::advance_carry_tests::{december, january, vale};
use super::advance_split::{AdvanceSplit, AdvanceSplitRequest, AdvanceSplitUseCase, NoDeduction};
use super::salary_advances_tests::{pay, payment};
use super::tests::recorded;
use crate::application::ports::fakes::salary_launch_directory::FakeSalaryLaunchDirectory;
use crate::application::usecases::fixtures::{Kit, date, member};

const WRITER: [&str; 2] = ["employee_payment:create", "employee_payment:read"];

fn request(employee_id: Uuid, month: &str, amount: i64) -> AdvanceSplitRequest {
    AdvanceSplitRequest {
        employee_id,
        reference_month: Some(month.to_string()),
        amount,
    }
}

async fn split(kit: &Kit, employee: Uuid, month: &str, amount: i64) -> Option<AdvanceSplit> {
    AdvanceSplitUseCase::new(kit.repositories.clone(), None)
        .carrying_advances()
        .handle(&kit.member(&WRITER), request(employee, month, amount))
        .await
        .unwrap()
        .data
}

#[tokio::test]
async fn it_says_what_each_salary_takes_and_what_waits_and_saves_nothing() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let december = december(&kit, jose).await;
    let commits = kit.store.commits();

    assert_eq!(
        split(&kit, jose, "2026-12", 380_000).await,
        Some(AdvanceSplit {
            deductions: vec![(date("2026-12-01"), 299_999)],
            waiting_amount: 80_001,
            no_deduction: None,
        })
    );
    assert_eq!(kit.store.commits(), commits);
    assert_eq!(payment(&kit, december.salary).amount(), 300_000);

    let january = january(&kit, jose).await;
    let expected = split(&kit, jose, "2026-12", 380_000).await.unwrap();
    assert_eq!(
        expected.deductions,
        [(date("2026-12-01"), 299_999), (date("2027-01-01"), 80_001)]
    );
    assert_eq!(expected.waiting_amount, 0);

    let vale = vale(&kit, jose, "2026-12", 380_000).await;
    let taken: Vec<_> = payment(&kit, vale)
        .takes()
        .map(|take| (take.salary_id, take.amount))
        .collect();
    assert_eq!(
        taken,
        [(december.salary, 299_999), (january.salary, 80_001)]
    );
}

#[tokio::test]
async fn a_salary_with_a_payment_takes_nothing_and_the_whole_advance_waits() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let december = december(&kit, jose).await;
    pay(&kit, december.salary, 1_000).await;

    assert_eq!(
        split(&kit, jose, "2026-12", 50_000).await,
        Some(AdvanceSplit {
            deductions: Vec::new(),
            waiting_amount: 50_000,
            no_deduction: Some(NoDeduction::SalaryPaid),
        })
    );

    january(&kit, jose).await;
    assert_eq!(
        split(&kit, jose, "2026-12", 50_000).await,
        Some(AdvanceSplit {
            deductions: vec![(date("2027-01-01"), 50_000)],
            waiting_amount: 0,
            no_deduction: Some(NoDeduction::SalaryPaid),
        })
    );
}

#[tokio::test]
async fn it_says_why_the_salary_of_the_month_takes_nothing() {
    for (closed, expected) in [
        (Some("2026-12-01"), NoDeduction::MonthClosed),
        (Some("2027-01-01"), NoDeduction::MonthClosed),
        (None, NoDeduction::SalaryUsedUp),
    ] {
        let kit = Kit::new();
        let jose = kit.employee("José");
        december(&kit, jose).await;
        match closed {
            Some(month) => kit.store.close_month(kit.company_id, date(month)),
            None => {
                vale(&kit, jose, "2026-12", 380_000).await;
            }
        }
        let found = split(&kit, jose, "2026-12", 50_000).await.unwrap();
        assert_eq!(found.no_deduction, Some(expected));
        assert_eq!(found.waiting_amount, 50_000);

        let next = split(&kit, jose, "2027-01", 50_000).await.unwrap();
        assert_eq!(next.no_deduction, Some(NoDeduction::SalaryNotLaunched));
    }
}

#[tokio::test]
async fn an_advance_of_the_month_of_the_first_salary_is_said_to_go_on_and_does() {
    let kit = Kit::new();
    let ana = kit.employee("Ana");
    let launches = Arc::new(FakeSalaryLaunchDirectory::default());
    launches.set(kit.company_id, ana, date("2026-12-01"));
    let expected = AdvanceSplitUseCase::new(kit.repositories.clone(), Some(launches))
        .carrying_advances()
        .handle(&kit.member(&WRITER), request(ana, "2026-12", 380_000))
        .await
        .unwrap();
    assert_eq!(
        expected.data,
        Some(AdvanceSplit {
            deductions: Vec::new(),
            waiting_amount: 380_000,
            no_deduction: Some(NoDeduction::FirstSalaryNotLaunched),
        })
    );

    let vale = vale(&kit, ana, "2026-12", 380_000).await;
    let december = december(&kit, ana).await;
    let january = january(&kit, ana).await;

    let taken: Vec<_> = payment(&kit, vale)
        .takes()
        .map(|take| (take.salary_id, take.amount))
        .collect();
    assert_eq!(
        taken,
        [(december.salary, 299_999), (january.salary, 80_001)]
    );
}

#[tokio::test]
async fn nobody_without_a_salary_to_come_is_told_that_the_advance_goes_on() {
    let kit = Kit::new();
    let joao = kit.employee("João");
    let ana = kit.employee("Ana");
    let launches = Arc::new(FakeSalaryLaunchDirectory::default());
    launches.set(kit.company_id, ana, date("2027-01-01"));
    let usecase =
        AdvanceSplitUseCase::new(kit.repositories.clone(), Some(launches)).carrying_advances();

    for employee in [joao, ana] {
        let found = usecase
            .handle(&kit.member(&WRITER), request(employee, "2026-12", 50_000))
            .await
            .unwrap();
        assert_eq!(found.data, None);
    }
    assert_eq!(split(&kit, ana, "2027-01", 50_000).await, None);

    recorded(&kit, ana, "salary", "2027-01", 300_000).await;
    let typed = usecase
        .handle(&kit.member(&WRITER), request(ana, "2027-01", 50_000))
        .await
        .unwrap();
    assert_eq!(typed.data, None);
}

#[tokio::test]
async fn a_later_salary_that_takes_it_now_leaves_nothing_to_explain() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    december(&kit, jose).await;
    recorded(&kit, jose, "salary", "2026-12", 300_000).await;
    assert_eq!(
        split(&kit, jose, "2026-12", 50_000)
            .await
            .unwrap()
            .no_deduction,
        Some(NoDeduction::SalaryNotLaunched)
    );

    january(&kit, jose).await;
    assert_eq!(
        split(&kit, jose, "2026-12", 50_000).await,
        Some(AdvanceSplit {
            deductions: vec![(date("2027-01-01"), 50_000)],
            waiting_amount: 0,
            no_deduction: None,
        })
    );
}

#[tokio::test]
async fn nothing_goes_on_with_the_switch_off_or_before_the_first_automatic_salary() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    december(&kit, jose).await;
    assert_eq!(split(&kit, jose, "2026-11", 380_000).await, None);

    let off = AdvanceSplitUseCase::new(kit.repositories.clone(), None)
        .handle(&kit.member(&WRITER), request(jose, "2026-12", 380_000))
        .await
        .unwrap();
    assert_eq!(off.data, None);
}

#[tokio::test]
async fn another_company_learns_nothing_of_the_salaries() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    december(&kit, jose).await;
    let launches = Arc::new(FakeSalaryLaunchDirectory::default());
    launches.set(kit.company_id, jose, date("2026-12-01"));

    let other = AdvanceSplitUseCase::new(kit.repositories.clone(), Some(launches))
        .carrying_advances()
        .handle(
            &member(Uuid::now_v7(), &WRITER),
            request(jose, "2026-12", 380_000),
        )
        .await
        .unwrap();
    assert_eq!(other.data, None);
}

#[tokio::test]
async fn it_needs_both_permissions_a_month_and_an_amount() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let usecase = AdvanceSplitUseCase::new(kit.repositories.clone(), None);
    for permission in WRITER {
        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&[permission]),
                    request(jose, "2026-12", 380_000)
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
    for (month, amount, expected) in [("", 100, "reference_month"), ("2026-12", 0, "amount")] {
        let refused = usecase
            .handle(&kit.member(&WRITER), request(jose, month, amount))
            .await;
        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) if field == expected
        ));
    }
}
