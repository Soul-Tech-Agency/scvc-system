//! Independent QA (Esteio) of #74 S1, the salary duplicate guard (AC-33, AC-34, AC-36), on the
//! fakes: termination and its undoing, a payment of another month, the preview agreeing with the
//! launch, and the daily job going on when one employee's finance read fails. The finance query
//! itself (kinds and statuses) is checked end to end in `app`.

use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;

use super::*;
use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
use crate::application::ports::finance_directory::{
    DirectoryCategory, DirectoryPaidSalary, DirectorySalaryPayment, FinanceDirectory,
};
use crate::application::usecases::employee::SalaryPorts;
use crate::application::usecases::salary::preview::{SalaryPreviewRequest, SalaryPreviewUseCase};

fn paid(kit: &Kit, references: &[&str]) -> FakeFinanceDirectory {
    references
        .iter()
        .fold(kit.world.finance(), |finance, reference| {
            finance.salary_paid(
                kit.world.company_id,
                kit.world.carlos_partner,
                date(reference),
            )
        })
}

fn ports(day: &str, kit: &Kit, finance: impl FinanceDirectory + 'static) -> SalaryPorts {
    SalaryPorts {
        ledger: kit.world.store.clone(),
        finance: Arc::new(finance),
        clock: clock(day),
    }
}

fn due_months(kit: &Kit, employee: &Employee) -> Vec<(String, SalaryLaunchStatus)> {
    kit.world
        .store
        .launches()
        .into_iter()
        .filter(|launch| launch.employee_id() == employee.id())
        .map(|launch| (launch.due_month().label(), launch.status()))
        .collect()
}

async fn terminate_with(
    kit: &Kit,
    day: &str,
    finance: FakeFinanceDirectory,
    employee: &Employee,
    last_day: &str,
) -> Vec<String> {
    TerminateEmployeeUseCase::new(
        kit.world.store.clone(),
        kit.world.store.clone(),
        Arc::new(kit.world.partners()),
        Arc::new(kit.world.memberships()),
        ports(day, kit, finance),
    )
    .handle(
        &kit.actor(),
        TerminateEmployeeRequest {
            id: employee.id(),
            terminated_on: Some(date(last_day)),
        },
    )
    .await
    .unwrap()
    .withdrawn_months
    .iter()
    .map(|month| month.label())
    .collect()
}

async fn undo_termination_with(
    kit: &Kit,
    day: &str,
    finance: FakeFinanceDirectory,
    employee: &Employee,
) -> Vec<SalaryLaunch> {
    let version = kit.world.store.employee(employee.id()).unwrap().version();
    UpdateEmployeeUseCase::new(
        kit.world.store.clone(),
        kit.world.store.clone(),
        Arc::new(kit.world.partners()),
        Arc::new(kit.world.memberships()),
        ports(day, kit, finance),
    )
    .handle(
        &kit.actor(),
        UpdateEmployeeRequest {
            terminated_on: Some(None),
            version: Some(version),
            ..UpdateEmployeeRequest::new(employee.id())
        },
    )
    .await
    .unwrap()
    .launched
}

/// Carlos with December withdrawn and canceled in finance: terminated on 10/11 with last day
/// 31/10, so only November (reference October) is kept.
async fn carlos_terminated_in_october(kit: &Kit) -> Employee {
    let carlos = kit.carlos("2026-11-04").await;
    kit.register_all().await;
    kit.terminate("2026-11-10", &carlos, "2026-10-31").await;
    kit.answer(LedgerCommand::Canceled {
        launch_id: kit.launch("2026-12").id(),
    })
    .await;
    carlos
}

#[tokio::test]
async fn qa_undoing_a_termination_does_not_relaunch_a_month_paid_by_hand_meanwhile() {
    let control = Kit::new();
    let carlos = carlos_terminated_in_october(&control).await;
    let relaunched =
        undo_termination_with(&control, "2026-11-11", control.world.finance(), &carlos).await;
    assert_eq!(
        relaunched
            .iter()
            .map(|launch| launch.due_month().label())
            .collect::<Vec<_>>(),
        ["2026-12"],
        "control: without a manual payment the withdrawn December is launched again"
    );

    let kit = Kit::new();
    let carlos = carlos_terminated_in_october(&kit).await;
    let relaunched =
        undo_termination_with(&kit, "2026-11-11", paid(&kit, &["2026-11-01"]), &carlos).await;

    assert!(relaunched.is_empty(), "{relaunched:?}");
    assert_eq!(
        due_months(&kit, &carlos),
        [
            ("2026-11".to_string(), Launched),
            ("2026-12".to_string(), Withdrawn)
        ],
        "November's salary, paid by hand, is not launched again as December's payable"
    );
}

#[tokio::test]
async fn qa_terminating_with_the_kept_month_paid_by_hand_withdraws_nothing_more() {
    let kit = Kit::new();
    let carlos = kit.carlos("2026-11-04").await;
    kit.register_all().await;

    let withdrawn = terminate_with(
        &kit,
        "2026-11-20",
        paid(&kit, &["2026-10-01", "2026-11-01"]),
        &carlos,
        "2026-11-30",
    )
    .await;

    assert!(withdrawn.is_empty(), "{withdrawn:?}");
    assert_eq!(
        due_months(&kit, &carlos),
        [
            ("2026-11".to_string(), Launched),
            ("2026-12".to_string(), Launched)
        ],
        "AC-36: launched months stay, the guard never withdraws"
    );
}

#[tokio::test]
async fn qa_the_termination_month_paid_by_hand_is_not_launched_and_nothing_follows() {
    let kit = Kit::new();
    let carlos = kit.carlos("2026-11-04").await;
    kit.register_all().await;
    kit.terminate("2026-11-20", &carlos, "2026-12-31").await;

    let turn = kit
        .job_with("2026-12-01", paid(&kit, &["2026-12-01"]))
        .await;
    let next = kit
        .job_with("2027-01-01", paid(&kit, &["2026-12-01"]))
        .await;
    let canceled = kit.job_with("2027-01-15", kit.world.finance()).await;
    let later = kit.job_with("2027-02-01", kit.world.finance()).await;

    assert_eq!((turn.launched, turn.skipped_paid), (0, 1));
    assert_eq!((next.launched, next.skipped_paid), (0, 1));
    assert_eq!(
        canceled.launched, 1,
        "AC-34: canceled inside the window, the termination month is owed again"
    );
    assert_eq!(later.launched, 0);
    assert_eq!(
        due_months(&kit, &carlos)
            .into_iter()
            .map(|(month, _)| month)
            .collect::<Vec<_>>(),
        ["2026-11", "2026-12", "2027-01"],
        "nothing after January, the month paying December (AC-23)"
    );
}

#[tokio::test]
async fn qa_a_manual_payment_of_another_month_blocks_nothing() {
    let kit = Kit::new();
    let carlos = kit.carlos("2026-11-04").await;
    kit.register_all().await;

    let counts = kit
        .job_with(
            "2026-12-01",
            paid(&kit, &["2026-09-01", "2026-10-01", "2027-03-01"]),
        )
        .await;

    assert_eq!((counts.launched, counts.skipped_paid), (1, 0));
    assert_eq!(
        due_months(&kit, &carlos)
            .into_iter()
            .map(|(month, _)| month)
            .collect::<Vec<_>>(),
        ["2026-11", "2026-12", "2027-01"]
    );
}

#[tokio::test]
async fn qa_the_job_counts_a_skipped_month_once_per_run_and_never_writes_it() {
    let kit = Kit::new();
    let carlos = kit.carlos("2026-11-04").await;
    kit.register_all().await;
    let events_before = kit
        .world
        .store
        .events_of("EmployeeSalaryLaunchRequested")
        .len();

    let counts = kit
        .job_with("2026-12-01", paid(&kit, &["2026-12-01"]))
        .await;

    assert_eq!(
        (
            counts.launched,
            counts.retried,
            counts.skipped_paid,
            counts.failed
        ),
        (0, 0, 1, 0)
    );
    assert_eq!(
        kit.world
            .store
            .events_of("EmployeeSalaryLaunchRequested")
            .len(),
        events_before,
        "no request event for the skipped month"
    );
    assert_eq!(due_months(&kit, &carlos).len(), 2);
    let run = kit
        .world
        .store
        .actions()
        .into_iter()
        .rfind(|action| action.action == "staff.salary_launch_run")
        .unwrap();
    assert_eq!(run.after.unwrap()["skipped_paid"], 1);
}

#[tokio::test]
async fn qa_a_terminated_employees_month_canceled_after_the_window_is_not_launched() {
    let kit = Kit::new();
    let carlos = kit.carlos("2026-11-04").await;
    kit.register_all().await;
    kit.terminate("2026-11-20", &carlos, "2026-12-31").await;
    kit.job_with("2027-01-01", paid(&kit, &["2026-12-01"]))
        .await;

    let after_the_window = kit.job_with("2027-02-01", kit.world.finance()).await;

    assert_eq!(
        (after_the_window.employees, after_the_window.launched),
        (0, 0),
        "AC-34 frees a month only while it is inside the window"
    );
    assert_eq!(due_months(&kit, &carlos).len(), 2);
}

/// A finance whose read fails for one partner.
struct FailingFor {
    partner: Uuid,
    inner: FakeFinanceDirectory,
}

#[async_trait]
impl FinanceDirectory for FailingFor {
    async fn categories(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DirectoryCategory>, UseCaseError> {
        self.inner.categories(company_id, ids).await
    }

    async fn salary_payment_months(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        months: &[NaiveDate],
    ) -> Result<HashSet<(Uuid, NaiveDate)>, UseCaseError> {
        if partner_ids.contains(&self.partner) {
            return Err(RepositoryError::Unexpected("finance is down".into()).into());
        }
        self.inner
            .salary_payment_months(company_id, partner_ids, months)
            .await
    }

    async fn salary_payments(
        &self,
        company_id: Uuid,
        launch_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DirectorySalaryPayment>, UseCaseError> {
        self.inner.salary_payments(company_id, launch_ids).await
    }

    async fn salary_payments_since(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        from_reference_month: NaiveDate,
    ) -> Result<Vec<DirectoryPaidSalary>, UseCaseError> {
        self.inner
            .salary_payments_since(company_id, partner_id, from_reference_month)
            .await
    }
}

#[tokio::test]
async fn qa_the_job_goes_on_when_one_employees_finance_read_fails() {
    let kit = Kit::new();
    let carlos = kit.carlos("2026-11-04").await;
    let mut request = kit.registered(250_000, "2024-03-01");
    request.partner_id = kit.world.pedro_partner;
    let pedro = RegisterEmployeeUseCase::new(
        kit.world.store.clone(),
        Arc::new(kit.world.partners().with(
            kit.world.company_id,
            kit.world.pedro_partner,
            "Pedro Alves",
            "71428793860",
            &[shared_kernel::value_objects::PartnerType::Employee],
        )),
        Arc::new(kit.world.memberships()),
        kit.world.salary_ports_at(clock("2026-11-04")),
    )
    .handle(&kit.actor(), request)
    .await
    .unwrap()
    .data;
    kit.register_all().await;

    let counts = LaunchSalariesUseCase::new(
        kit.world.store.clone(),
        kit.world.store.clone(),
        Arc::new(FailingFor {
            partner: kit.world.carlos_partner,
            inner: kit.world.finance(),
        }),
        Arc::new(kit.world.companies()),
        clock("2026-12-01"),
    )
    .handle(&Caller::system(None), LaunchSalariesRequest)
    .await
    .unwrap()
    .data;

    assert_eq!(
        (counts.employees, counts.launched, counts.failed),
        (2, 1, 1)
    );
    assert_eq!(due_months(&kit, &carlos).len(), 2, "nothing launched blind");
    assert_eq!(due_months(&kit, &pedro).len(), 3);
    assert!(
        kit.world
            .store
            .actions()
            .iter()
            .any(|action| action.action == "staff.salary_launch_run"),
        "the run is still recorded"
    );

    let recovered = kit.job("2026-12-02").await;
    assert_eq!((recovered.launched, recovered.failed), (1, 0));
    assert_eq!(due_months(&kit, &carlos).len(), 3);
}

async fn preview_months(
    kit: &Kit,
    day: &str,
    finance: FakeFinanceDirectory,
    employee: &Employee,
) -> Vec<String> {
    SalaryPreviewUseCase::new(
        kit.world.store.clone(),
        kit.world.store.clone(),
        Arc::new(finance),
        clock(day),
    )
    .handle(
        &kit.actor(),
        SalaryPreviewRequest {
            kind: Some("registered".to_string()),
            pay_day: None,
            admitted_on: Some(date("2024-03-01")),
            employee_id: Some(employee.id()),
            partner_id: None,
            previous_month_paid: None,
        },
    )
    .await
    .unwrap()
    .months
    .iter()
    .map(|month| month.due_month.label())
    .collect()
}

#[tokio::test]
async fn qa_the_preview_of_an_employee_shows_what_the_job_will_launch() {
    let kit = Kit::new();
    let carlos = kit.carlos("2026-11-04").await;
    kit.register_all().await;

    let unpaid = preview_months(&kit, "2026-12-01", kit.world.finance(), &carlos).await;
    let with_paid = preview_months(&kit, "2026-12-01", paid(&kit, &["2026-12-01"]), &carlos).await;
    let job = kit
        .job_with("2026-12-01", paid(&kit, &["2026-12-01"]))
        .await;

    assert_eq!(unpaid, ["2027-01"]);
    assert!(with_paid.is_empty(), "{with_paid:?}");
    assert_eq!(job.launched, with_paid.len());
}
