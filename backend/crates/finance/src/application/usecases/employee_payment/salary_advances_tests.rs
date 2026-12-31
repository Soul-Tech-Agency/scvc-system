//! FOL F1 with the fakes: the month's advances come off its scheduled salary.

use shared_kernel::{DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::cancel::{CancelEmployeePaymentRequest, CancelEmployeePaymentUseCase};
use super::deduct_advances::{DeductAdvancesRequest, DeductAdvancesUseCase};
use super::get::{GetEmployeePaymentRequest, GetEmployeePaymentUseCase};
use super::register::{RegisterEmployeePaymentRequest, RegisterEmployeePaymentUseCase};
use super::scheduled_salary::{
    CancelScheduledSalaryOutcome, CancelScheduledSalaryRequest, CancelScheduledSalaryUseCase,
    ChangeScheduledSalaryAmountOutcome, ChangeScheduledSalaryAmountRequest,
    ChangeScheduledSalaryAmountUseCase, RegisterScheduledSalaryOutcome,
    RegisterScheduledSalaryRequest, RegisterScheduledSalaryUseCase,
};
use super::tests::recorded;
use crate::application::usecases::fixtures::{Kit, date, inbox};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::enterprise::entities::employee_payment::EmployeePayment;

const MONTH: &str = "2026-11";

pub(super) async fn launch(kit: &Kit, employee: Uuid) -> (Uuid, Uuid) {
    let launch_id = Uuid::now_v7();
    let outcome = RegisterScheduledSalaryUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.system(),
            RegisterScheduledSalaryRequest {
                launch_id,
                partner_id: employee,
                reference_month: date("2026-11-01"),
                amount: 300_000,
                due_on: date("2026-12-05"),
                category_id: kit.category("Salários").id(),
                inbox: inbox("finance.EmployeeSalaryLaunchRequested"),
            },
        )
        .await
        .unwrap();
    let RegisterScheduledSalaryOutcome::Registered {
        employee_payment_id,
        ..
    } = outcome
    else {
        panic!("{outcome:?}");
    };
    (launch_id, employee_payment_id)
}

fn payment(kit: &Kit, id: Uuid) -> EmployeePayment {
    kit.store
        .state()
        .employee_payments
        .iter()
        .find(|payment| payment.id() == id)
        .unwrap()
        .clone()
}

/// What is paid, the gross and the payable.
pub(super) fn salary(kit: &Kit, id: Uuid) -> (i64, i64, i64) {
    let stored = payment(kit, id);
    let origin =
        crate::enterprise::value_objects::title_origin::TitleOrigin::EmployeePayment(stored.id());
    let title = kit
        .store
        .state()
        .titles
        .iter()
        .find(|title| title.origin() == origin)
        .unwrap()
        .amount();
    (stored.amount(), stored.gross(), title)
}

pub(super) fn taken(kit: &Kit, advance: Uuid) -> Option<i64> {
    payment(kit, advance)
        .deduction()
        .map(|deduction| deduction.amount)
}

pub(super) async fn raise(
    kit: &Kit,
    launch_id: Uuid,
    amount: i64,
) -> ChangeScheduledSalaryAmountOutcome {
    ChangeScheduledSalaryAmountUseCase::new(kit.repositories.clone())
        .handle(
            &kit.system(),
            ChangeScheduledSalaryAmountRequest {
                launch_id,
                change_id: Uuid::now_v7(),
                amount,
                inbox: inbox("finance.EmployeeSalaryLaunchAmountChanged"),
            },
        )
        .await
        .unwrap()
}

pub(super) async fn cancel(kit: &Kit, id: Uuid) {
    CancelEmployeePaymentUseCase::new(kit.repositories.clone())
        .handle(
            &kit.member(&["employee_payment:delete"]),
            CancelEmployeePaymentRequest { id },
        )
        .await
        .unwrap();
}

pub(super) async fn pay_part(kit: &Kit, salary: Uuid) {
    let origin =
        crate::enterprise::value_objects::title_origin::TitleOrigin::EmployeePayment(salary);
    let title_id = kit
        .store
        .state()
        .titles
        .iter()
        .find(|title| title.origin() == origin)
        .unwrap()
        .id();
    let account = kit.account("Caixa", 0);
    RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RegisterSettlementRequest {
                card_id: None,
                installments: None,
                retry: None,
                title_id,
                version: None,
                installment_number: 1,
                account_id: account.id(),
                amount: 1_000,
                interest: 0,
                discount: 0,
                settled_on: date("2026-12-05"),
            },
        )
        .await
        .unwrap();
}

/// The launched salary as it was before the rule: its advances recorded and not deducted.
async fn launched_before_the_rule(kit: &Kit, employee: Uuid) -> (Uuid, Uuid) {
    let (_, salary) = launch(kit, employee).await;
    let other = Kit::new();
    let advance = recorded(&other, other.employee("José"), "advance", MONTH, 50_000).await;
    let advance = EmployeePayment::restore(
        crate::enterprise::entities::employee_payment::EmployeePaymentRecord {
            id: advance.id(),
            company_id: kit.company_id,
            employee_id: employee,
            kind: advance.kind(),
            reference_month: advance.reference_month(),
            amount: advance.amount(),
            half_days: None,
            due_on: advance.due_on(),
            category_id: advance.category_id(),
            notes: None,
            origin: "manual".to_string(),
            origin_id: None,
            status: advance.status(),
            version: 0,
            created_at: advance.created_at(),
            gross_amount: None,
            deduction: None,
            lines: Vec::new(),
            shares_advance: false,
        },
    )
    .unwrap();
    let id = advance.id();
    kit.store
        .seed(|state| state.employee_payments.push(advance));
    (salary, id)
}

pub(super) async fn deduct(
    kit: &Kit,
    granted: &[&str],
    id: Uuid,
) -> Result<EmployeePayment, UseCaseError> {
    DeductAdvancesUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.member(granted), DeductAdvancesRequest { id })
        .await
        .map(|response| response.data)
}

const WRITER: [&str; 2] = ["employee_payment:create", "employee_payment:read"];

#[tokio::test]
async fn an_advance_comes_off_the_launched_salary_and_the_month_costs_the_same() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (_, id) = launch(&kit, jose).await;

    let advance = recorded(&kit, jose, "advance", MONTH, 50_000).await;

    assert_eq!(salary(&kit, id), (250_000, 300_000, 250_000));
    assert_eq!(advance.deduction().unwrap().amount, 50_000);
    assert_eq!(taken(&kit, advance.id()), Some(50_000));
    let cost: i64 = kit
        .store
        .live_titles()
        .iter()
        .map(|title| title.amount())
        .sum();
    assert_eq!(cost, 300_000);
    let action = kit
        .store
        .actions()
        .into_iter()
        .find(|action| action.action == "finance.employee_payment.salary_amount_change")
        .unwrap();
    assert_eq!(action.personal_fields, ["/amount", "/gross_amount"]);
    assert_eq!(
        action.read_permission.as_deref(),
        Some("employee_payment:read")
    );
}

#[tokio::test]
async fn an_advance_recorded_before_the_launch_comes_off_at_the_launch() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let advance = recorded(&kit, jose, "advance", MONTH, 50_000).await;
    let october = recorded(&kit, jose, "advance", "2026-10", 10_000).await;
    let bonus = recorded(&kit, jose, "bonus", MONTH, 10_000).await;
    let maria = recorded(&kit, kit.employee("Maria"), "advance", MONTH, 10_000).await;

    let (_, id) = launch(&kit, jose).await;

    assert_eq!(salary(&kit, id), (250_000, 300_000, 250_000));
    assert_eq!(taken(&kit, advance.id()), Some(50_000));
    for untouched in [october, bonus, maria] {
        assert_eq!(taken(&kit, untouched.id()), None);
    }
}

#[tokio::test]
async fn a_raise_and_its_redelivery_deduct_once() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (launch_id, id) = launch(&kit, jose).await;
    recorded(&kit, jose, "advance", MONTH, 50_000).await;

    for _ in 0..2 {
        assert_eq!(
            raise(&kit, launch_id, 320_000).await,
            ChangeScheduledSalaryAmountOutcome::Changed
        );
        assert_eq!(salary(&kit, id), (270_000, 320_000, 270_000));
    }
}

#[tokio::test]
async fn a_canceled_advance_goes_back_to_the_unpaid_salary() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (_, id) = launch(&kit, jose).await;
    let first = recorded(&kit, jose, "advance", MONTH, 50_000).await;
    recorded(&kit, jose, "advance", MONTH, 20_000).await;

    cancel(&kit, first.id()).await;

    assert_eq!(salary(&kit, id), (280_000, 300_000, 280_000));
    assert_eq!(taken(&kit, first.id()), None);
}

#[tokio::test]
async fn a_salary_with_a_payment_never_changes() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (_, id) = launch(&kit, jose).await;
    let deducted = recorded(&kit, jose, "advance", MONTH, 50_000).await;
    pay_part(&kit, id).await;

    let late = recorded(&kit, jose, "advance", MONTH, 20_000).await;
    cancel(&kit, deducted.id()).await;

    assert_eq!(salary(&kit, id), (250_000, 300_000, 250_000));
    assert_eq!(taken(&kit, late.id()), None);
    let read = GetEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.member(&["employee_payment:read"]),
            GetEmployeePaymentRequest { id },
        )
        .await
        .unwrap();
    assert_eq!(read.undeducted_advances.get(&id), Some(&20_000));
    assert!(matches!(
        deduct(&kit, &WRITER, id).await,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "title_has_settlements",
            ..
        }))
    ));
}

#[tokio::test]
async fn an_advance_above_the_salary_leaves_one_cent_and_keeps_the_excess() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (_, id) = launch(&kit, jose).await;

    let advance = recorded(&kit, jose, "advance", MONTH, 350_000).await;

    assert_eq!(salary(&kit, id), (1, 300_000, 1));
    assert_eq!(advance.amount(), 350_000);
    assert_eq!(advance.deduction().unwrap().amount, 299_999);
}

#[tokio::test]
async fn the_advance_of_a_withdrawn_salary_comes_off_the_next_launch() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (launch_id, _) = launch(&kit, jose).await;
    let advance = recorded(&kit, jose, "advance", MONTH, 50_000).await;
    CancelScheduledSalaryUseCase::new(kit.repositories.clone())
        .handle(
            &kit.system(),
            CancelScheduledSalaryRequest {
                launch_id,
                inbox: inbox("finance.EmployeeSalaryLaunchWithdrawn"),
            },
        )
        .await
        .unwrap();

    let (_, id) = launch(&kit, jose).await;

    assert_eq!(salary(&kit, id), (250_000, 300_000, 250_000));
    assert_eq!(
        payment(&kit, advance.id()).deduction().unwrap().salary_id,
        id
    );
}

#[tokio::test]
async fn a_manual_salary_is_paid_as_typed() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let advance = recorded(&kit, jose, "advance", MONTH, 50_000).await;

    let manual = recorded(&kit, jose, "salary", MONTH, 300_000).await;

    assert_eq!(salary(&kit, manual.id()), (300_000, 300_000, 300_000));
    assert_eq!(taken(&kit, advance.id()), None);
}

#[tokio::test]
async fn a_salary_launched_before_the_rule_is_deducted_only_when_asked() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (id, advance) = launched_before_the_rule(&kit, jose).await;
    assert_eq!(salary(&kit, id), (300_000, 300_000, 300_000));

    let deducted = deduct(&kit, &WRITER, id).await.unwrap();

    assert_eq!(deducted.amount(), 250_000);
    assert_eq!(salary(&kit, id), (250_000, 300_000, 250_000));
    assert_eq!(taken(&kit, advance), Some(50_000));
    assert!(matches!(
        deduct(&kit, &WRITER, id).await,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "no_advance_to_deduct",
            ..
        }))
    ));
    assert!(matches!(
        deduct(&kit, &WRITER, advance).await,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "not_scheduled_salary",
            ..
        }))
    ));
}

/// The salary's own month, and the one its bill is due in (05/12).
#[tokio::test]
async fn an_advance_is_not_deducted_from_the_salary_of_a_closed_month() {
    for closed in ["2026-11-01", "2026-12-01"].map(date) {
        let kit = Kit::new();
        let (id, _) = launched_before_the_rule(&kit, kit.employee("José")).await;
        kit.store.close_month(kit.company_id, closed);

        assert!(matches!(
            deduct(&kit, &WRITER, id).await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == closed
        ));
        assert_eq!(salary(&kit, id), (300_000, 300_000, 300_000));
    }
}

#[tokio::test]
async fn deducting_needs_both_permissions_and_the_own_company() {
    let kit = Kit::new();
    let (id, _) = launched_before_the_rule(&kit, kit.employee("José")).await;

    assert!(matches!(
        deduct(&kit, &["employee_payment:read"], id).await,
        Err(UseCaseError::Forbidden("employee_payment:create"))
    ));
    assert!(matches!(
        deduct(&kit, &["employee_payment:create"], id).await,
        Err(UseCaseError::Forbidden("employee_payment:read"))
    ));
    let other = Kit::new();
    assert!(matches!(
        deduct(&other, &WRITER, id).await,
        Err(UseCaseError::NotFound("employee_payment"))
    ));
}

#[tokio::test]
async fn a_month_that_keeps_changing_is_decided_again_and_then_refused() {
    let kit = Kit::new();
    let (id, _) = launched_before_the_rule(&kit, kit.employee("José")).await;
    kit.store.seed(|state| state.salary_month_conflicts = 2);
    assert_eq!(deduct(&kit, &WRITER, id).await.unwrap().amount(), 250_000);

    let (id, _) = launched_before_the_rule(&kit, kit.employee("Maria")).await;
    kit.store.seed(|state| state.salary_month_conflicts = 3);
    assert!(matches!(
        deduct(&kit, &WRITER, id).await,
        Err(UseCaseError::Repository(RepositoryError::Conflict(code))) if code == "finance.contention"
    ));
}

/// FOL-P13: what is compared is what the automatic salary still pays, and only its month.
#[tokio::test]
async fn a_smaller_manual_salary_is_saved_only_when_confirmed() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (_, id) = launch(&kit, jose).await;
    recorded(&kit, jose, "advance", "2026-11", 50_000).await;
    let category_id = kit.category("Salários").id();
    let register = |granted: &'static [&'static str], month: &str, amount: i64, confirmed: bool| {
        let kit = &kit;
        let month = month.to_string();
        async move {
            RegisterEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .confirming_smaller_salary(confirmed)
                .handle(
                    &kit.member(granted),
                    RegisterEmployeePaymentRequest {
                        retry: None,
                        employee_id: jose,
                        kind: Some("salary".to_string()),
                        reference_month: Some(month),
                        amount,
                        days: None,
                        category_id,
                        notes: None,
                        due_on: Some(date("2026-12-05")),
                        paid_from: None,
                    },
                )
                .await
                .map(|response| response.salary_duplicate.is_some())
        }
    };
    let message = |refused: Result<bool, UseCaseError>| match refused {
        Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
            assert_eq!(code, "salary_smaller_than_automatic");
            message
        }
        other => panic!("{other:?}"),
    };
    let reader: &'static [&'static str] = &["employee_payment:create", "employee_payment:read"];

    assert_eq!(
        message(register(reader, "2026-11", 100_000, false).await),
        "O automático de R$ 2.500,00 será cancelado e R$ 1.500,00 deixam de aparecer em Contas a pagar."
    );
    let clerk: &'static [&'static str] = &["employee_payment:create"];
    let hidden = message(register(clerk, "2026-11", 100_000, false).await);
    assert!(!hidden.contains("R$"), "{hidden}");
    for amount in [250_000, 900_000] {
        assert_eq!(
            message(register(clerk, "2026-11", amount, false).await),
            hidden
        );
    }
    assert_eq!(salary(&kit, id).0, 250_000);

    assert!(!register(reader, "2026-12", 100_000, false).await.unwrap());
    assert!(register(reader, "2026-11", 100_000, true).await.unwrap());
}

#[tokio::test]
async fn a_manual_salary_that_pays_what_the_automatic_one_pays_needs_no_confirmation() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    launch(&kit, jose).await;

    recorded(&kit, jose, "salary", "2026-11", 300_000).await;
}

fn share(kit: &Kit, id: Uuid) {
    kit.store.seed(|state| {
        for payment in &mut state.employee_payments {
            if payment.id() == id {
                *payment = payment.clone().sharing_advance();
            }
        }
    });
}

async fn refusal_to_cancel(kit: &Kit, id: Uuid) -> String {
    match CancelEmployeePaymentUseCase::new(kit.repositories.clone())
        .handle(
            &kit.member(&["employee_payment:delete"]),
            CancelEmployeePaymentRequest { id },
        )
        .await
    {
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "title_has_settlements",
            message,
        })) => message,
        other => panic!("expected title_has_settlements, got {:?}", other.err()),
    }
}

#[tokio::test]
async fn a_salary_with_part_of_an_advance_of_another_month_never_changes() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (launch_id, id) = launch(&kit, jose).await;
    let own = recorded(&kit, jose, "advance", MONTH, 50_000).await.id();
    share(&kit, id);
    let before = salary(&kit, id);

    assert_eq!(
        raise(&kit, launch_id, 320_000).await,
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "title_has_settlements".to_string()
        }
    );
    let withdrawn = CancelScheduledSalaryUseCase::new(kit.repositories.clone())
        .handle(
            &kit.system(),
            CancelScheduledSalaryRequest {
                launch_id,
                inbox: inbox("finance.EmployeeSalaryLaunchCancelRequested"),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        withdrawn,
        CancelScheduledSalaryOutcome::Refused {
            code: "title_has_settlements".to_string()
        }
    );
    for canceled in [id, own] {
        assert_eq!(
            refusal_to_cancel(&kit, canceled).await,
            "Este salário desconta parte de um vale de outro mês e não pode ser mudado agora."
        );
    }
    let later = recorded(&kit, jose, "advance", MONTH, 10_000).await.id();

    assert_eq!(taken(&kit, later), None);
    assert_eq!(salary(&kit, id), before);
    assert_eq!(taken(&kit, own), Some(50_000));
}

#[tokio::test]
async fn an_advance_with_a_part_in_another_month_is_not_taken_again_nor_canceled() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let advance = recorded(&kit, jose, "advance", MONTH, 50_000).await.id();
    share(&kit, advance);

    let (_, id) = launch(&kit, jose).await;

    assert_eq!(salary(&kit, id), (300_000, 300_000, 300_000));
    assert_eq!(taken(&kit, advance), None);
    assert_eq!(
        refusal_to_cancel(&kit, advance).await,
        "Parte deste vale já foi descontada no salário de outro mês, e ele não pode ser mudado agora."
    );
    assert!(matches!(
        deduct(
            &kit,
            &["employee_payment:create", "employee_payment:read"],
            id
        )
        .await,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "no_advance_to_deduct",
            ..
        }))
    ));
}
