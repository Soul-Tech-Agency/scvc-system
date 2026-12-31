//! #183, AC-1 and AC-4 with the fakes: what the form says before an advance is saved.

use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::advance_carry_tests::{december, january, vale};
use super::advance_split::{AdvanceSplit, AdvanceSplitRequest, AdvanceSplitUseCase};
use super::salary_advances_tests::{pay, payment};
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
    AdvanceSplitUseCase::new(kit.repositories.clone())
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
        })
    );
}

#[tokio::test]
async fn nothing_goes_on_with_the_switch_off_or_without_an_automatic_salary_by_then() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    assert_eq!(split(&kit, jose, "2026-12", 380_000).await, None);
    december(&kit, jose).await;
    assert_eq!(split(&kit, jose, "2026-11", 380_000).await, None);

    let off = AdvanceSplitUseCase::new(kit.repositories.clone())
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

    let other = AdvanceSplitUseCase::new(kit.repositories.clone())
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
    let usecase = AdvanceSplitUseCase::new(kit.repositories.clone());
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
