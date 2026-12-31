//! A month of the new record while the person's old record still has it in finance.

use super::*;
use crate::application::usecases::employee::SalaryPorts;
use crate::application::usecases::employee::change_kind::{
    ChangeEmployeeKindRequest, ChangeEmployeeKindUseCase,
};

const WAITING: &str = "waiting_cancellation";

/// Cassio, with November launched, becomes a contractor from 01/11 on, on 20/11.
async fn changed(kit: &Kit, cassio: &Employee) -> Employee {
    ChangeEmployeeKindUseCase::new(
        kit.world.store.clone(),
        kit.world.store.clone(),
        Arc::new(kit.world.partners()),
        Arc::new(kit.world.memberships()),
        SalaryPorts {
            ledger: kit.world.store.clone(),
            finance: Arc::new(kit.world.finance().salary_paid(
                kit.world.company_id,
                kit.world.cassio_partner,
                date("2026-11-01"),
            )),
            clock: clock("2026-11-20"),
        },
    )
    .handle(
        &kit.actor(),
        ChangeEmployeeKindRequest {
            id: cassio.id(),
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

/// How many times finance was asked for the employee's November.
fn asked(kit: &Kit, employee: &Employee) -> usize {
    let launch_id = serde_json::json!(november(kit, employee).id());
    kit.world
        .store
        .events_of("EmployeeSalaryLaunchRequested")
        .iter()
        .filter(|event| event.payload["launch_id"] == launch_id)
        .count()
}

fn held(code: &str) -> (SalaryLaunchStatus, Option<String>) {
    (Rejected, Some(code.to_string()))
}

#[tokio::test]
async fn the_month_is_asked_only_when_finance_confirms_the_old_cancellation() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;

    let contractor = changed(&kit, &cassio).await;

    let old = november(&kit, &cassio);
    assert_eq!(old.status(), Withdrawing);
    assert_eq!(situation(&kit, &contractor), held(WAITING));
    assert_eq!(asked(&kit, &contractor), 0);

    kit.answer(LedgerCommand::Canceled {
        launch_id: old.id(),
    })
    .await;

    assert_eq!(november(&kit, &contractor).status(), Requested);
    assert_eq!(asked(&kit, &contractor), 1);
}

#[tokio::test]
async fn an_old_month_paid_before_its_cancellation_is_kept_and_the_new_one_never_asked() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;
    let contractor = changed(&kit, &cassio).await;

    kit.answer(LedgerCommand::CancelRefused {
        launch_id: november(&kit, &cassio).id(),
        code: "title_has_settlements".to_string(),
    })
    .await;
    kit.job("2026-11-22").await;

    assert_eq!(november(&kit, &cassio).status(), Kept);
    assert_eq!(situation(&kit, &contractor), held("another_salary_paid"));
    assert_eq!(asked(&kit, &contractor), 0);
}

#[tokio::test]
async fn a_change_before_the_old_month_was_registered_waits_for_its_cancellation_too() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    let contractor = changed(&kit, &cassio).await;
    assert!(november(&kit, &cassio).awaits_withdrawal());
    assert_eq!(situation(&kit, &contractor), held(WAITING));

    let launch_id = november(&kit, &cassio).id();
    kit.answer(LedgerCommand::Registered {
        launch_id,
        employee_payment_id: Uuid::now_v7(),
        title_id: Uuid::now_v7(),
    })
    .await;
    assert_eq!(november(&kit, &cassio).status(), Withdrawing);
    assert_eq!(situation(&kit, &contractor), held(WAITING));

    kit.answer(LedgerCommand::Canceled { launch_id }).await;
    assert_eq!(november(&kit, &contractor).status(), Requested);
}

#[tokio::test]
async fn an_old_month_finance_never_registered_frees_the_new_one() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    let contractor = changed(&kit, &cassio).await;

    kit.answer(LedgerCommand::Rejected {
        launch_id: november(&kit, &cassio).id(),
        code: "not_found".to_string(),
    })
    .await;

    assert_eq!(november(&kit, &cassio).status(), Withdrawn);
    assert_eq!(november(&kit, &contractor).status(), Requested);
}

#[tokio::test]
async fn a_cancellation_without_an_answer_is_sent_again_daily_and_the_month_keeps_waiting() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;
    let contractor = changed(&kit, &cassio).await;
    kit.register_all().await;

    for (day, sent) in [("2026-11-21", 2), ("2026-11-22", 3)] {
        assert_eq!(kit.job(day).await.retried, 1, "{day}");
        assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), sent, "{day}");
        assert_eq!(situation(&kit, &contractor), held(WAITING), "{day}");
    }

    assert_eq!(asked(&kit, &contractor), 0);
}

#[tokio::test]
async fn a_cancellation_refused_by_a_closed_month_is_no_answer() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;
    let contractor = changed(&kit, &cassio).await;
    kit.register_all().await;
    let launch_id = november(&kit, &cassio).id();

    for (day, sent) in [("2026-11-21", 2), ("2026-11-22", 3)] {
        kit.answer(LedgerCommand::CancelRefused {
            launch_id,
            code: "period_closed".to_string(),
        })
        .await;
        assert_eq!(november(&kit, &cassio).status(), Withdrawing);
        kit.job(day).await;
        assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), sent, "{day}");
        assert_eq!(situation(&kit, &contractor), held(WAITING), "{day}");
        assert_eq!(asked(&kit, &contractor), 0, "{day}");
    }

    kit.answer(LedgerCommand::Canceled { launch_id }).await;

    assert_eq!(november(&kit, &cassio).status(), Withdrawn);
    assert_eq!(november(&kit, &contractor).status(), Requested);
    assert_eq!(asked(&kit, &contractor), 1);
}

#[tokio::test]
async fn a_cancellation_held_by_a_closed_month_frees_the_new_month_once_after_the_reopen() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;
    let contractor = changed(&kit, &cassio).await;
    kit.register_all().await;
    let launch_id = november(&kit, &cassio).id();

    kit.answer(LedgerCommand::CancelRefused {
        launch_id,
        code: "period_closed".to_string(),
    })
    .await;
    assert!(november(&kit, &cassio).is_held());
    assert_eq!(situation(&kit, &contractor), held(WAITING));
    let sent = kit.count("EmployeeSalaryLaunchWithdrawn");

    assert_eq!(kit.job("2026-11-21").await.retried, 1);
    assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), sent + 1);
    assert_eq!(asked(&kit, &contractor), 0);

    for _ in 0..2 {
        kit.answer(LedgerCommand::Canceled { launch_id }).await;
    }
    assert_eq!(november(&kit, &cassio).status(), Withdrawn);
    assert_eq!(november(&kit, &contractor).status(), Requested);
    kit.register_all().await;
    kit.job("2026-11-22").await;

    assert_eq!(november(&kit, &contractor).status(), Launched);
    assert_eq!(asked(&kit, &contractor), 1);
    assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), sent + 1);
}

#[tokio::test]
async fn a_person_rehired_while_the_old_month_is_being_canceled_waits_too() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;
    kit.terminate("2026-11-10", &cassio, "2026-10-31").await;

    let rehired = kit
        .register("2026-11-10", kit.registered(300_000, "2026-11-05"))
        .await;

    assert_eq!(situation(&kit, &rehired), held(WAITING));
    kit.answer(LedgerCommand::Canceled {
        launch_id: november(&kit, &cassio).id(),
    })
    .await;
    assert_eq!(november(&kit, &rehired).status(), Requested);
}

const OTHER_RECORD: &str = "other_record_salary";

/// Cassio, dismissed on 10/11 with November launched (and paid, when `paid`), is hired again on
/// 20/11.
async fn rehired_in_the_month(kit: &Kit, paid: bool) -> (Employee, Employee) {
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;
    kit.terminate("2026-11-10", &cassio, "2026-11-10").await;
    if paid {
        kit.answer(LedgerCommand::Settled {
            launch_id: november(kit, &cassio).id(),
            today: date("2026-11-12"),
            paid: std::collections::BTreeSet::new(),
        })
        .await;
    }
    let rehired = RegisterEmployeeUseCase::new(
        kit.world.store.clone(),
        Arc::new(kit.world.partners()),
        Arc::new(kit.world.memberships()),
        SalaryPorts {
            ledger: kit.world.store.clone(),
            finance: Arc::new(november_in_finance(kit)),
            clock: clock("2026-11-20"),
        },
    )
    .handle(&kit.actor(), kit.registered(300_000, "2026-11-20"))
    .await
    .unwrap()
    .data;
    assert_eq!(november(kit, &cassio).status(), Launched);
    (cassio, rehired)
}

fn november_in_finance(
    kit: &Kit,
) -> crate::application::ports::fakes::finance_directory::FakeFinanceDirectory {
    kit.world.finance().salary_paid(
        kit.world.company_id,
        kit.world.cassio_partner,
        date("2026-11-01"),
    )
}

#[tokio::test]
async fn a_rehire_in_the_month_of_the_old_salary_shows_it_as_not_launched() {
    for paid in [false, true] {
        let kit = Kit::new();
        let (_, rehired) = rehired_in_the_month(&kit, paid).await;

        kit.job_with("2026-11-22", november_in_finance(&kit)).await;

        assert_eq!(situation(&kit, &rehired), held(OTHER_RECORD), "{paid}");
        assert_eq!(asked(&kit, &rehired), 0, "{paid}");
    }
}

#[tokio::test]
async fn the_rehires_month_is_asked_when_the_old_salary_is_canceled_in_finance() {
    let kit = Kit::new();
    let (_, rehired) = rehired_in_the_month(&kit, false).await;

    kit.job("2026-11-22").await;

    assert_eq!(november(&kit, &rehired).status(), Requested);
}

#[tokio::test]
async fn the_rehires_month_is_asked_when_the_old_salary_is_replaced_or_withdrawn() {
    let kit = Kit::new();
    let (cassio, rehired) = rehired_in_the_month(&kit, false).await;
    kit.answer(LedgerCommand::ReplacedByManual {
        launch_id: november(&kit, &cassio).id(),
    })
    .await;
    assert_eq!(november(&kit, &rehired).status(), Requested);

    let kit = Kit::new();
    let (cassio, rehired) = rehired_in_the_month(&kit, false).await;
    kit.terminate("2026-11-21", &cassio, "2026-10-31").await;
    assert_eq!(november(&kit, &cassio).status(), Withdrawing);
    kit.answer(LedgerCommand::Canceled {
        launch_id: november(&kit, &cassio).id(),
    })
    .await;
    assert_eq!(november(&kit, &rehired).status(), Requested);
}

async fn registered(kit: &Kit, employee: &Employee) {
    kit.answer(LedgerCommand::Registered {
        launch_id: november(kit, employee).id(),
        employee_payment_id: Uuid::now_v7(),
        title_id: Uuid::now_v7(),
    })
    .await;
}

async fn refused(kit: &Kit, employee: &Employee, code: &str) {
    kit.answer(LedgerCommand::Rejected {
        launch_id: november(kit, employee).id(),
        code: code.to_string(),
    })
    .await;
}

#[tokio::test]
async fn two_records_refused_by_a_closed_month_end_with_one_salary_after_the_reopen() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    refused(&kit, &cassio, "period_closed").await;
    kit.terminate("2026-11-10", &cassio, "2026-11-10").await;
    let rehired = kit
        .register("2026-11-20", kit.registered(300_000, "2026-11-20"))
        .await;
    refused(&kit, &rehired, "period_closed").await;

    kit.job("2026-11-22").await;
    assert_eq!(november(&kit, &cassio).status(), Requested);
    assert_eq!(november(&kit, &rehired).status(), Requested);
    refused(&kit, &rehired, OTHER_RECORD).await;
    registered(&kit, &cassio).await;
    kit.job_with("2026-11-23", november_in_finance(&kit)).await;

    assert_eq!(november(&kit, &cassio).status(), Launched);
    assert_eq!(situation(&kit, &rehired), held(OTHER_RECORD));
    assert_eq!(asked(&kit, &rehired), 2, "the hire and the reopen");
}

#[tokio::test]
async fn a_rehire_before_finance_answers_is_asked_once_more_when_the_old_salary_is_canceled() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.terminate("2026-11-10", &cassio, "2026-11-10").await;
    let rehired = kit
        .register("2026-11-20", kit.registered(300_000, "2026-11-20"))
        .await;
    registered(&kit, &cassio).await;
    refused(&kit, &rehired, OTHER_RECORD).await;
    assert_eq!(november(&kit, &cassio).status(), Launched);
    assert_eq!(situation(&kit, &rehired), held(OTHER_RECORD));
    assert_eq!(asked(&kit, &rehired), 1);

    kit.terminate("2026-11-21", &cassio, "2026-10-31").await;
    for _ in 0..2 {
        kit.answer(LedgerCommand::Canceled {
            launch_id: november(&kit, &cassio).id(),
        })
        .await;
    }

    assert_eq!(november(&kit, &rehired).status(), Requested);
    assert_eq!(asked(&kit, &rehired), 2);
}
