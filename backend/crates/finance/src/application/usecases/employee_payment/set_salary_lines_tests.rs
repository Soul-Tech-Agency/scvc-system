//! FOL F3 with the fakes: what adds to and what is taken off a month's automatic salary.

use shared_kernel::{DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::cancel::{CancelEmployeePaymentRequest, CancelEmployeePaymentUseCase};
use super::register::{RegisterEmployeePaymentRequest, RegisterEmployeePaymentUseCase};
use super::salary_advances_tests::{cancel, deduct, launch, pay_part, raise, salary, taken};
use super::scheduled_salary::ChangeScheduledSalaryAmountOutcome;
use super::set_salary_lines::{SalaryLineRequest, SetSalaryLinesRequest, SetSalaryLinesUseCase};
use super::tests::recorded;
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::enterprise::entities::employee_payment::EmployeePayment;

const WRITER: [&str; 2] = ["employee_payment:create", "employee_payment:read"];

fn line(name: &str, kind: &str, amount: i64) -> SalaryLineRequest {
    SalaryLineRequest {
        name: name.to_string(),
        kind: kind.to_string(),
        amount,
        notes: None,
    }
}

async fn set(
    kit: &Kit,
    granted: &[&str],
    id: Uuid,
    lines: Vec<SalaryLineRequest>,
) -> Result<EmployeePayment, UseCaseError> {
    let version = version(kit, id);
    set_over(kit, granted, id, version, lines).await
}

async fn register(kit: &Kit, employee: Uuid, kind: &str) -> Result<EmployeePayment, UseCaseError> {
    RegisterEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RegisterEmployeePaymentRequest {
                retry: None,
                employee_id: employee,
                kind: Some(kind.to_string()),
                reference_month: Some("2026-11".to_string()),
                amount: 20_000,
                days: None,
                category_id: kit.category("Salários").id(),
                notes: None,
                due_on: Some(date("2026-12-05")),
                paid_from: None,
            },
        )
        .await
        .map(|response| response.data)
}

fn version(kit: &Kit, id: Uuid) -> i64 {
    kit.store
        .state()
        .employee_payments
        .iter()
        .find(|payment| payment.id() == id)
        .map(EmployeePayment::version)
        .unwrap_or_default()
}

async fn set_over(
    kit: &Kit,
    granted: &[&str],
    id: Uuid,
    version: i64,
    lines: Vec<SalaryLineRequest>,
) -> Result<EmployeePayment, UseCaseError> {
    SetSalaryLinesUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.member(granted),
            SetSalaryLinesRequest { id, version, lines },
        )
        .await
        .map(|response| response.data)
}

fn code(result: Result<EmployeePayment, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn the_lines_and_the_advance_change_what_is_paid() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (_, id) = launch(&kit, jose).await;
    let advance = recorded(&kit, jose, "advance", "2026-11", 50_000).await;

    let saved = set(
        &kit,
        &WRITER,
        id,
        vec![
            line("INSS", "deduct", 25_000),
            line("Hora extra", "add", 10_000),
        ],
    )
    .await
    .unwrap();

    assert_eq!(saved.lines().len(), 2);
    assert_eq!(salary(&kit, id), (235_000, 300_000, 235_000));
    assert_eq!(taken(&kit, advance.id()), Some(50_000));
    let action = kit
        .store
        .actions()
        .into_iter()
        .rfind(|action| action.action == "finance.employee_payment.salary_amount_change")
        .unwrap();
    assert_eq!(action.after.unwrap()["lines"][0]["name"], "INSS");
    assert!(action.personal_fields.contains(&"/lines".to_string()));
    assert_eq!(
        action.read_permission.as_deref(),
        Some("employee_payment:read")
    );
}

#[tokio::test]
async fn the_salary_of_a_closed_month_keeps_its_lines_and_its_advances() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (launch_id, id) = launch(&kit, jose).await;
    let advance = recorded(&kit, jose, "advance", "2026-11", 50_000).await;
    let before = salary(&kit, id);
    let closed = date("2026-11-01");
    kit.store.close_month(kit.company_id, closed);

    let lines = set(&kit, &WRITER, id, vec![line("Bônus", "add", 10_000)]).await;
    let canceled = CancelEmployeePaymentUseCase::new(kit.repositories.clone())
        .handle(
            &kit.owner(),
            CancelEmployeePaymentRequest { id: advance.id() },
        )
        .await
        .map(|response| response.data);
    let advanced = register(&kit, jose, "advance").await;

    for refused in [lines, canceled, advanced] {
        assert!(matches!(
            refused,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == closed
        ));
    }
    assert_eq!(
        raise(&kit, launch_id, 400_000).await,
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "period_closed".to_string()
        }
    );
    assert_eq!(salary(&kit, id), before);
    pay_part(&kit, id).await;
}

/// The bill of November's salary is due on 05/12.
#[tokio::test]
async fn the_lines_of_a_salary_due_in_a_closed_month_are_not_changed() {
    let kit = Kit::new();
    let (_, id) = launch(&kit, kit.employee("José")).await;
    let december = date("2026-12-01");
    kit.store.close_month(kit.company_id, december);

    let refused = set(&kit, &WRITER, id, vec![line("Bônus", "add", 10_000)]).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::PeriodClosed { month, .. }) if month == december
    ));
    assert_eq!(salary(&kit, id), (300_000, 300_000, 300_000));
}

#[tokio::test]
async fn a_salary_of_a_closed_month_is_not_registered_nor_canceled() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let payment = recorded(&kit, jose, "salary", "2026-11", 250_000).await;
    kit.store.close_month(kit.company_id, date("2026-11-01"));

    let registered = register(&kit, jose, "salary").await;
    let canceled = CancelEmployeePaymentUseCase::new(kit.repositories.clone())
        .handle(
            &kit.owner(),
            CancelEmployeePaymentRequest { id: payment.id() },
        )
        .await
        .map(|response| response.data);

    for refused in [registered, canceled] {
        assert!(matches!(refused, Err(UseCaseError::PeriodClosed { .. })));
    }
}

#[tokio::test]
async fn removing_the_lines_brings_the_gross_back() {
    let kit = Kit::new();
    let (_, id) = launch(&kit, kit.employee("José")).await;
    set(&kit, &WRITER, id, vec![line("INSS", "deduct", 25_000)])
        .await
        .unwrap();

    let saved = set(&kit, &WRITER, id, Vec::new()).await.unwrap();

    assert_eq!(saved.gross_amount(), None);
    assert_eq!(salary(&kit, id), (300_000, 300_000, 300_000));
}

#[tokio::test]
async fn deductions_that_pass_the_salary_are_refused_with_the_excess() {
    let kit = Kit::new();
    let (_, id) = launch(&kit, kit.employee("José")).await;

    let refused = set(&kit, &WRITER, id, vec![line("Desconto", "deduct", 310_000)]).await;

    let message = refused.as_ref().unwrap_err().to_string();
    assert!(message.contains("R$ 100,01"), "{message}");
    assert_eq!(code(refused), "salary_deductions_exceed");
    assert_eq!(salary(&kit, id), (300_000, 300_000, 300_000));
}

#[tokio::test]
async fn a_raise_keeps_the_lines_and_a_cut_below_them_is_refused() {
    let kit = Kit::new();
    let (launch_id, id) = launch(&kit, kit.employee("José")).await;
    set(&kit, &WRITER, id, vec![line("INSS", "deduct", 25_000)])
        .await
        .unwrap();

    raise(&kit, launch_id, 320_000).await;
    let refused = raise(&kit, launch_id, 25_000).await;

    assert_eq!(salary(&kit, id), (295_000, 320_000, 295_000));
    let ChangeScheduledSalaryAmountOutcome::Refused { code } = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(code, "salary_deductions_exceed");
}

#[tokio::test]
async fn a_salary_with_a_settlement_never_changes() {
    let kit = Kit::new();
    let (_, id) = launch(&kit, kit.employee("José")).await;
    pay_part(&kit, id).await;

    let refused = set(&kit, &WRITER, id, vec![line("INSS", "deduct", 25_000)]).await;

    assert!(matches!(refused, Err(UseCaseError::Domain(_))));
    assert_eq!(salary(&kit, id), (300_000, 300_000, 300_000));
}

#[tokio::test]
async fn lines_typed_over_an_older_version_are_refused() {
    let kit = Kit::new();
    let (_, id) = launch(&kit, kit.employee("José")).await;
    let seen = version(&kit, id);
    set_over(
        &kit,
        &WRITER,
        id,
        seen,
        vec![line("INSS", "deduct", 25_000)],
    )
    .await
    .unwrap();

    let refused = set_over(&kit, &WRITER, id, seen, vec![line("Bônus", "add", 10_000)]).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    ));
    assert_eq!(salary(&kit, id), (275_000, 300_000, 275_000));
}

/// The advance was canceled while the salary had a payment, and the payment was reversed.
async fn with_an_old_deduction(kit: &Kit) -> Uuid {
    let jose = kit.employee("José");
    let (_, id) = launch(kit, jose).await;
    let advance = recorded(kit, jose, "advance", "2026-11", 50_000).await;
    pay_part(kit, id).await;
    cancel(kit, advance.id()).await;
    assert!(set(kit, &WRITER, id, Vec::new()).await.is_err());
    assert_eq!(salary(kit, id), (250_000, 300_000, 250_000));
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
    id
}

#[tokio::test]
async fn saving_the_same_lines_takes_an_old_deduction_back() {
    let kit = Kit::new();
    let id = with_an_old_deduction(&kit).await;

    set(&kit, &WRITER, id, Vec::new()).await.unwrap();

    assert_eq!(salary(&kit, id), (300_000, 300_000, 300_000));
}

#[tokio::test]
async fn deducting_the_advances_takes_an_old_deduction_back() {
    let kit = Kit::new();
    let id = with_an_old_deduction(&kit).await;

    deduct(&kit, &WRITER, id).await.unwrap();

    assert_eq!(salary(&kit, id), (300_000, 300_000, 300_000));
}

#[tokio::test]
async fn a_manual_salary_has_no_lines() {
    let kit = Kit::new();
    let manual = recorded(&kit, kit.employee("José"), "salary", "2026-11", 100_000).await;

    let refused = set(
        &kit,
        &WRITER,
        manual.id(),
        vec![line("INSS", "deduct", 1_000)],
    )
    .await;

    assert_eq!(code(refused), "not_scheduled_salary");
}

#[tokio::test]
async fn needs_both_permissions_and_the_company() {
    let kit = Kit::new();
    let other = Kit::new();
    let (_, id) = launch(&kit, kit.employee("José")).await;
    let lines = || vec![line("INSS", "deduct", 25_000)];

    assert!(matches!(
        set(&kit, &["employee_payment:create"], id, lines()).await,
        Err(UseCaseError::Forbidden("employee_payment:read"))
    ));
    assert!(matches!(
        set(&kit, &["employee_payment:read"], id, lines()).await,
        Err(UseCaseError::Forbidden("employee_payment:create"))
    ));
    assert!(matches!(
        set(&other, &WRITER, id, lines()).await,
        Err(UseCaseError::NotFound("employee_payment"))
    ));
}
