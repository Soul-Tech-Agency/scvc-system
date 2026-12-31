//! Backlog #174: a closed month keeps the pay it had. Every kind of payment is held, and so is an
//! unpaid bill due in the month; paying stays free.

use chrono::NaiveDate;
use rust_decimal::Decimal;
use shared_kernel::{DomainError, PeriodScope, UseCaseError};
use uuid::Uuid;

use super::cancel::{CancelEmployeePaymentRequest, CancelEmployeePaymentUseCase};
use super::register::{RegisterEmployeePaymentRequest, RegisterEmployeePaymentUseCase};
use super::salary_advances_tests::{launch, pay_part, salary, taken};
use crate::application::usecases::commercial::PaidFromInput;
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::enterprise::entities::employee_payment::EmployeePayment;
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;

const NOVEMBER: &str = "2026-11-01";
const DECEMBER: &str = "2026-12-01";

fn payment(kit: &Kit, employee_id: Uuid, kind: &str) -> RegisterEmployeePaymentRequest {
    RegisterEmployeePaymentRequest {
        retry: None,
        employee_id,
        kind: Some(kind.to_string()),
        reference_month: Some("2026-11".to_string()),
        amount: 50_000,
        days: (kind == "daily_wage").then(|| Decimal::from(5)),
        category_id: kit.category("Salários").id(),
        notes: None,
        due_on: Some(date("2027-01-05")),
        paid_from: None,
    }
}

async fn register(
    kit: &Kit,
    request: RegisterEmployeePaymentRequest,
) -> Result<EmployeePayment, UseCaseError> {
    RegisterEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), request)
        .await
        .map(|response| response.data)
}

async fn cancel(kit: &Kit, id: Uuid) -> Result<EmployeePayment, UseCaseError> {
    CancelEmployeePaymentUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), CancelEmployeePaymentRequest { id })
        .await
        .map(|response| response.data)
}

/// The closed month a refusal names, and whether an account answered it.
fn refused(result: Result<EmployeePayment, UseCaseError>) -> (NaiveDate, PeriodScope) {
    match result {
        Err(UseCaseError::PeriodClosed { month, scope, .. }) => (month, scope),
        other => panic!("{:?}", other.map(|payment| payment.id())),
    }
}

#[tokio::test]
async fn no_payment_of_a_closed_month_is_registered_whatever_its_kind() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    kit.store.close_month(kit.company_id, date(NOVEMBER));

    for kind in EmployeePaymentKind::ALL {
        assert_eq!(
            refused(register(&kit, payment(&kit, jose, kind.as_str())).await),
            (date(NOVEMBER), PeriodScope::Month),
            "{kind:?}"
        );
    }

    assert!(kit.store.state().employee_payments.is_empty());
    assert!(kit.store.titles().is_empty());
    assert!(kit.store.actions().is_empty());

    kit.store.seed(|state| state.month_closes.clear());
    register(&kit, payment(&kit, jose, "bonus")).await.unwrap();
}

#[tokio::test]
async fn a_payment_due_in_a_closed_month_is_neither_registered_nor_canceled() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let of_december = || RegisterEmployeePaymentRequest {
        reference_month: Some("2026-12".to_string()),
        due_on: Some(date("2026-11-28")),
        ..payment(&kit, jose, "bonus")
    };
    let saved = register(&kit, of_december()).await.unwrap();
    kit.store.close_month(kit.company_id, date(NOVEMBER));

    for result in [
        register(&kit, of_december()).await,
        cancel(&kit, saved.id()).await,
    ] {
        assert_eq!(refused(result), (date(NOVEMBER), PeriodScope::Month));
    }
    assert_eq!(kit.store.live_titles().len(), 1);
}

#[tokio::test]
async fn a_payment_already_made_is_held_by_the_close_of_its_account() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (cash, bank) = (kit.account("Caixa", 100_000), kit.account("Banco", 100_000));
    kit.store.close_month(kit.company_id, date(NOVEMBER));
    kit.store
        .close_period(kit.company_id, cash.id(), date(NOVEMBER));
    let paid = |account_id: Uuid, month: &str| RegisterEmployeePaymentRequest {
        reference_month: Some(month.to_string()),
        due_on: None,
        paid_from: Some(PaidFromInput {
            account_id,
            card_id: None,
            installments: None,
            settled_on: date("2026-11-28"),
        }),
        ..payment(&kit, jose, "bonus")
    };

    for month in ["2026-11", "2026-12"] {
        assert_eq!(
            refused(register(&kit, paid(cash.id(), month)).await),
            (date(NOVEMBER), PeriodScope::Account),
            "{month}"
        );
    }
    assert_eq!(
        refused(register(&kit, paid(bank.id(), "2026-11")).await),
        (date(NOVEMBER), PeriodScope::Month)
    );
    register(&kit, paid(bank.id(), "2026-12")).await.unwrap();
}

#[tokio::test]
async fn a_cancel_tells_the_closed_month_before_the_settlement_and_paying_stays_free() {
    let kit = Kit::new();
    let vacation = register(&kit, payment(&kit, kit.employee("José"), "vacation"))
        .await
        .unwrap();
    kit.store.close_month(kit.company_id, date(NOVEMBER));
    assert_eq!(
        refused(cancel(&kit, vacation.id()).await),
        (date(NOVEMBER), PeriodScope::Month)
    );

    pay_part(&kit, vacation.id()).await;
    assert_eq!(
        refused(cancel(&kit, vacation.id()).await),
        (date(NOVEMBER), PeriodScope::Month)
    );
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

    kit.store.seed(|state| state.month_closes.clear());
    cancel(&kit, vacation.id()).await.unwrap();
    assert!(kit.store.live_titles().is_empty());
}

#[tokio::test]
async fn a_canceled_payment_is_told_so_before_its_closed_month() {
    let kit = Kit::new();
    let bonus = register(&kit, payment(&kit, kit.employee("José"), "bonus"))
        .await
        .unwrap();
    cancel(&kit, bonus.id()).await.unwrap();
    kit.store.close_month(kit.company_id, date(NOVEMBER));

    assert!(matches!(
        cancel(&kit, bonus.id()).await,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "status",
            ..
        }))
    ));
}

#[tokio::test]
async fn a_salary_of_a_closed_month_is_refused_without_a_question() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (_, automatic) = launch(&kit, jose).await;
    kit.store.close_month(kit.company_id, date(NOVEMBER));

    for paid in [false, true] {
        if paid {
            pay_part(&kit, automatic).await;
        }
        assert_eq!(
            refused(register(&kit, payment(&kit, jose, "salary")).await),
            (date(NOVEMBER), PeriodScope::Month),
            "paid: {paid}"
        );
    }
    assert_eq!(salary(&kit, automatic), (300_000, 300_000, 300_000));
}

/// The automatic salary of November is due on 05/12. November was reopened alone.
#[tokio::test]
async fn a_closed_month_keeps_the_automatic_salary_due_in_it() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (_, automatic) = launch(&kit, jose).await;
    let advance = register(&kit, payment(&kit, jose, "advance"))
        .await
        .unwrap();
    assert_eq!(taken(&kit, advance.id()), Some(50_000));
    kit.store.close_month(kit.company_id, date(DECEMBER));

    for result in [
        register(&kit, payment(&kit, jose, "salary")).await,
        register(&kit, payment(&kit, jose, "advance")).await,
        cancel(&kit, advance.id()).await,
    ] {
        assert_eq!(refused(result), (date(DECEMBER), PeriodScope::Month));
    }

    assert_eq!(salary(&kit, automatic), (250_000, 300_000, 250_000));
    register(&kit, payment(&kit, jose, "bonus")).await.unwrap();
}

#[tokio::test]
async fn another_companys_closed_month_never_counts() {
    let kit = Kit::new();
    kit.store.close_month(Uuid::now_v7(), date(NOVEMBER));

    let bonus = register(&kit, payment(&kit, kit.employee("José"), "bonus"))
        .await
        .unwrap();
    cancel(&kit, bonus.id()).await.unwrap();
}
