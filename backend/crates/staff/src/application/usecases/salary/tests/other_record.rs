//! A month of the new record while the person's old record still has it in finance.

use super::*;
use crate::application::usecases::employee::SalaryPorts;
use crate::application::usecases::employee::change_kind::{
    ChangeEmployeeKindRequest, ChangeEmployeeKindUseCase,
};

const WAITING: &str = "waiting_cancellation";

/// Carlos, with November launched, becomes a contractor from 01/11 on, on 20/11.
async fn changed(kit: &Kit, carlos: &Employee) -> Employee {
    ChangeEmployeeKindUseCase::new(
        kit.world.store.clone(),
        kit.world.store.clone(),
        Arc::new(kit.world.partners()),
        Arc::new(kit.world.memberships()),
        SalaryPorts {
            ledger: kit.world.store.clone(),
            finance: Arc::new(kit.world.finance().salary_paid(
                kit.world.company_id,
                kit.world.carlos_partner,
                date("2026-11-01"),
            )),
            clock: clock("2026-11-20"),
        },
    )
    .handle(
        &kit.actor(),
        ChangeEmployeeKindRequest {
            id: carlos.id(),
            kind: Some("contractor".to_string()),
            starts_on: Some(date("2026-11-01")),
            salary: Some(300_000),
            pay_day: Some(10),
            salary_category_id: Some(kit.world.salary_category),
            previous_month_paid: None,
        },
    )
    .await
    .unwrap()
    .data
}

fn november(kit: &Kit, employee: &Employee) -> SalaryLaunch {
    kit.world
        .store
        .launches()
        .into_iter()
        .rev()
        .find(|launch| {
            launch.employee_id() == employee.id() && launch.reference_month().label() == "2026-11"
        })
        .unwrap()
}

fn situation(kit: &Kit, employee: &Employee) -> (SalaryLaunchStatus, Option<String>) {
    let launch = november(kit, employee);
    let code = launch.rejection_code().map(str::to_string);
    (launch.status(), code)
}

fn held(code: &str) -> (SalaryLaunchStatus, Option<String>) {
    (Rejected, Some(code.to_string()))
}

#[tokio::test]
async fn the_month_is_asked_only_when_finance_confirms_the_old_cancellation() {
    let kit = Kit::new();
    let carlos = kit.carlos("2026-11-04").await;
    kit.register_all().await;
    let asked = kit.count("EmployeeSalaryLaunchRequested");

    let contractor = changed(&kit, &carlos).await;

    let old = november(&kit, &carlos);
    assert_eq!(old.status(), Withdrawing);
    assert_eq!(situation(&kit, &contractor), held(WAITING));
    assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), asked);

    kit.answer(LedgerCommand::Canceled {
        launch_id: old.id(),
    })
    .await;

    assert_eq!(november(&kit, &contractor).status(), Requested);
    let requests = kit.world.store.events_of("EmployeeSalaryLaunchRequested");
    assert_eq!(requests.len(), asked + 1);
    assert_eq!(
        requests.last().unwrap().payload["launch_id"],
        serde_json::json!(november(&kit, &contractor).id())
    );
}

#[tokio::test]
async fn an_old_month_paid_before_its_cancellation_is_kept_and_the_new_one_never_asked() {
    let kit = Kit::new();
    let carlos = kit.carlos("2026-11-04").await;
    kit.register_all().await;
    let asked = kit.count("EmployeeSalaryLaunchRequested");
    let contractor = changed(&kit, &carlos).await;

    kit.answer(LedgerCommand::CancelRefused {
        launch_id: november(&kit, &carlos).id(),
        code: "title_has_settlements".to_string(),
    })
    .await;
    kit.job("2026-11-22").await;

    assert_eq!(november(&kit, &carlos).status(), Kept);
    assert_eq!(situation(&kit, &contractor), held("another_salary_paid"));
    assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), asked);
}

#[tokio::test]
async fn a_change_before_the_old_month_was_registered_waits_for_its_cancellation_too() {
    let kit = Kit::new();
    let carlos = kit.carlos("2026-11-04").await;
    let contractor = changed(&kit, &carlos).await;
    assert!(november(&kit, &carlos).awaits_withdrawal());
    assert_eq!(situation(&kit, &contractor), held(WAITING));

    let launch_id = november(&kit, &carlos).id();
    kit.answer(LedgerCommand::Registered {
        launch_id,
        employee_payment_id: Uuid::now_v7(),
        title_id: Uuid::now_v7(),
    })
    .await;
    assert_eq!(november(&kit, &carlos).status(), Withdrawing);
    assert_eq!(situation(&kit, &contractor), held(WAITING));

    kit.answer(LedgerCommand::Canceled { launch_id }).await;
    assert_eq!(november(&kit, &contractor).status(), Requested);
}

#[tokio::test]
async fn an_old_month_finance_never_registered_frees_the_new_one() {
    let kit = Kit::new();
    let carlos = kit.carlos("2026-11-04").await;
    let contractor = changed(&kit, &carlos).await;

    kit.answer(LedgerCommand::Rejected {
        launch_id: november(&kit, &carlos).id(),
        code: "not_found".to_string(),
    })
    .await;

    assert_eq!(november(&kit, &carlos).status(), Withdrawn);
    assert_eq!(november(&kit, &contractor).status(), Requested);
}

#[tokio::test]
async fn a_cancellation_without_an_answer_is_sent_again_daily_and_the_month_keeps_waiting() {
    let kit = Kit::new();
    let carlos = kit.carlos("2026-11-04").await;
    kit.register_all().await;
    let asked = kit.count("EmployeeSalaryLaunchRequested");
    let contractor = changed(&kit, &carlos).await;

    for (day, sent) in [("2026-11-21", 2), ("2026-11-22", 3)] {
        assert_eq!(kit.job(day).await.retried, 1, "{day}");
        assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), sent, "{day}");
        assert_eq!(situation(&kit, &contractor), held(WAITING), "{day}");
    }

    assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), asked);
}

#[tokio::test]
async fn a_cancellation_refused_by_a_closed_month_is_no_answer() {
    let kit = Kit::new();
    let carlos = kit.carlos("2026-11-04").await;
    kit.register_all().await;
    let asked = kit.count("EmployeeSalaryLaunchRequested");
    let contractor = changed(&kit, &carlos).await;
    let launch_id = november(&kit, &carlos).id();

    for (day, sent) in [("2026-11-21", 2), ("2026-11-22", 3)] {
        kit.answer(LedgerCommand::CancelRefused {
            launch_id,
            code: "period_closed".to_string(),
        })
        .await;
        assert_eq!(november(&kit, &carlos).status(), Withdrawing);
        kit.job(day).await;
        assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), sent, "{day}");
        assert_eq!(situation(&kit, &contractor), held(WAITING), "{day}");
        assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), asked, "{day}");
    }

    kit.answer(LedgerCommand::Canceled { launch_id }).await;

    assert_eq!(november(&kit, &carlos).status(), Withdrawn);
    assert_eq!(november(&kit, &contractor).status(), Requested);
    assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), asked + 1);
}

#[tokio::test]
async fn a_person_rehired_while_the_old_month_is_being_canceled_waits_too() {
    let kit = Kit::new();
    let carlos = kit.carlos("2026-11-04").await;
    kit.register_all().await;
    kit.terminate("2026-11-10", &carlos, "2026-10-31").await;

    let rehired = kit
        .register("2026-11-10", kit.registered(300_000, "2026-11-05"))
        .await;

    assert_eq!(situation(&kit, &rehired), held(WAITING));
    kit.answer(LedgerCommand::Canceled {
        launch_id: november(&kit, &carlos).id(),
    })
    .await;
    assert_eq!(november(&kit, &rehired).status(), Requested);
}
