//! #183 with the fakes: what the answers say of the advances that go on.

use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::advance_carries::{AdvancePart, OtherMonthAdvance, SalaryAdvances};
use super::advance_carry_tests::{Case, december, january, vale};
use super::get::{
    GetEmployeePaymentRequest, GetEmployeePaymentResponse, GetEmployeePaymentUseCase,
};
use super::list::{
    ListEmployeePaymentsRequest, ListEmployeePaymentsResponse, ListEmployeePaymentsUseCase,
};
use super::register::{RegisterEmployeePaymentRequest, RegisterEmployeePaymentUseCase};
use super::salary_advances_tests::{cancel, deduct, pay, payment};
use super::tests::recorded;
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};

async fn read(kit: &Kit, id: Uuid) -> GetEmployeePaymentResponse {
    GetEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.member(&["employee_payment:read"]),
            GetEmployeePaymentRequest { id },
        )
        .await
        .unwrap()
}

async fn of_salary(kit: &Kit, id: Uuid) -> SalaryAdvances {
    let response = read(kit, id).await;
    response.carries.of_salary(&response.data)
}

async fn listed(kit: &Kit, kind: Option<&str>) -> ListEmployeePaymentsResponse {
    ListEmployeePaymentsUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.member(&["employee_payment:read"]),
            ListEmployeePaymentsRequest {
                page: None,
                per_page: Some(1),
                employee_id: None,
                kind: kind.map(str::to_string),
                status: None,
                from_month: None,
                to_month: None,
                origin: None,
            },
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn each_salary_and_the_advance_say_what_was_taken_and_what_waits() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let december = december(&kit, jose).await;
    let vale = vale(&kit, jose, "2026-12", 700_000).await;
    let january = january(&kit, jose).await;
    pay(&kit, december.salary, 1).await;

    let advance = read(&kit, vale).await;
    let carry = advance.carries.of_advance(&advance.data).unwrap();
    assert_eq!(
        carry.deductions,
        [
            AdvancePart {
                salary_id: december.salary,
                month: date("2026-12-01"),
                amount: 299_999,
                paid: true,
                month_closed: false,
            },
            AdvancePart {
                salary_id: january.salary,
                month: date("2027-01-01"),
                amount: 299_999,
                paid: false,
                month_closed: false,
            },
        ]
    );
    assert_eq!(
        (carry.waiting_amount, carry.stopped_by_month),
        (100_002, None)
    );
    assert_eq!(
        of_salary(&kit, december.salary).await,
        SalaryAdvances {
            from_other_months: Vec::new(),
            left: 400_001,
            waiting: 100_002,
        }
    );
    assert_eq!(
        of_salary(&kit, january.salary).await,
        SalaryAdvances {
            from_other_months: vec![OtherMonthAdvance {
                advance_id: vale,
                month: date("2026-12-01"),
                amount: 299_999,
            }],
            left: 100_002,
            waiting: 100_002,
        }
    );
}

#[tokio::test]
async fn the_list_sums_what_waits_in_the_whole_filter() {
    let kit = Kit::new();
    for name in ["José", "Maria"] {
        let employee = kit.employee(name);
        december(&kit, employee).await;
        vale(&kit, employee, "2026-12", 380_000).await;
    }

    let all = listed(&kit, None).await;
    assert_eq!((all.data.len(), all.waiting_advances), (1, 160_002));
    assert_eq!(listed(&kit, Some("salary")).await.waiting_advances, 0);
}

#[tokio::test]
async fn a_salary_typed_by_hand_is_named_and_nothing_waits_for_the_next_one() {
    let case = Case::new().await;
    recorded(&case.kit, case.jose, "salary", "2027-01", 300_000).await;

    let advance = read(&case.kit, case.vale).await;
    let carry = advance.carries.of_advance(&advance.data).unwrap();
    assert_eq!(
        (carry.waiting_amount, carry.stopped_by_month),
        (80_001, Some(date("2027-01-01")))
    );
    assert_eq!(of_salary(&case.kit, case.december.salary).await.left, 0);
    assert_eq!(listed(&case.kit, None).await.waiting_advances, 0);
}

#[tokio::test]
async fn a_canceled_advance_names_only_the_salary_already_paid() {
    let case = Case::new().await;
    pay(&case.kit, case.december.salary, 1).await;
    cancel(&case.kit, case.vale).await;

    let advance = read(&case.kit, case.vale).await;
    let carry = advance.carries.of_advance(&advance.data).unwrap();
    assert_eq!(
        carry.deductions,
        [AdvancePart {
            salary_id: case.december.salary,
            month: date("2026-12-01"),
            amount: 299_999,
            paid: true,
            month_closed: false,
        }]
    );
    assert_eq!(carry.waiting_amount, 0);
    assert_eq!(
        of_salary(&case.kit, case.january.salary).await,
        SalaryAdvances::default()
    );
}

#[tokio::test]
async fn a_part_on_an_unpaid_salary_of_a_closed_month_says_that_it_stays() {
    for month in ["2026-12-01", "2027-01-01"] {
        let kit = Kit::new();
        let jose = kit.employee("José");
        december(&kit, jose).await;
        let vale = vale(&kit, jose, "2026-12", 380_000).await;
        kit.store.close_month(kit.company_id, date(month));

        let advance = read(&kit, vale).await;
        let carry = advance.carries.of_advance(&advance.data).unwrap();
        let marks: Vec<_> = carry
            .deductions
            .iter()
            .map(|part| (part.month, part.paid, part.month_closed))
            .collect();
        assert_eq!(marks, [(date("2026-12-01"), false, true)]);
    }
}

#[tokio::test]
async fn a_canceled_advance_kept_by_two_paid_salaries_leaves_nothing_for_later() {
    let case = Case::new().await;
    pay(&case.kit, case.december.salary, 1).await;
    pay(&case.kit, case.january.salary, 1).await;
    assert_eq!(
        of_salary(&case.kit, case.december.salary).await.left,
        80_001
    );

    cancel(&case.kit, case.vale).await;

    assert_eq!(of_salary(&case.kit, case.december.salary).await.left, 0);
    assert_eq!(
        of_salary(&case.kit, case.january.salary).await,
        SalaryAdvances {
            from_other_months: vec![OtherMonthAdvance {
                advance_id: case.vale,
                month: date("2026-12-01"),
                amount: 80_001,
            }],
            left: 0,
            waiting: 0,
        }
    );
}

#[tokio::test]
async fn a_salary_whose_payment_was_reversed_says_what_it_could_take() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let december = december(&kit, jose).await;
    pay(&kit, december.salary, 1_000).await;
    vale(&kit, jose, "2026-12", 50_000).await;
    let undeducted = |response: GetEmployeePaymentResponse| {
        response.undeducted_advances.get(&december.salary).copied()
    };
    assert_eq!(undeducted(read(&kit, december.salary).await), None);

    let settlement = kit.store.state().settlements[0].id();
    RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RemoveSettlementRequest {
                id: settlement,
                reason: "Baixa errada".to_string(),
            },
        )
        .await
        .unwrap();
    assert_eq!(undeducted(read(&kit, december.salary).await), Some(50_000));

    kit.store.close_month(kit.company_id, date("2026-12-01"));
    assert_eq!(undeducted(read(&kit, december.salary).await), None);
    kit.store.seed(|state| state.month_closes.clear());
    deduct(
        &kit,
        &["employee_payment:create", "employee_payment:read"],
        december.salary,
    )
    .await
    .unwrap();
    assert_eq!(undeducted(read(&kit, december.salary).await), None);
    assert_eq!(payment(&kit, december.salary).amount(), 250_000);
}

#[tokio::test]
async fn an_advance_that_stays_in_its_month_says_nothing_new() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let december = december(&kit, jose).await;
    let advance = recorded(&kit, jose, "advance", "2026-12", 380_000).await;

    let response = read(&kit, advance.id()).await;
    assert_eq!(response.carries.of_advance(&response.data), None);
    assert_eq!(
        of_salary(&kit, december.salary).await,
        SalaryAdvances::default()
    );
    assert_eq!(listed(&kit, None).await.waiting_advances, 0);
}

#[tokio::test]
async fn a_change_without_a_typed_discount_never_blames_the_discounts() {
    let case = Case::new().await;
    recorded(&case.kit, case.jose, "salary", "2027-01", 300_000).await;

    let refused =
        RegisterEmployeePaymentUseCase::new(case.kit.repositories.clone(), case.kit.ports.clone())
            .handle(
                &case.kit.owner(),
                RegisterEmployeePaymentRequest {
                    retry: None,
                    employee_id: case.jose,
                    kind: Some("advance".to_string()),
                    reference_month: Some("2026-12".to_string()),
                    amount: 10_000,
                    days: None,
                    category_id: case.kit.category("Salários").id(),
                    notes: None,
                    due_on: Some(date("2026-12-10")),
                    paid_from: None,
                },
            )
            .await
            .map(|_| ());

    let Err(UseCaseError::Domain(DomainError::Rule { code, message })) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(code, "salary_deductions_exceed");
    assert_eq!(
        message,
        "O salário de 12/2026 já tem vale que não passa para outro mês. Com esta mudança, os vales e os descontos passam em R$ 100,00 do que cabe nele, e nada foi salvo. Acerte esse valor à mão com o funcionário."
    );
}
