//! Stopping and resuming the launches (FOL F7).

use super::*;
use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
use crate::application::ports::finance_directory::DirectoryPaidSalary;
use crate::application::usecases::employee::SalaryPorts;
use crate::application::usecases::salary::launches::{
    ListSalaryLaunchesRequest, ListSalaryLaunchesUseCase,
};
use crate::application::usecases::salary::resume::{
    ResumeSalaryLaunchesRequest, ResumeSalaryLaunchesResponse, ResumeSalaryLaunchesUseCase,
};
use crate::application::usecases::salary::stop::{
    StopSalaryLaunchesRequest, StopSalaryLaunchesResponse, StopSalaryLaunchesUseCase,
};
use crate::enterprise::value_objects::month::Month;

async fn launched() -> (Kit, Employee) {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;
    (kit, cassio)
}

fn ports(kit: &Kit, day: &str, finance: FakeFinanceDirectory) -> SalaryPorts {
    SalaryPorts {
        ledger: kit.world.store.clone(),
        finance: Arc::new(finance),
        clock: clock(day),
    }
}

fn request(employee: &Employee, month: &str, only_this_month: bool) -> StopSalaryLaunchesRequest {
    StopSalaryLaunchesRequest {
        employee_id: employee.id(),
        month: Some(month.to_string()),
        only_this_month,
        reason: Some("Afastado".to_string()),
    }
}

async fn stop_as(
    kit: &Kit,
    actor: &Actor,
    finance: FakeFinanceDirectory,
    request: StopSalaryLaunchesRequest,
) -> Result<StopSalaryLaunchesResponse, UseCaseError> {
    StopSalaryLaunchesUseCase::new(kit.world.store.clone(), ports(kit, "2026-11-10", finance))
        .handle(actor, request)
        .await
}

async fn stop(
    kit: &Kit,
    employee: &Employee,
    month: &str,
    only_this_month: bool,
) -> Result<StopSalaryLaunchesResponse, UseCaseError> {
    stop_as(
        kit,
        &kit.actor(),
        kit.world.finance(),
        request(employee, month, only_this_month),
    )
    .await
}

async fn resume(
    kit: &Kit,
    day: &str,
    employee: &Employee,
    month: &str,
) -> Result<ResumeSalaryLaunchesResponse, UseCaseError> {
    ResumeSalaryLaunchesUseCase::new(
        kit.world.store.clone(),
        ports(kit, day, kit.world.finance()),
    )
    .handle(
        &kit.actor(),
        ResumeSalaryLaunchesRequest {
            employee_id: employee.id(),
            month: Some(month.to_string()),
        },
    )
    .await
}

fn labels(months: &[Month]) -> Vec<String> {
    months.iter().map(|month| month.label()).collect()
}

async fn cancel(kit: &Kit, due_month: &str) {
    kit.answer(LedgerCommand::Canceled {
        launch_id: kit.launch(due_month).id(),
    })
    .await;
}

#[tokio::test]
async fn a_stop_from_a_month_on_cancels_the_unpaid_ones_and_keeps_the_employee_active() {
    let (kit, cassio) = launched().await;

    let response = stop(&kit, &cassio, "2026-11", false).await.unwrap();

    assert_eq!(labels(&response.canceled_months), ["2026-11"]);
    assert_eq!(response.data.rows().len(), 1);
    assert_eq!(
        kit.months(),
        pairs(&[("2026-11", Launched), ("2026-12", Withdrawing)])
    );
    assert_eq!(kit.launch("2026-12").cancel_reason(), Some("stopped"));
    let event = kit.world.store.events_of("EmployeeSalaryLaunchWithdrawn");
    assert_eq!(event.len(), 1);
    assert_eq!(event[0].payload["reason"], "stopped");
    let stored = kit.world.store.employee(cassio.id()).unwrap();
    assert_eq!(stored.terminated_on(), None);
    let action = kit.world.store.actions().into_iter().next_back().unwrap();
    assert_eq!(action.action, "staff.employee.salary_stop");
    assert_eq!(action.personal_fields, ["/reason"]);
    assert_eq!(
        action.read_permission.as_deref(),
        Some("employee_payment:read")
    );
    assert_eq!(action.after.unwrap()["canceled_months"][0], "2026-11");
}

#[tokio::test]
async fn a_stop_undone_while_a_closed_month_waits_keeps_the_launch() {
    let (kit, cassio) = launched().await;
    let launch_id = kit.launch("2026-12").id();
    stop(&kit, &cassio, "2026-11", false).await.unwrap();
    kit.answer(LedgerCommand::CancelRefused {
        launch_id,
        code: "period_closed".to_string(),
    })
    .await;

    resume(&kit, "2026-11-11", &cassio, "2026-11")
        .await
        .unwrap();

    let kept = kit.launch("2026-12");
    assert_eq!((kept.id(), kept.status()), (launch_id, Launched));
    assert_eq!(kept.cancel_reason(), None);
    assert_eq!(kit.job("2026-11-12").await.retried, 0);
    assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), 1);
}

#[tokio::test]
async fn a_month_with_a_payment_stays_in_contas_a_pagar() {
    let (kit, cassio) = launched().await;
    let finance = kit.world.finance().salary_payment(
        kit.world.company_id,
        cassio.partner_id(),
        DirectoryPaidSalary {
            reference_month: date("2026-10-01"),
            origin: "scheduled_salary".to_string(),
            amount: 250_000,
            has_settlement: true,
        },
    );

    let response = stop_as(
        &kit,
        &kit.actor(),
        finance,
        request(&cassio, "2026-10", false),
    )
    .await
    .unwrap();

    assert_eq!(labels(&response.canceled_months), ["2026-11"]);
    assert_eq!(kit.launch("2026-11").status(), Launched);
}

#[tokio::test]
async fn the_job_and_a_raise_launch_nothing_while_stopped() {
    let (kit, cassio) = launched().await;
    stop(&kit, &cassio, "2026-11", false).await.unwrap();
    cancel(&kit, "2026-12").await;

    let december = kit.job("2026-12-01").await;
    let january = kit.job("2027-01-01").await;
    let version = kit.world.store.employee(cassio.id()).unwrap().version();
    let raised = kit
        .update(
            "2027-01-02",
            UpdateEmployeeRequest {
                salary: Some(Some(270_000)),
                salary_starts_reference_month: Some(date("2027-01-01")),
                version: Some(version),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await
        .unwrap();

    assert_eq!((december.launched, january.launched), (0, 0));
    assert!(raised.is_empty());
    assert_eq!(kit.launch("2026-12").status(), Withdrawn);
}

#[tokio::test]
async fn one_month_stopped_leaves_the_others() {
    let (kit, cassio) = launched().await;

    let response = stop(&kit, &cassio, "2026-10", true).await.unwrap();
    cancel(&kit, "2026-11").await;
    let turn = kit.job("2026-12-01").await;

    assert_eq!(labels(&response.canceled_months), ["2026-10"]);
    assert_eq!(turn.launched, 1);
    assert_eq!(
        kit.months(),
        pairs(&[
            ("2026-11", Withdrawn),
            ("2026-12", Launched),
            ("2027-01", Requested)
        ])
    );
}

#[tokio::test]
async fn a_resume_launches_from_its_month_and_never_fills_the_stopped_ones() {
    let (kit, cassio) = launched().await;
    stop(&kit, &cassio, "2026-11", false).await.unwrap();
    cancel(&kit, "2026-12").await;

    let response = resume(&kit, "2027-02-10", &cassio, "2027-01")
        .await
        .unwrap();
    let job = kit.job("2027-02-11").await;

    assert_eq!(labels(&response.launched_months), ["2027-01", "2027-02"]);
    assert_eq!(job.launched, 0);
    let stops = response.data.rows();
    assert_eq!(stops.len(), 1);
    assert_eq!(stops[0].last.map(Month::label).as_deref(), Some("2026-12"));
    assert!(!kit.months().contains(&("2027-01".to_string(), Requested)));
    let action = kit
        .world
        .store
        .actions()
        .into_iter()
        .find(|action| action.action == "staff.employee.salary_resume");
    assert_eq!(action.unwrap().after.unwrap()["first_month"], "2027-01");
}

#[tokio::test]
async fn a_month_still_being_launched_is_canceled_when_finance_answers() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    stop(&kit, &cassio, "2026-11", false).await.unwrap();
    assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), 0);

    kit.register_all().await;

    assert_eq!(kit.launch("2026-12").status(), Withdrawing);
    let event = kit.world.store.events_of("EmployeeSalaryLaunchWithdrawn");
    assert_eq!(event[0].payload["reason"], "stopped");
}

#[tokio::test]
async fn a_resume_before_finance_answers_keeps_the_month() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    stop(&kit, &cassio, "2026-11", false).await.unwrap();

    resume(&kit, "2026-11-10", &cassio, "2026-11")
        .await
        .unwrap();
    kit.register_all().await;

    assert_eq!(kit.launch("2026-12").status(), Launched);
    assert_eq!(kit.launch("2026-12").cancel_reason(), None);
}

#[tokio::test]
async fn an_update_does_not_bring_a_stopped_month_back() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    stop(&kit, &cassio, "2026-11", false).await.unwrap();

    kit.update(
        "2026-11-11",
        UpdateEmployeeRequest {
            salary: Some(Some(250_000)),
            ..UpdateEmployeeRequest::new(cassio.id())
        },
    )
    .await
    .unwrap();
    kit.register_all().await;

    assert_eq!(kit.launch("2026-12").status(), Withdrawing);
}

#[tokio::test]
async fn refuses_a_month_already_stopped_and_a_resume_of_none() {
    let (kit, cassio) = launched().await;
    assert_eq!(
        rule_code(resume(&kit, "2026-11-10", &cassio, "2026-11").await),
        "salary_not_stopped"
    );
    stop(&kit, &cassio, "2026-11", false).await.unwrap();

    assert_eq!(
        rule_code(stop(&kit, &cassio, "2026-12", true).await),
        "salary_already_stopped"
    );
}

#[tokio::test]
async fn refuses_an_employee_without_a_salary_a_bad_month_and_no_reason() {
    let (kit, cassio) = launched().await;
    let jose = kit.world.jose.clone();
    let mut unexplained = request(&cassio, "2026-11", false);
    unexplained.reason = None;

    assert_eq!(
        rule_code(stop(&kit, &jose, "2026-11", false).await),
        "salary_not_set"
    );
    assert_eq!(
        invalid_field(stop(&kit, &cassio, "11/2026", false).await),
        "month"
    );
    assert_eq!(
        invalid_field(stop_as(&kit, &kit.actor(), kit.world.finance(), unexplained).await),
        "reason"
    );
}

#[tokio::test]
async fn needs_the_salary_permissions_and_the_company() {
    let (kit, cassio) = launched().await;
    let reader = member(
        kit.world.company_id,
        &["employee:read", "employee_payment:read"],
    );
    let elsewhere = owner(Uuid::now_v7());

    let forbidden = stop_as(
        &kit,
        &reader,
        kit.world.finance(),
        request(&cassio, "2026-11", false),
    )
    .await;
    let hidden = stop_as(
        &kit,
        &elsewhere,
        kit.world.finance(),
        request(&cassio, "2026-11", false),
    )
    .await;

    assert!(matches!(
        forbidden,
        Err(UseCaseError::Forbidden("employee_payment:create"))
    ));
    assert!(matches!(hidden, Err(UseCaseError::NotFound("employee"))));
}

#[tokio::test]
async fn the_list_answers_the_stopped_months() {
    let (kit, cassio) = launched().await;
    stop(&kit, &cassio, "2026-11", false).await.unwrap();

    let response = ListSalaryLaunchesUseCase::new(
        kit.world.store.clone(),
        kit.world.store.clone(),
        Arc::new(kit.world.finance()),
    )
    .handle(
        &kit.actor(),
        ListSalaryLaunchesRequest {
            employee_id: cassio.id(),
            page: None,
            per_page: None,
        },
    )
    .await
    .unwrap();

    assert_eq!(response.stops.rows()[0].first.label(), "2026-11");
    assert_eq!(response.stops.rows()[0].reason, "Afastado");
}
