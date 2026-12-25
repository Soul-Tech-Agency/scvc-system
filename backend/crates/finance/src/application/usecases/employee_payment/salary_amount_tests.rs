//! ADR 0015 C1-S3 with the fakes: a raise reaches a launched month's payment and payable.

use shared_kernel::events::{
    Event, InboxEntry, ScheduledSalaryAmountChangeRefused, ScheduledSalaryAmountChanged,
};
use uuid::Uuid;

use super::scheduled_salary::{
    ChangeScheduledSalaryAmountOutcome, ChangeScheduledSalaryAmountRequest,
    ChangeScheduledSalaryAmountUseCase, RegisterScheduledSalaryOutcome,
    RegisterScheduledSalaryRequest, RegisterScheduledSalaryUseCase,
};
use crate::application::usecases::employee_payment::cancel::{
    CancelEmployeePaymentRequest, CancelEmployeePaymentUseCase,
};
use crate::application::usecases::employee_payment::tests::recorded;
use crate::application::usecases::fixtures::{Kit, date, decode, inbox};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};

struct Launched {
    launch_id: Uuid,
    payment_id: Uuid,
    title_id: Uuid,
}

async fn launched(kit: &Kit, employee: Uuid) -> Launched {
    let launch_id = Uuid::now_v7();
    let outcome = RegisterScheduledSalaryUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.system(),
            RegisterScheduledSalaryRequest {
                launch_id,
                partner_id: employee,
                reference_month: date("2026-11-01"),
                amount: 250_000,
                due_on: date("2026-11-07"),
                category_id: kit.category("Salários").id(),
                inbox: inbox("finance.EmployeeSalaryLaunchRequested"),
            },
        )
        .await
        .unwrap();
    let RegisterScheduledSalaryOutcome::Registered {
        employee_payment_id,
        title_id,
    } = outcome
    else {
        panic!("{outcome:?}");
    };
    Launched {
        launch_id,
        payment_id: employee_payment_id,
        title_id,
    }
}

fn request(launch_id: Uuid, change_id: Uuid, amount: i64) -> ChangeScheduledSalaryAmountRequest {
    ChangeScheduledSalaryAmountRequest {
        launch_id,
        change_id,
        amount,
        inbox: InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "finance.EmployeeSalaryLaunchAmountChanged",
        },
    }
}

async fn change(
    kit: &Kit,
    request: ChangeScheduledSalaryAmountRequest,
) -> ChangeScheduledSalaryAmountOutcome {
    ChangeScheduledSalaryAmountUseCase::new(kit.repositories.clone())
        .handle(&kit.system(), request)
        .await
        .unwrap()
}

fn amounts(kit: &Kit, launched: &Launched) -> (i64, i64) {
    let state = kit.store.state();
    let payment = state
        .employee_payments
        .iter()
        .find(|payment| payment.id() == launched.payment_id)
        .unwrap()
        .amount();
    let title = state
        .titles
        .iter()
        .find(|title| title.id() == launched.title_id)
        .unwrap()
        .amount();
    (payment, title)
}

fn refused(kit: &Kit) -> Vec<ScheduledSalaryAmountChangeRefused> {
    kit.store
        .events()
        .iter()
        .filter(|event| event.event_type == ScheduledSalaryAmountChangeRefused::TYPE)
        .map(decode::<ScheduledSalaryAmountChangeRefused>)
        .collect()
}

fn changed(kit: &Kit) -> Vec<ScheduledSalaryAmountChanged> {
    kit.store
        .events()
        .iter()
        .filter(|event| event.event_type == ScheduledSalaryAmountChanged::TYPE)
        .map(decode::<ScheduledSalaryAmountChanged>)
        .collect()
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
                settled_on: date("2026-11-05"),
            },
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn an_unsettled_launch_takes_the_new_amount_on_its_payment_and_payable() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let launch = launched(&kit, jose).await;
    let change_id = Uuid::now_v7();

    let outcome = change(&kit, request(launch.launch_id, change_id, 380_000)).await;

    assert_eq!(outcome, ChangeScheduledSalaryAmountOutcome::Changed);
    assert_eq!(amounts(&kit, &launch), (380_000, 380_000));
    assert_eq!(
        changed(&kit),
        vec![ScheduledSalaryAmountChanged {
            company_id: kit.company_id,
            launch_id: launch.launch_id,
            change_id,
            amount: 380_000,
        }]
    );
    let action = kit
        .store
        .actions()
        .into_iter()
        .find(|action| action.action == "finance.employee_payment.salary_amount_change")
        .unwrap();
    assert_eq!(action.entity_id, launch.payment_id);
    assert_eq!(action.before.as_ref().unwrap()["amount"], 250_000);
    let after = action.after.as_ref().unwrap();
    assert_eq!(after["amount"], 380_000);
    assert_eq!(after["launch_id"], serde_json::json!(launch.launch_id));
    assert_eq!(after["change_id"], serde_json::json!(change_id));
    assert_eq!(action.personal_fields, ["/amount"]);
    assert_eq!(action.subject_ids, [jose]);
    assert_eq!(
        action.read_permission.as_deref(),
        Some("employee_payment:read")
    );
    assert_eq!(action.actor, shared_kernel::CallerKind::System);
}

#[tokio::test]
async fn a_partial_settlement_refuses_the_change() {
    let kit = Kit::new();
    let launch = launched(&kit, kit.employee("José")).await;
    settle(&kit, launch.title_id, 1_000).await;

    let outcome = change(&kit, request(launch.launch_id, Uuid::now_v7(), 380_000)).await;

    assert_eq!(
        outcome,
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "title_has_settlements".to_string()
        }
    );
    assert_eq!(amounts(&kit, &launch), (250_000, 250_000));
    assert_eq!(refused(&kit)[0].code, "title_has_settlements");
    assert!(changed(&kit).is_empty());
}

#[tokio::test]
async fn a_canceled_launch_or_an_unknown_one_is_refused() {
    let kit = Kit::new();
    let launch = launched(&kit, kit.employee("José")).await;
    CancelEmployeePaymentUseCase::new(kit.repositories.clone())
        .handle(
            &kit.owner(),
            CancelEmployeePaymentRequest {
                id: launch.payment_id,
            },
        )
        .await
        .unwrap();

    let canceled = change(&kit, request(launch.launch_id, Uuid::now_v7(), 380_000)).await;
    let unknown = change(&kit, request(Uuid::now_v7(), Uuid::now_v7(), 380_000)).await;

    assert_eq!(
        canceled,
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "payment_canceled".to_string()
        }
    );
    assert_eq!(
        unknown,
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "not_found".to_string()
        }
    );
    assert_eq!(amounts(&kit, &launch), (250_000, 250_000));
}

#[tokio::test]
async fn a_manual_payment_of_the_same_employee_and_month_is_never_touched() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let manual = recorded(&kit, jose, "salary", "2026-11", 250_000).await;
    let launch = Uuid::now_v7();

    let outcome = change(&kit, request(launch, Uuid::now_v7(), 380_000)).await;
    let by_payment_id = change(&kit, request(manual.id(), Uuid::now_v7(), 380_000)).await;

    for outcome in [outcome, by_payment_id] {
        assert_eq!(
            outcome,
            ChangeScheduledSalaryAmountOutcome::Refused {
                code: "not_found".to_string()
            }
        );
    }
    let state = kit.store.state();
    assert_eq!(state.employee_payments[0].amount(), 250_000);
    assert!(state.titles.iter().all(|title| title.amount() == 250_000));
}

#[tokio::test]
async fn the_same_event_twice_changes_once_and_the_same_amount_answers_changed() {
    let kit = Kit::new();
    let launch = launched(&kit, kit.employee("José")).await;
    let first = request(launch.launch_id, Uuid::now_v7(), 380_000);
    let again = ChangeScheduledSalaryAmountRequest {
        inbox: first.inbox,
        ..request(launch.launch_id, first.change_id, 380_000)
    };

    assert_eq!(
        change(&kit, first).await,
        ChangeScheduledSalaryAmountOutcome::Changed
    );
    let version = kit.store.state().employee_payments[0].version();
    assert_eq!(
        change(&kit, again).await,
        ChangeScheduledSalaryAmountOutcome::Duplicate
    );
    assert_eq!(
        change(&kit, request(launch.launch_id, Uuid::now_v7(), 380_000)).await,
        ChangeScheduledSalaryAmountOutcome::Changed
    );

    assert_eq!(kit.store.state().employee_payments[0].version(), version);
    assert_eq!(amounts(&kit, &launch), (380_000, 380_000));
    assert_eq!(changed(&kit).len(), 2);
    assert_eq!(
        kit.store
            .actions()
            .iter()
            .filter(|action| action.action == "finance.employee_payment.salary_amount_change")
            .count(),
        1
    );
}
