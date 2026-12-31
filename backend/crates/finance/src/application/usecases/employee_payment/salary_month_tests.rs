//! ADR 0015 C1-S1b (AC-35) with the fakes: a manual Salário replaces the unsettled automatic
//! launches of its month, and an automatic launch is refused while a manual Salário is registered.

use shared_kernel::events::{Event, ScheduledSalaryRejected, ScheduledSalaryReplacedByManual};
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::register::{
    RegisterEmployeePaymentRequest, RegisterEmployeePaymentResponse,
    RegisterEmployeePaymentUseCase, SalaryDuplicate, SalaryDuplicateOutcome,
};
use super::scheduled_salary::{
    RegisterScheduledSalaryOutcome, RegisterScheduledSalaryRequest, RegisterScheduledSalaryUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, decode, inbox};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::enterprise::value_objects::employee_payment_status::EmployeePaymentStatus;

mod two_launches;

struct Launched {
    launch_id: Uuid,
    payment_id: Uuid,
    title_id: Uuid,
}

async fn launch(
    kit: &Kit,
    employee: Uuid,
    month: &str,
) -> Result<RegisterScheduledSalaryOutcome, UseCaseError> {
    RegisterScheduledSalaryUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.system(),
            RegisterScheduledSalaryRequest {
                launch_id: Uuid::now_v7(),
                partner_id: employee,
                reference_month: date(month),
                amount: 250_000,
                due_on: date("2026-10-07"),
                category_id: kit.category("Salários").id(),
                inbox: inbox("finance.EmployeeSalaryLaunchRequested"),
            },
        )
        .await
}

async fn launched(kit: &Kit, employee: Uuid, month: &str) -> Launched {
    let outcome = launch(kit, employee, month).await.unwrap();
    let RegisterScheduledSalaryOutcome::Registered {
        employee_payment_id,
        title_id,
    } = outcome
    else {
        panic!("{outcome:?}");
    };
    let payment = kit
        .store
        .state()
        .employee_payments
        .iter()
        .find(|payment| payment.id() == employee_payment_id)
        .cloned()
        .unwrap();
    Launched {
        launch_id: payment.origin().id().unwrap(),
        payment_id: employee_payment_id,
        title_id,
    }
}

async fn manual(
    kit: &Kit,
    employee: Uuid,
    kind: &str,
    month: &str,
) -> Result<RegisterEmployeePaymentResponse, UseCaseError> {
    manual_as(
        kit,
        &["employee_payment:create", "employee_payment:read"],
        employee,
        kind,
        month,
    )
    .await
}

async fn manual_as(
    kit: &Kit,
    granted: &[&str],
    employee: Uuid,
    kind: &str,
    month: &str,
) -> Result<RegisterEmployeePaymentResponse, UseCaseError> {
    RegisterEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .confirming_smaller_salary(true)
        .handle(&kit.member(granted), typed(kit, employee, kind, month))
        .await
}

fn typed(kit: &Kit, employee: Uuid, kind: &str, month: &str) -> RegisterEmployeePaymentRequest {
    RegisterEmployeePaymentRequest {
        retry: None,
        employee_id: employee,
        kind: Some(kind.to_string()),
        reference_month: Some(month.to_string()),
        amount: 250_000,
        days: (kind == "daily_wage").then(|| rust_decimal::Decimal::new(2, 0)),
        category_id: kit.category("Salários").id(),
        notes: None,
        due_on: Some(date("2026-10-05")),
        paid_from: None,
    }
}

/// What a Salário of October is answered without the yes, when its automatic one has a payment.
async fn asked(kit: &Kit, actor: &Actor, employee: Uuid) -> String {
    let answer = RegisterEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(actor, typed(kit, employee, "salary", "2026-10"))
        .await
        .map(|response| response.data.id());
    match answer {
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "salary_month_already_paid",
            message,
        })) => message,
        other => panic!("{other:?}"),
    }
}

async fn settle(kit: &Kit, title_id: Uuid, amount: i64) {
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
                amount,
                interest: 0,
                discount: 0,
                settled_on: date("2026-10-07"),
            },
        )
        .await
        .unwrap();
}

fn status(kit: &Kit, payment_id: Uuid) -> EmployeePaymentStatus {
    kit.store
        .state()
        .employee_payments
        .iter()
        .find(|payment| payment.id() == payment_id)
        .unwrap()
        .status()
}

fn title_live(kit: &Kit, title_id: Uuid) -> bool {
    kit.store
        .live_titles()
        .iter()
        .any(|title| title.id() == title_id)
}

fn replaced_events(kit: &Kit) -> Vec<ScheduledSalaryReplacedByManual> {
    kit.store
        .events()
        .iter()
        .filter(|event| event.event_type == ScheduledSalaryReplacedByManual::TYPE)
        .map(decode::<ScheduledSalaryReplacedByManual>)
        .collect()
}

#[tokio::test]
async fn a_manual_salary_cancels_the_unsettled_launch_of_its_month_in_its_own_commit() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let launch = launched(&kit, jose, "2026-10-01").await;
    let commits = kit.store.commits();
    let clerk_actions_before = kit.store.actions().len();

    let response = manual(&kit, jose, "salary", "2026-10").await.unwrap();

    assert_eq!(kit.store.commits(), commits + 1);
    assert_eq!(
        response.salary_duplicate,
        Some(SalaryDuplicate {
            reference_month: date("2026-10-01"),
            outcome: SalaryDuplicateOutcome::Canceled,
            canceled_payment_ids: vec![launch.payment_id],
        })
    );
    assert_eq!(
        status(&kit, launch.payment_id),
        EmployeePaymentStatus::Canceled
    );
    assert!(!title_live(&kit, launch.title_id));
    assert_eq!(
        status(&kit, response.data.id()),
        EmployeePaymentStatus::Registered
    );

    let actions = kit.store.actions()[clerk_actions_before..].to_vec();
    assert_eq!(actions[0].action, "finance.employee_payment.register");
    let cancel = &actions[1];
    assert_eq!(cancel.action, "finance.employee_payment.cancel");
    assert_eq!(cancel.entity_id, launch.payment_id);
    assert_eq!(cancel.actor, actions[0].actor);
    let after = cancel.after.as_ref().unwrap();
    assert_eq!(after["reason"], "replaced_by_manual");
    assert_eq!(
        after["manual_payment_id"],
        serde_json::json!(response.data.id())
    );
    assert_eq!(after["status"], "canceled");
    assert_eq!(cancel.before.as_ref().unwrap()["status"], "registered");
    assert_eq!(cancel.personal_fields, ["/notes", "/amount"]);
    assert_eq!(cancel.subject_ids, [jose]);

    assert_eq!(
        replaced_events(&kit),
        vec![ScheduledSalaryReplacedByManual {
            company_id: kit.company_id,
            launch_id: launch.launch_id,
            employee_payment_id: launch.payment_id,
            manual_payment_id: response.data.id(),
        }]
    );
}

#[tokio::test]
async fn a_clerk_without_employee_payment_read_sees_the_outcome_but_not_the_canceled_ids() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let launch = launched(&kit, jose, "2026-10-01").await;

    let response = manual_as(
        &kit,
        &["employee_payment:create"],
        jose,
        "salary",
        "2026-10",
    )
    .await
    .unwrap();

    assert_eq!(
        response.salary_duplicate,
        Some(SalaryDuplicate {
            reference_month: date("2026-10-01"),
            outcome: SalaryDuplicateOutcome::Canceled,
            canceled_payment_ids: vec![],
        })
    );
    assert_eq!(
        status(&kit, launch.payment_id),
        EmployeePaymentStatus::Canceled
    );
    assert_eq!(replaced_events(&kit).len(), 1);
}

/// #183, AC-18: to a person and to an integration key.
#[tokio::test]
async fn a_second_salary_of_a_month_already_paid_is_saved_only_when_confirmed() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let launch = launched(&kit, jose, "2026-10-01").await;
    let granted = ["employee_payment:create", "employee_payment:read"];
    let clerk = kit.member(&granted);
    let key = Actor::integration(
        None,
        Uuid::now_v7(),
        kit.company_id,
        granted.map(str::to_string).into(),
    );

    for (paid, question) in [
        (
            100_000,
            "O salário de 10/2026 já tem R$ 1.000,00 pagos e R$ 1.500,00 em aberto. Este pagamento seria mais um salário do mesmo mês.",
        ),
        (
            150_000,
            "O salário de 10/2026 já foi pago: R$ 2.500,00. Este pagamento seria mais um salário do mesmo mês.",
        ),
    ] {
        settle(&kit, launch.title_id, paid).await;
        let commits = kit.store.commits();
        for actor in [&clerk, &key] {
            assert_eq!(asked(&kit, actor, jose).await, question);
        }
        assert_eq!(kit.store.commits(), commits);
    }

    manual(&kit, jose, "salary", "2026-10").await.unwrap();
}

#[tokio::test]
async fn the_question_about_a_paid_month_hides_the_amounts_without_permission() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let launch = launched(&kit, jose, "2026-10-01").await;
    let clerk = kit.member(&["employee_payment:create"]);

    for paid in [100_000, 150_000] {
        settle(&kit, launch.title_id, paid).await;
        assert_eq!(
            asked(&kit, &clerk, jose).await,
            "O salário de 10/2026 já tem pagamento. Este pagamento seria mais um salário do mesmo mês."
        );
    }
}

#[tokio::test]
async fn a_confirmed_second_salary_cancels_nothing_and_warns() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let launch = launched(&kit, jose, "2026-10-01").await;
    settle(&kit, launch.title_id, 1_000).await;

    let response = manual(&kit, jose, "salary", "2026-10").await.unwrap();

    assert_eq!(
        response.salary_duplicate,
        Some(SalaryDuplicate {
            reference_month: date("2026-10-01"),
            outcome: SalaryDuplicateOutcome::Warning,
            canceled_payment_ids: vec![],
        })
    );
    assert_eq!(
        status(&kit, launch.payment_id),
        EmployeePaymentStatus::Registered
    );
    assert!(title_live(&kit, launch.title_id));
    assert!(replaced_events(&kit).is_empty());
}

#[tokio::test]
async fn canceled_wins_when_the_month_has_a_settled_and_an_unsettled_launch() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let settled = launched(&kit, jose, "2026-10-01").await;
    let from_before_the_refusal = kit.store.state().employee_payments.pop().unwrap();
    let open = launched(&kit, jose, "2026-10-01").await;
    kit.store
        .state()
        .employee_payments
        .push(from_before_the_refusal);
    settle(&kit, settled.title_id, 250_000).await;

    let response = manual(&kit, jose, "salary", "2026-10").await.unwrap();

    let duplicate = response.salary_duplicate.unwrap();
    assert_eq!(duplicate.outcome, SalaryDuplicateOutcome::Canceled);
    assert_eq!(duplicate.canceled_payment_ids, vec![open.payment_id]);
    assert_eq!(
        status(&kit, settled.payment_id),
        EmployeePaymentStatus::Registered
    );
}

#[tokio::test]
async fn other_kinds_months_or_employees_leave_the_launch_alone() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let maria = kit.employee("Maria");
    let launch = launched(&kit, jose, "2026-10-01").await;

    for response in [
        manual(&kit, jose, "advance", "2026-10").await.unwrap(),
        manual(&kit, jose, "daily_wage", "2026-10").await.unwrap(),
        manual(&kit, jose, "salary", "2026-11").await.unwrap(),
        manual(&kit, maria, "salary", "2026-10").await.unwrap(),
    ] {
        assert_eq!(response.salary_duplicate, None);
    }
    assert_eq!(
        status(&kit, launch.payment_id),
        EmployeePaymentStatus::Registered
    );
    assert!(title_live(&kit, launch.title_id));
    assert!(replaced_events(&kit).is_empty());
}

#[tokio::test]
async fn a_second_manual_salary_finds_nothing_left_to_replace() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    launched(&kit, jose, "2026-10-01").await;
    manual(&kit, jose, "salary", "2026-10").await.unwrap();

    let second = manual(&kit, jose, "salary", "2026-10").await.unwrap();

    assert_eq!(second.salary_duplicate, None);
    assert_eq!(replaced_events(&kit).len(), 1);
}

#[tokio::test]
async fn a_launch_is_refused_while_another_automatic_salary_of_its_month_has_a_payment() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let old = launched(&kit, jose, "2026-10-01").await;
    settle(&kit, old.title_id, 1_000).await;
    let payments = kit.store.state().employee_payments.len();

    let refused = launch(&kit, jose, "2026-10-01").await.unwrap();

    assert_eq!(
        refused,
        RegisterScheduledSalaryOutcome::Rejected {
            code: "another_salary_paid".to_string()
        }
    );
    assert_eq!(kit.store.state().employee_payments.len(), payments);
    kit.store.close_month(kit.company_id, date("2026-10-01"));
    assert_eq!(
        launch(&kit, jose, "2026-10-01").await.unwrap(),
        RegisterScheduledSalaryOutcome::Rejected {
            code: "period_closed".to_string()
        }
    );
    kit.store.seed(|state| state.month_closes.clear());
    launched(&kit, jose, "2026-11-01").await;
    launched(&kit, kit.employee("Maria"), "2026-10-01").await;
}

#[tokio::test]
async fn a_launch_is_refused_while_a_manual_salary_of_its_month_is_registered() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let manual_payment = manual(&kit, jose, "salary", "2026-10").await.unwrap().data;
    let payments = kit.store.state().employee_payments.len();
    let titles = kit.store.titles().len();

    let outcome = launch(&kit, jose, "2026-10-01").await.unwrap();

    assert_eq!(
        outcome,
        RegisterScheduledSalaryOutcome::Rejected {
            code: "paid_by_hand".to_string()
        }
    );
    assert_eq!(kit.store.state().employee_payments.len(), payments);
    assert_eq!(kit.store.titles().len(), titles);
    let rejected: Vec<ScheduledSalaryRejected> = kit
        .store
        .events()
        .iter()
        .filter(|event| event.event_type == ScheduledSalaryRejected::TYPE)
        .map(decode::<ScheduledSalaryRejected>)
        .collect();
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].code, "paid_by_hand");

    let manual_canceled = {
        let mut state = kit.store.state();
        let slot = state
            .employee_payments
            .iter_mut()
            .find(|payment| payment.id() == manual_payment.id())
            .unwrap();
        slot.cancel().unwrap();
        slot.id()
    };
    assert_eq!(
        status(&kit, manual_canceled),
        EmployeePaymentStatus::Canceled
    );
    assert!(matches!(
        launch(&kit, jose, "2026-10-01").await.unwrap(),
        RegisterScheduledSalaryOutcome::Registered { .. }
    ));
}

#[tokio::test]
async fn a_month_that_changed_before_the_lock_is_decided_again() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let launch = launched(&kit, jose, "2026-10-01").await;
    kit.store.state().salary_month_conflicts = 2;

    let response = manual(&kit, jose, "salary", "2026-10").await.unwrap();

    assert_eq!(
        response.salary_duplicate.unwrap().canceled_payment_ids,
        vec![launch.payment_id]
    );
    assert_eq!(replaced_events(&kit).len(), 1);
}

#[tokio::test]
async fn after_three_rounds_the_clerk_gets_a_conflict_and_nothing_is_saved() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let launch = launched(&kit, jose, "2026-10-01").await;
    let commits = kit.store.commits();
    let payments = kit.store.state().employee_payments.len();
    kit.store.state().salary_month_conflicts = 3;

    let result = manual(&kit, jose, "salary", "2026-10").await;

    assert!(
        matches!(
            &result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(code))) if code == "finance.contention"
        ),
        "{:?}",
        result.as_ref().err()
    );
    assert_eq!(kit.store.commits(), commits);
    assert_eq!(
        status(&kit, launch.payment_id),
        EmployeePaymentStatus::Registered
    );
    assert_eq!(kit.store.state().employee_payments.len(), payments);
}

#[tokio::test]
async fn a_launch_is_decided_again_when_its_month_changed_before_the_lock() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    kit.store.state().salary_month_conflicts = 1;

    let outcome = launch(&kit, jose, "2026-10-01").await.unwrap();

    assert!(matches!(
        outcome,
        RegisterScheduledSalaryOutcome::Registered { .. }
    ));
    assert_eq!(kit.store.state().salary_month_conflicts, 0);
}
