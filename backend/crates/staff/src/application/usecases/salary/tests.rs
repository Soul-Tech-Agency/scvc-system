//! The salary schedule end to end on the fakes: register → finance's answers →
//! terminate / remove → finance's answers, the daily job, retries and updates.

use std::sync::Arc;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use shared_kernel::{Actor, Caller, UseCaseError};
use uuid::Uuid;

use super::answer::{RecordSalaryAnswerRequest, RecordSalaryAnswerUseCase};
use super::run::{LaunchSalariesRequest, LaunchSalariesUseCase};
use crate::application::ports::clock::Clock;
use crate::application::ports::fakes::clock::FixedClock;
use crate::application::usecases::employee::purge::{PurgeEmployeeRequest, PurgeEmployeeUseCase};
use crate::application::usecases::employee::register::{
    RegisterEmployeeRequest, RegisterEmployeeUseCase,
};
use crate::application::usecases::employee::remove::{
    RemoveEmployeeRequest, RemoveEmployeeUseCase,
};
use crate::application::usecases::employee::terminate::{
    TerminateEmployeeRequest, TerminateEmployeeUseCase,
};
use crate::application::usecases::employee::update::{
    UpdateEmployeeRequest, UpdateEmployeeUseCase,
};
use crate::application::usecases::fixtures::{
    World, at, date, inbox, invalid_field, member, owner, rule_code, system,
};
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::salary_launch::{SalaryLaunch, SalaryLaunchStatus};
use crate::enterprise::services::salary_ledger::LedgerCommand;
use crate::enterprise::value_objects::salary::{STOP_MESSAGE, TERMINATED_MESSAGE};

struct Kit {
    world: World,
}

fn moment(day: &str) -> DateTime<Utc> {
    at(date(day), "10:00")
}

fn clock(day: &str) -> Arc<dyn Clock> {
    Arc::new(FixedClock(moment(day)))
}

impl Kit {
    fn new() -> Self {
        Self {
            world: World::new(),
        }
    }

    fn actor(&self) -> Actor {
        owner(self.world.company_id)
    }

    async fn register(&self, day: &str, request: RegisterEmployeeRequest) -> Employee {
        RegisterEmployeeUseCase::new(
            self.world.store.clone(),
            Arc::new(self.world.partners()),
            Arc::new(self.world.memberships()),
            self.world.salary_ports_at(clock(day)),
        )
        .handle(&self.actor(), request)
        .await
        .unwrap()
        .data
    }

    fn registered(&self, salary: i64, admitted_on: &str) -> RegisterEmployeeRequest {
        RegisterEmployeeRequest {
            partner_id: self.world.cassio_partner,
            kind: Some("registered".to_string()),
            user_id: None,
            job_title: Some("Operador".to_string()),
            admitted_on: Some(date(admitted_on)),
            notes: None,
            salary: Some(salary),
            pay_day: None,
            salary_category_id: Some(self.world.salary_category),
            previous_month_paid: None,
            expected_to_punch: None,
            cost_center_id: None,
        }
    }

    /// Cassio, Registrado since 2024, salary R$ 2.500,00 set on `day`.
    async fn cassio(&self, day: &str) -> Employee {
        self.register(day, self.registered(250_000, "2024-03-01"))
            .await
    }

    fn update_usecase(&self, day: &str) -> UpdateEmployeeUseCase {
        UpdateEmployeeUseCase::new(
            self.world.store.clone(),
            self.world.store.clone(),
            Arc::new(self.world.partners()),
            Arc::new(self.world.memberships()),
            self.world.salary_ports_at(clock(day)),
        )
    }

    async fn update(
        &self,
        day: &str,
        request: UpdateEmployeeRequest,
    ) -> Result<Vec<SalaryLaunch>, UseCaseError> {
        self.update_usecase(day)
            .handle(&self.actor(), request)
            .await
            .map(|response| response.launched)
    }

    async fn terminate(&self, day: &str, employee: &Employee, last_day: &str) -> Vec<String> {
        TerminateEmployeeUseCase::new(
            self.world.store.clone(),
            self.world.store.clone(),
            Arc::new(self.world.partners()),
            Arc::new(self.world.memberships()),
            self.world.salary_ports_at(clock(day)),
        )
        .handle(
            &self.actor(),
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

    async fn remove(&self, day: &str, employee: &Employee) -> Vec<String> {
        RemoveEmployeeUseCase::new(
            self.world.store.clone(),
            self.world.store.clone(),
            Arc::new(self.world.partners()),
            Arc::new(self.world.memberships()),
            self.world.salary_ports_at(clock(day)),
        )
        .handle(&self.actor(), RemoveEmployeeRequest { id: employee.id() })
        .await
        .unwrap()
        .withdrawn_months
        .iter()
        .map(|month| month.label())
        .collect()
    }

    async fn purge(&self, employee: &Employee) -> Result<(), UseCaseError> {
        PurgeEmployeeUseCase::new(
            self.world.store.clone(),
            self.world.store.clone(),
            Arc::new(self.world.partners()),
            Arc::new(self.world.memberships()),
            self.world.store.clone(),
        )
        .handle(&self.actor(), PurgeEmployeeRequest { id: employee.id() })
        .await
        .map(|_| ())
    }

    async fn answer_in(&self, company_id: Uuid, command: LedgerCommand) -> bool {
        RecordSalaryAnswerUseCase::new(self.world.store.clone())
            .handle(
                &system(company_id),
                RecordSalaryAnswerRequest {
                    command,
                    inbox: inbox("staff.test"),
                    answered_at: moment("2030-01-01"),
                },
            )
            .await
            .unwrap()
            .data
    }

    async fn answer(&self, command: LedgerCommand) -> bool {
        self.answer_in(self.world.company_id, command).await
    }

    async fn register_all(&self) {
        for launch in self.world.store.launches() {
            if launch.status() == SalaryLaunchStatus::Requested {
                self.answer(LedgerCommand::Registered {
                    launch_id: launch.id(),
                    employee_payment_id: Uuid::now_v7(),
                    title_id: Uuid::now_v7(),
                })
                .await;
            }
        }
    }

    async fn job(&self, day: &str) -> super::run::LaunchRunCounts {
        self.job_with(day, self.world.finance()).await
    }

    async fn job_with(
        &self,
        day: &str,
        finance: crate::application::ports::fakes::finance_directory::FakeFinanceDirectory,
    ) -> super::run::LaunchRunCounts {
        LaunchSalariesUseCase::new(
            self.world.store.clone(),
            self.world.store.clone(),
            Arc::new(finance),
            Arc::new(self.world.companies()),
            clock(day),
        )
        .handle(&Caller::system(None), LaunchSalariesRequest)
        .await
        .unwrap()
        .data
    }

    fn months(&self) -> Vec<(String, SalaryLaunchStatus)> {
        self.world
            .store
            .launches()
            .iter()
            .map(|launch| (launch.due_month().label(), launch.status()))
            .collect()
    }

    fn launch(&self, due_month: &str) -> SalaryLaunch {
        self.world
            .store
            .launches()
            .into_iter()
            .rev()
            .find(|launch| launch.due_month().label() == due_month)
            .unwrap()
    }

    fn count(&self, event_type: &str) -> usize {
        self.world.store.events_of(event_type).len()
    }
}

use SalaryLaunchStatus::{Kept, Launched, Rejected, Requested, Withdrawing, Withdrawn};

fn pairs(values: &[(&str, SalaryLaunchStatus)]) -> Vec<(String, SalaryLaunchStatus)> {
    values
        .iter()
        .map(|(month, status)| (month.to_string(), *status))
        .collect()
}

#[tokio::test]
async fn finance_registers_the_months_and_each_launch_is_audited() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;

    kit.register_all().await;

    assert_eq!(
        kit.months(),
        pairs(&[("2026-11", Launched), ("2026-12", Launched)])
    );
    let audits: Vec<_> = kit
        .world
        .store
        .actions()
        .into_iter()
        .filter(|action| action.action == "staff.employee.salary_launch")
        .collect();
    assert_eq!(audits.len(), 2);
    let after = audits[0].after.as_ref().unwrap();
    assert_eq!(after["due_month"], "2026-11");
    assert_eq!(after["reference_month"], "2026-10");
    assert_eq!(after["amount"], 250_000);
    assert!(after["title_id"].is_string());
    assert_eq!(audits[0].entity_id, cassio.id());
    assert_eq!(audits[0].personal_fields, ["/amount"]);
    assert_eq!(
        audits[0].read_permission.as_deref(),
        Some("employee_payment:read")
    );
    assert_eq!(audits[0].subject_ids, [kit.world.cassio_partner]);
}

#[tokio::test]
async fn the_same_answer_twice_writes_once() {
    let kit = Kit::new();
    kit.cassio("2026-11-04").await;
    let november = kit.launch("2026-11");
    let registered = LedgerCommand::Registered {
        launch_id: november.id(),
        employee_payment_id: Uuid::now_v7(),
        title_id: Uuid::now_v7(),
    };

    assert!(kit.answer(registered.clone()).await);
    assert!(!kit.answer(registered).await);

    assert_eq!(kit.launch("2026-11").version(), 2);
}

#[tokio::test]
async fn the_daily_job_on_the_1st_launches_one_more_month_once() {
    let kit = Kit::new();
    kit.cassio("2026-11-04").await;
    kit.register_all().await;

    let same_month = kit.job("2026-11-20").await;
    let turn = kit.job("2026-12-01").await;
    let again = kit.job("2026-12-02").await;

    assert_eq!(
        (same_month.launched, turn.launched, again.launched),
        (0, 1, 0)
    );
    assert_eq!(turn.companies, 1);
    assert_eq!(
        kit.months(),
        pairs(&[
            ("2026-11", Launched),
            ("2026-12", Launched),
            ("2027-01", Requested)
        ])
    );
    let january = kit.launch("2027-01");
    assert_eq!(january.due_on(), date("2027-01-07"));
    assert_eq!(january.reference_month().label(), "2026-12");
    let runs: Vec<_> = kit
        .world
        .store
        .actions()
        .into_iter()
        .filter(|action| action.action == "staff.salary_launch_run")
        .collect();
    assert_eq!(runs.len(), 3);
    assert_eq!(runs[1].after.as_ref().unwrap()["launched"], 1);
    assert_eq!(runs[1].company_id, None);
}

#[tokio::test]
async fn a_downtime_of_months_launches_every_missing_month_without_backfill() {
    let kit = Kit::new();
    kit.cassio("2026-11-04").await;

    kit.job("2027-03-10").await;

    let months: Vec<String> = kit.months().into_iter().map(|(month, _)| month).collect();
    assert_eq!(
        months,
        [
            "2026-11", "2026-12", "2027-01", "2027-02", "2027-03", "2027-04"
        ]
    );
}

#[tokio::test]
async fn terminating_on_30_11_keeps_december_which_pays_november_and_withdraws_january() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;
    kit.job("2026-12-01").await;
    kit.register_all().await;

    let canceled = kit.terminate("2026-12-10", &cassio, "2026-11-30").await;

    assert_eq!(canceled, ["2027-01"]);
    assert_eq!(
        kit.months(),
        pairs(&[
            ("2026-11", Launched),
            ("2026-12", Launched),
            ("2027-01", Withdrawing)
        ])
    );
    let withdrawn = kit.world.store.events_of("EmployeeSalaryLaunchWithdrawn");
    assert_eq!(withdrawn.len(), 1);
    assert_eq!(withdrawn[0].payload["reason"], "terminated");
    assert_eq!(
        withdrawn[0].payload["launch_id"],
        serde_json::json!(kit.launch("2027-01").id())
    );

    kit.answer(LedgerCommand::Canceled {
        launch_id: kit.launch("2027-01").id(),
    })
    .await;
    kit.job("2027-01-02").await;

    assert_eq!(kit.launch("2027-01").status(), Withdrawn);
    assert_eq!(kit.world.store.launches().len(), 3, "nothing relaunched");
    let cancel = kit
        .world
        .store
        .actions()
        .into_iter()
        .find(|action| action.action == "staff.employee.salary_launch_cancel")
        .unwrap();
    assert_eq!(cancel.after.as_ref().unwrap()["outcome"], "withdrawn");
}

#[tokio::test]
async fn a_settled_month_is_kept_when_finance_refuses_the_cancellation() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;

    kit.terminate("2026-11-10", &cassio, "2026-10-31").await;
    kit.answer(LedgerCommand::CancelRefused {
        launch_id: kit.launch("2026-12").id(),
        code: "title_has_settlements".to_string(),
    })
    .await;

    assert_eq!(
        kit.months(),
        pairs(&[("2026-11", Launched), ("2026-12", Kept)])
    );
}

#[tokio::test]
async fn a_withdrawal_refused_by_a_closed_month_is_asked_again_daily_until_the_reopen() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;
    kit.terminate("2026-11-10", &cassio, "2026-10-31").await;
    let launch_id = kit.launch("2026-12").id();
    let refused = || LedgerCommand::CancelRefused {
        launch_id,
        code: "period_closed".to_string(),
    };

    assert!(kit.answer(refused()).await);
    assert_eq!(kit.launch("2026-12").status(), Withdrawing);
    assert_eq!(kit.job("2026-11-11").await.retried, 1);
    assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), 2);
    assert!(!kit.answer(refused()).await, "audited once");
    assert_eq!(kit.job("2026-11-12").await.retried, 1);

    kit.answer(LedgerCommand::Canceled { launch_id }).await;
    assert_eq!(kit.launch("2026-12").status(), Withdrawn);
    assert_eq!(kit.job("2026-11-13").await.retried, 0);
}

#[tokio::test]
async fn a_termination_undone_while_a_closed_month_waits_keeps_the_edited_launch() {
    use crate::application::repositories::traits::salary_ledger_repository::SalaryLedgerRepository;

    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;
    let launch_id = kit.launch("2026-12").id();
    kit.world
        .store
        .apply(
            kit.world.company_id,
            cassio.id(),
            &LedgerCommand::EditAmount {
                launch_id,
                amount: 270_000,
                reason: "Hora extra".to_string(),
            },
            &kit.actor(),
            moment("2026-11-05"),
        )
        .await
        .unwrap();
    let change_id = kit.launch("2026-12").amount_change_id().unwrap();
    kit.answer(LedgerCommand::AmountChanged {
        launch_id,
        change_id,
        amount: 270_000,
    })
    .await;
    kit.terminate("2026-11-10", &cassio, "2026-10-31").await;
    kit.answer(LedgerCommand::CancelRefused {
        launch_id,
        code: "period_closed".to_string(),
    })
    .await;

    kit.update(
        "2026-11-11",
        UpdateEmployeeRequest {
            terminated_on: Some(None),
            ..UpdateEmployeeRequest::new(cassio.id())
        },
    )
    .await
    .unwrap();

    let kept = kit.launch("2026-12");
    assert_eq!((kept.id(), kept.status()), (launch_id, Launched));
    assert_eq!((kept.amount(), kept.pending_amount()), (270_000, None));
    assert_eq!(kept.cancel_reason(), None);
    assert_eq!(kit.job("2026-11-12").await.retried, 0);
    assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), 1);
    assert_eq!(kit.count("EmployeeSalaryLaunchAmountChanged"), 1);
}

#[tokio::test]
async fn a_cancellation_that_crosses_the_undo_is_launched_again_by_the_daily_job() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;
    let launch_id = kit.launch("2026-12").id();
    kit.terminate("2026-11-10", &cassio, "2026-10-31").await;
    kit.answer(LedgerCommand::CancelRefused {
        launch_id,
        code: "period_closed".to_string(),
    })
    .await;
    kit.update(
        "2026-11-11",
        UpdateEmployeeRequest {
            terminated_on: Some(None),
            ..UpdateEmployeeRequest::new(cassio.id())
        },
    )
    .await
    .unwrap();
    assert_eq!(kit.launch("2026-12").status(), Launched);

    assert!(kit.answer(LedgerCommand::Canceled { launch_id }).await);
    assert_eq!(kit.launch("2026-12").status(), Withdrawn);
    kit.job("2026-11-12").await;

    let relaunched = kit.launch("2026-12");
    assert_ne!(relaunched.id(), launch_id);
    assert_eq!(relaunched.status(), Requested);
    assert_eq!(relaunched.amount(), 250_000);
    let held = kit
        .months()
        .into_iter()
        .filter(|(month, status)| month == "2026-12" && *status != Withdrawn)
        .count();
    assert_eq!(held, 1);
}

#[tokio::test]
async fn an_amount_refused_by_a_closed_month_waits_and_is_asked_again_daily() {
    let kit = Kit::new();
    let cassio = kit
        .register("2026-11-20", kit.registered(300_000, "2026-11-20"))
        .await;
    kit.register_all().await;
    kit.update(
        "2026-11-20",
        UpdateEmployeeRequest {
            admitted_on: Some(date("2026-11-16")),
            ..UpdateEmployeeRequest::new(cassio.id())
        },
    )
    .await
    .unwrap();
    let december = kit.launch("2026-12");
    let (launch_id, change_id) = (december.id(), december.amount_change_id().unwrap());
    let asked = kit.count("EmployeeSalaryLaunchAmountChanged");

    kit.answer(LedgerCommand::AmountChangeRefused {
        launch_id,
        change_id,
        code: "period_closed".to_string(),
    })
    .await;
    let held = kit.launch("2026-12");
    assert_eq!(
        (held.amount(), held.pending_amount()),
        (110_000, Some(150_000))
    );
    assert_eq!(kit.job("2026-11-21").await.retried, 1);
    assert_eq!(kit.count("EmployeeSalaryLaunchAmountChanged"), asked + 1);

    kit.answer(LedgerCommand::AmountChanged {
        launch_id,
        change_id,
        amount: 150_000,
    })
    .await;
    let changed = kit.launch("2026-12");
    assert_eq!(
        (changed.amount(), changed.pending_amount()),
        (150_000, None)
    );
    assert_eq!(kit.job("2026-11-22").await.retried, 0);
}

#[tokio::test]
async fn a_withdrawal_asked_before_finance_answered_follows_the_answer() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;

    let canceled = kit.terminate("2026-11-10", &cassio, "2026-10-31").await;
    assert_eq!(canceled, ["2026-12"]);
    assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), 0);
    assert!(kit.launch("2026-12").awaits_withdrawal());

    kit.answer(LedgerCommand::Registered {
        launch_id: kit.launch("2026-12").id(),
        employee_payment_id: Uuid::now_v7(),
        title_id: Uuid::now_v7(),
    })
    .await;
    kit.answer(LedgerCommand::Rejected {
        launch_id: kit.launch("2026-11").id(),
        code: "not_found".to_string(),
    })
    .await;

    assert_eq!(kit.launch("2026-12").status(), Withdrawing);
    assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), 1);
    assert_eq!(kit.launch("2026-11").status(), Rejected, "November stays");
}

#[tokio::test]
async fn undoing_a_termination_keeps_a_pending_month_and_relaunches_withdrawn_ones() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.terminate("2026-11-10", &cassio, "2026-10-31").await;
    let version = kit.world.store.employee(cassio.id()).unwrap().version();

    let launched = kit
        .update(
            "2026-11-11",
            UpdateEmployeeRequest {
                terminated_on: Some(None),
                version: Some(version),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await
        .unwrap();

    assert!(launched.is_empty());
    assert!(!kit.launch("2026-12").awaits_withdrawal());
    kit.register_all().await;
    assert_eq!(
        kit.months(),
        pairs(&[("2026-11", Launched), ("2026-12", Launched)])
    );
}

#[tokio::test]
async fn removing_withdraws_every_unpaid_month_then_purge_is_allowed() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;

    assert_eq!(
        rule_code(kit.purge(&cassio).await),
        "employee_has_salary_launches"
    );
    let canceled = kit.remove("2026-11-10", &cassio).await;
    assert_eq!(canceled, ["2026-11", "2026-12"]);
    let withdrawn = kit.world.store.events_of("EmployeeSalaryLaunchWithdrawn");
    assert!(
        withdrawn
            .iter()
            .all(|event| event.payload["reason"] == "removed")
    );
    assert_eq!(
        rule_code(kit.purge(&cassio).await),
        "employee_has_salary_launches",
        "still withdrawing"
    );

    kit.answer(LedgerCommand::Canceled {
        launch_id: kit.launch("2026-11").id(),
    })
    .await;
    kit.answer(LedgerCommand::CancelRefused {
        launch_id: kit.launch("2026-12").id(),
        code: "title_has_settlements".to_string(),
    })
    .await;
    kit.purge(&cassio).await.unwrap();

    assert!(kit.world.store.launches().is_empty());
    assert!(kit.world.store.employee(cassio.id()).is_none());
    let purge = kit
        .world
        .store
        .actions()
        .into_iter()
        .find(|action| action.action == "staff.employee.purge")
        .unwrap();
    assert_eq!(purge.after.unwrap()["salary_launches"], 2);
}

#[tokio::test]
async fn a_late_answer_after_the_purge_is_acknowledged_with_no_write() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    let november = kit.launch("2026-11").id();
    kit.answer(LedgerCommand::Rejected {
        launch_id: november,
        code: "not_found".to_string(),
    })
    .await;
    kit.answer(LedgerCommand::Rejected {
        launch_id: kit.launch("2026-12").id(),
        code: "not_found".to_string(),
    })
    .await;
    kit.purge(&cassio).await.unwrap();

    assert!(
        !kit.answer(LedgerCommand::Canceled {
            launch_id: november
        })
        .await
    );
}

#[tokio::test]
async fn an_answer_with_another_company_writes_nothing() {
    let kit = Kit::new();
    kit.cassio("2026-11-04").await;
    let november = kit.launch("2026-11");

    let applied = kit
        .answer_in(
            Uuid::now_v7(),
            LedgerCommand::Registered {
                launch_id: november.id(),
                employee_payment_id: Uuid::now_v7(),
                title_id: Uuid::now_v7(),
            },
        )
        .await;

    assert!(!applied);
    assert_eq!(kit.launch("2026-11"), november);
}

#[tokio::test]
async fn only_the_system_records_an_answer() {
    let kit = Kit::new();

    let result = RecordSalaryAnswerUseCase::new(kit.world.store.clone())
        .handle(
            &kit.actor(),
            RecordSalaryAnswerRequest {
                command: LedgerCommand::Canceled {
                    launch_id: Uuid::now_v7(),
                },
                inbox: inbox("staff.test"),
                answered_at: moment("2026-11-04"),
            },
        )
        .await;

    assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
}

#[tokio::test]
async fn a_rejected_month_is_asked_again_daily_and_on_a_terms_change() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    for month in ["2026-11", "2026-12"] {
        kit.answer(LedgerCommand::Rejected {
            launch_id: kit.launch(month).id(),
            code: "not_found".to_string(),
        })
        .await;
    }

    let same_day = kit.job("2026-11-04").await;
    let next_day = kit.job("2026-11-05").await;
    assert_eq!((same_day.retried, next_day.retried), (0, 2));
    assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), 4);

    kit.answer(LedgerCommand::Rejected {
        launch_id: kit.launch("2026-11").id(),
        code: "not_found".to_string(),
    })
    .await;
    // December is launched by now: a month still being launched refuses a raise (409).
    kit.answer(LedgerCommand::Registered {
        launch_id: kit.launch("2026-12").id(),
        employee_payment_id: Uuid::now_v7(),
        title_id: Uuid::now_v7(),
    })
    .await;
    let version = kit.world.store.employee(cassio.id()).unwrap().version();
    kit.update(
        "2026-11-05",
        UpdateEmployeeRequest {
            salary: Some(Some(270_000)),
            salary_starts_reference_month: Some(date("2026-10-01")),
            version: Some(version),
            ..UpdateEmployeeRequest::new(cassio.id())
        },
    )
    .await
    .unwrap();

    let november = kit.launch("2026-11");
    assert_eq!(november.status(), Requested);
    assert_eq!(november.amount(), 270_000);
    assert_eq!(november.attempts(), 3);
    assert_eq!(november.rejection_code(), Some("not_found"));
    assert_eq!(
        kit.launch("2026-12").amount(),
        250_000,
        "still requested, untouched"
    );
}

#[tokio::test]
async fn a_request_stuck_a_day_is_asked_again_with_the_same_launch() {
    let kit = Kit::new();
    kit.cassio("2026-11-04").await;
    let before = kit.launch("2026-11");

    let early = kit.job("2026-11-05").await;
    let late = LaunchSalariesUseCase::new(
        kit.world.store.clone(),
        kit.world.store.clone(),
        Arc::new(kit.world.finance()),
        Arc::new(kit.world.companies()),
        Arc::new(FixedClock(moment("2026-11-05") + Duration::hours(1))),
    )
    .handle(&Caller::system(None), LaunchSalariesRequest)
    .await
    .unwrap()
    .data;

    assert_eq!((early.retried, late.retried), (0, 2));
    let after = kit.launch("2026-11");
    assert_eq!(after.id(), before.id());
    assert_eq!(after.amount(), before.amount());
    assert_eq!(after.attempts(), 2);
    let requests = kit.world.store.events_of("EmployeeSalaryLaunchRequested");
    assert_eq!(requests.len(), 4);
    assert_eq!(
        requests[2].payload["launch_id"],
        serde_json::json!(before.id())
    );
}

#[tokio::test]
async fn a_raise_applies_only_to_months_not_yet_launched() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;
    let version = kit.world.store.employee(cassio.id()).unwrap().version();

    let launched = kit
        .update(
            "2026-11-10",
            UpdateEmployeeRequest {
                salary: Some(Some(270_000)),
                version: Some(version),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await
        .unwrap();
    kit.job("2026-12-01").await;

    assert!(launched.is_empty());
    assert_eq!(kit.launch("2026-11").amount(), 250_000);
    assert_eq!(kit.launch("2026-12").amount(), 250_000);
    assert_eq!(kit.launch("2027-01").amount(), 270_000);
    let set: Vec<_> = kit
        .world
        .store
        .actions()
        .into_iter()
        .filter(|action| action.action == "staff.employee.salary_set")
        .collect();
    assert_eq!(set.len(), 2);
    assert_eq!(set[1].before.as_ref().unwrap()["amount"], 250_000);
    assert_eq!(set[1].after.as_ref().unwrap()["amount"], 270_000);
}

#[tokio::test]
async fn the_choice_of_the_day_list_is_audited_and_changes_no_salary_nor_launch() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    let launches = kit.world.store.launches();
    let requested = kit.count("EmployeeSalaryLaunchRequested");

    for choice in [Some(false), None] {
        let launched = kit
            .update(
                "2026-11-04",
                UpdateEmployeeRequest {
                    expected_to_punch: Some(choice),
                    ..UpdateEmployeeRequest::new(cassio.id())
                },
            )
            .await
            .unwrap();

        assert!(launched.is_empty());
        let saved = kit.world.store.employee(cassio.id()).unwrap();
        assert_eq!(saved.expected_to_punch(), choice);
        assert_eq!(saved.salary(), cassio.salary());
        assert_eq!(kit.world.store.launches(), launches);
        assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), requested);
    }

    let history: Vec<_> = kit
        .world
        .store
        .actions()
        .into_iter()
        .filter(|action| action.action == "staff.employee.update")
        .map(|action| {
            (
                action.before.unwrap()["expected_to_punch"].clone(),
                action.after.unwrap()["expected_to_punch"].clone(),
            )
        })
        .collect();
    let (empty, no) = (serde_json::Value::Null, serde_json::json!(false));
    assert_eq!(history, [(empty.clone(), no.clone()), (no, empty)]);
}

#[tokio::test]
async fn an_existing_employee_gets_a_salary_on_update_and_launches_from_that_month() {
    let kit = Kit::new();
    let maria = kit.world.maria.clone();

    let launched = kit
        .update(
            "2026-11-04",
            UpdateEmployeeRequest {
                salary: Some(Some(180_000)),
                salary_category_id: Some(Some(kit.world.salary_category)),
                ..UpdateEmployeeRequest::new(maria.id())
            },
        )
        .await
        .unwrap();
    let without_category = kit
        .update(
            "2026-11-04",
            UpdateEmployeeRequest {
                salary: Some(Some(180_000)),
                ..UpdateEmployeeRequest::new(kit.world.jose.id())
            },
        )
        .await;

    let months: Vec<String> = launched
        .iter()
        .map(|launch| launch.due_month().label())
        .collect();
    assert_eq!(months, ["2026-11", "2026-12"]);
    assert_eq!(invalid_field(without_category), "salary_category_id");
    assert!(
        kit.world
            .store
            .employee(kit.world.antonio.id())
            .unwrap()
            .salary()
            .is_none()
    );
}

#[tokio::test]
async fn the_salary_is_never_cleared_and_not_set_on_a_terminated_employee() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    let maria = kit.world.maria.clone();
    kit.world.store.update_employee(maria.id(), |maria| {
        maria.change_termination(Some(date("2026-10-31")))
    });

    let cleared = kit
        .update(
            "2026-11-05",
            UpdateEmployeeRequest {
                salary: Some(None),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await;
    let terminated = kit
        .update(
            "2026-11-05",
            UpdateEmployeeRequest {
                salary: Some(Some(100_000)),
                salary_category_id: Some(Some(kit.world.salary_category)),
                ..UpdateEmployeeRequest::new(maria.id())
            },
        )
        .await;
    let diarista = kit
        .update(
            "2026-11-05",
            UpdateEmployeeRequest {
                pay_day: Some(Some(10)),
                ..UpdateEmployeeRequest::new(kit.world.antonio.id())
            },
        )
        .await;

    let message = |result: Result<Vec<SalaryLaunch>, UseCaseError>| match result {
        Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid { field, message })) => {
            (field, message)
        }
        other => panic!("expected invalid, got {other:?}"),
    };
    assert_eq!(message(cleared), ("salary", STOP_MESSAGE.to_string()));
    assert_eq!(
        message(terminated),
        ("salary", TERMINATED_MESSAGE.to_string())
    );
    assert_eq!(invalid_field(diarista), "pay_day");
}

#[tokio::test]
async fn a_salary_change_needs_employee_payment_read_and_create_and_an_expense_category() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;
    let usecase = kit.update_usecase("2026-11-05");
    let change = || UpdateEmployeeRequest {
        salary: Some(Some(300_000)),
        ..UpdateEmployeeRequest::new(cassio.id())
    };

    for granted in [
        &["employee:update"][..],
        &["employee:update", "employee_payment:read"][..],
    ] {
        assert!(matches!(
            usecase
                .handle(&member(kit.world.company_id, granted), change())
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
    let income = usecase
        .handle(
            &kit.actor(),
            UpdateEmployeeRequest {
                salary_category_id: Some(Some(kit.world.income_category)),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await;
    assert_eq!(rule_code(income), "category_kind_mismatch");
    assert!(
        usecase
            .handle(
                &member(
                    kit.world.company_id,
                    &[
                        "employee:update",
                        "employee_payment:read",
                        "employee_payment:create"
                    ],
                ),
                change(),
            )
            .await
            .is_ok()
    );
    let others = usecase
        .handle(
            &member(kit.world.company_id, &["employee:update"]),
            UpdateEmployeeRequest {
                job_title: Some("Encarregado".to_string()),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await
        .unwrap();
    assert!(!others.labels.salary_visible(), "the salary stays hidden");
}

#[tokio::test]
async fn terminating_and_removing_need_no_finance_permission() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;

    let response = TerminateEmployeeUseCase::new(
        kit.world.store.clone(),
        kit.world.store.clone(),
        Arc::new(kit.world.partners()),
        Arc::new(kit.world.memberships()),
        kit.world.salary_ports_at(clock("2026-11-10")),
    )
    .handle(
        &member(kit.world.company_id, &["employee:update"]),
        TerminateEmployeeRequest {
            id: cassio.id(),
            terminated_on: Some(date("2026-10-31")),
        },
    )
    .await
    .unwrap();

    assert_eq!(response.withdrawn_months.len(), 1);
    assert!(!response.labels.salary_visible());
    assert_eq!(kit.launch("2026-12").status(), Withdrawing);
}

#[tokio::test]
async fn a_pj_hired_in_november_starts_with_december_and_january_on_his_day() {
    let kit = Kit::new();

    kit.register(
        "2026-11-04",
        RegisterEmployeeRequest {
            kind: Some("contractor".to_string()),
            pay_day: Some(28),
            salary: Some(400_000),
            ..kit.registered(0, "2026-11-01")
        },
    )
    .await;

    let dates: Vec<NaiveDate> = kit
        .world
        .store
        .launches()
        .iter()
        .map(SalaryLaunch::due_on)
        .collect();
    assert_eq!(dates, [date("2026-12-28"), date("2027-01-28")]);
}

#[tokio::test]
async fn the_job_launches_nothing_new_for_removed_diarista_and_salaryless_employees() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.remove("2026-11-05", &cassio).await;

    let run = kit.job("2026-12-01").await;

    // The removed employee is visited only for his stuck requests (DB L2).
    assert_eq!((run.employees, run.launched, run.retried), (1, 0, 2));
    for month in ["2026-11", "2026-12"] {
        kit.answer(LedgerCommand::Rejected {
            launch_id: kit.launch(month).id(),
            code: "not_found".to_string(),
        })
        .await;
    }
    let after = kit.job("2026-12-02").await;
    assert_eq!((after.employees, after.launched), (0, 0));
}

#[tokio::test]
async fn the_launched_months_come_newest_first_with_what_finance_holds() {
    use super::launches::{ListSalaryLaunchesRequest, ListSalaryLaunchesUseCase};
    use crate::application::ports::finance_directory::DirectorySalaryPayment;

    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    let november = kit.launch("2026-11");
    let (payment, title) = (Uuid::now_v7(), Uuid::now_v7());
    kit.answer(LedgerCommand::Registered {
        launch_id: november.id(),
        employee_payment_id: payment,
        title_id: title,
    })
    .await;
    kit.answer(LedgerCommand::Rejected {
        launch_id: kit.launch("2026-12").id(),
        code: "category_kind_mismatch".to_string(),
    })
    .await;
    let finance = kit.world.finance().payment(
        kit.world.company_id,
        november.id(),
        DirectorySalaryPayment {
            employee_payment_id: payment,
            payment_status: "registered".to_string(),
            title_id: Some(title),
            title_status: Some("open".to_string()),
            open_amount: Some(250_000),
            title_next_due_on: Some(date("2026-11-07")),
            title_overdue: Some(false),
        },
    );
    let usecase = ListSalaryLaunchesUseCase::new(
        kit.world.store.clone(),
        kit.world.store.clone(),
        Arc::new(finance),
    );
    let request = || ListSalaryLaunchesRequest {
        employee_id: cassio.id(),
        page: None,
        per_page: None,
    };

    let found = usecase.handle(&kit.actor(), request()).await.unwrap();
    let reader = usecase
        .handle(&member(kit.world.company_id, &["employee:read"]), request())
        .await;
    let elsewhere = usecase.handle(&owner(Uuid::now_v7()), request()).await;

    let months: Vec<String> = found
        .data
        .iter()
        .map(|launch| launch.due_month().label())
        .collect();
    assert_eq!(months, ["2026-12", "2026-11"]);
    assert_eq!(found.meta.total, 2);
    assert_eq!(found.payments[&november.id()].open_amount, Some(250_000));
    assert_eq!(
        found.data[0].rejection_code(),
        Some("category_kind_mismatch")
    );
    assert!(super::launches::failure_message("category_kind_mismatch").contains("despesa"));
    assert!(matches!(
        reader,
        Err(UseCaseError::Forbidden("employee_payment:read"))
    ));
    assert!(matches!(elsewhere, Err(UseCaseError::NotFound("employee"))));
}

// QA [Backend], ADR 0015 S1: the due dates and the window, independently computed.
mod qa {
    use crate::enterprise::value_objects::month::Month;
    use crate::enterprise::value_objects::salary::{SalaryDueRule, salary_window};

    use super::*;

    fn month(text: &str) -> Month {
        Month::parse(text).unwrap()
    }

    #[test]
    fn qa_fifth_business_day_counts_saturdays_and_skips_only_national_holidays() {
        let rule = SalaryDueRule::FifthBusinessDay;
        for (due_month, expected) in [
            // 01 Tue, 07/09 later: 1,2,3,4,5(Sat).
            ("2026-09", "2026-09-05"),
            // Corpus Christi (04/06) is a ponto facultativo: it counts.
            ("2026-06", "2026-06-05"),
            // 01/05 Saturday holiday, 02 Sunday: 3..7.
            ("2027-05", "2027-05-07"),
            // 01 Monday, 02/11 Finados: 1,3,4,5,6(Sat).
            ("2027-11", "2027-11-06"),
            // 01/01 Saturday holiday: 3..7.
            ("2028-01", "2028-01-07"),
            // 01/01 Friday holiday, 02 Saturday counts: 2,4,5,6,7.
            ("2027-01", "2027-01-07"),
            // Good Friday 26/03/2027 is after the 5th; 01 Mon..05 Fri.
            ("2027-03", "2027-03-05"),
            // Carnival 2026 (16-17/02) after the 5th: 2..6 (01 is Sunday).
            ("2026-02", "2026-02-06"),
        ] {
            assert_eq!(
                rule.due_on(month(due_month)).unwrap(),
                date(expected),
                "{due_month}"
            );
        }
    }

    #[test]
    fn qa_a_pj_day_never_shifts() {
        for (day, due_month, expected) in [
            (10, "2027-01", "2027-01-10"), // Sunday
            (2, "2026-11", "2026-11-02"),  // Finados
            (25, "2026-12", "2026-12-25"), // Christmas
            (1, "2027-01", "2027-01-01"),  // New Year
        ] {
            assert_eq!(
                SalaryDueRule::FixedDay(day)
                    .due_on(month(due_month))
                    .unwrap(),
                date(expected)
            );
        }
    }

    #[test]
    fn qa_the_window_follows_the_derived_rule() {
        let window = |starts: &str, admitted: &str, terminated: Option<&str>, today: &str| {
            salary_window(
                month(starts),
                date(admitted),
                terminated.map(date),
                date(today),
            )
            .map(|(first, last)| (first.label(), last.label()))
        };
        let pair = |a: &str, b: &str| Some((a.to_string(), b.to_string()));

        // Salary set in November on an old employee: due Nov (Oct's) and Dec.
        assert_eq!(
            window("2026-11", "2024-03-01", None, "2026-11-20"),
            pair("2026-11", "2026-12")
        );
        // A hire admitted in November: Dec and Jan.
        assert_eq!(
            window("2026-11", "2026-11-15", None, "2026-11-15"),
            pair("2026-12", "2027-01")
        );
        // Same hire after the month turns: current + next.
        assert_eq!(
            window("2026-11", "2026-11-15", None, "2027-01-01"),
            pair("2026-12", "2027-02")
        );
        // Admission on 01/12 registered in November: only January (December's) inside
        // the two-ahead cap.
        assert_eq!(
            window("2026-11", "2026-12-01", None, "2026-11-20"),
            pair("2027-01", "2027-01")
        );
        // Admission two months ahead: nothing yet.
        assert_eq!(window("2026-11", "2027-01-10", None, "2026-11-20"), None);
        // Terminated on 30/11: December (pays November) kept, January never.
        assert_eq!(
            window("2026-11", "2024-03-01", Some("2026-11-30"), "2026-12-01"),
            pair("2026-11", "2026-12")
        );
        // Terminated on 31/10 with the salary set in November: November only.
        assert_eq!(
            window("2026-11", "2024-03-01", Some("2026-10-31"), "2026-11-10"),
            pair("2026-11", "2026-11")
        );
        // Terminated before the salary's first due month: nothing.
        assert_eq!(
            window("2026-12", "2024-03-01", Some("2026-10-31"), "2026-12-01"),
            None
        );
    }

    #[tokio::test]
    async fn qa_registering_on_20_11_launches_november_overdue_and_december() {
        let kit = Kit::new();
        let cassio = kit
            .register(
                "2026-11-20",
                RegisterEmployeeRequest {
                    previous_month_paid: Some(false),
                    ..kit.registered(250_000, "2024-03-01")
                },
            )
            .await;

        let mut rows: Vec<SalaryLaunch> = kit
            .world
            .store
            .launches()
            .into_iter()
            .filter(|launch| launch.employee_id() == cassio.id())
            .collect();
        rows.sort_by_key(SalaryLaunch::due_month);
        assert_eq!(
            rows.iter()
                .map(|launch| (launch.due_month().label(), launch.due_on()))
                .collect::<Vec<_>>(),
            [
                ("2026-11".to_string(), date("2026-11-07")),
                ("2026-12".to_string(), date("2026-12-05")),
            ]
        );
    }
}

// ---- Delta 1 (gates on d12e6b6a; Erratum 2) ----

impl Kit {
    async fn answer_at(&self, command: LedgerCommand, answered_at: DateTime<Utc>) -> bool {
        RecordSalaryAnswerUseCase::new(self.world.store.clone())
            .handle(
                &system(self.world.company_id),
                RecordSalaryAnswerRequest {
                    command,
                    inbox: inbox("staff.test"),
                    answered_at,
                },
            )
            .await
            .unwrap()
            .data
    }
}

/// CR M1 / QA M-1.
#[tokio::test]
async fn moving_the_admission_past_a_launched_month_is_refused_with_the_latest_date() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;

    let refused = kit
        .update(
            "2026-11-05",
            UpdateEmployeeRequest {
                admitted_on: Some(date("2026-11-03")),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await;
    kit.register_all().await;
    let allowed = kit
        .update(
            "2026-11-05",
            UpdateEmployeeRequest {
                admitted_on: Some(date("2026-10-31")),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await;

    match refused {
        Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid { field, message })) => {
            assert_eq!(field, "admitted_on");
            assert_eq!(
                message,
                "O salário de 10/2026 já está nos lançamentos deste funcionário. A admissão pode ir até 31/10/2026."
            );
        }
        other => panic!("expected invalid admitted_on, got {other:?}"),
    }
    assert!(allowed.is_ok());
    assert_eq!(
        kit.months(),
        pairs(&[("2026-11", Launched), ("2026-12", Launched)])
    );
}

#[tokio::test]
async fn moving_the_admission_is_free_past_withdrawn_months_only() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    for month in ["2026-11", "2026-12"] {
        kit.answer(LedgerCommand::Rejected {
            launch_id: kit.launch(month).id(),
            code: "not_found".to_string(),
        })
        .await;
    }
    kit.remove("2026-11-05", &cassio).await;

    assert_eq!(
        kit.months(),
        pairs(&[("2026-11", Withdrawn), ("2026-12", Withdrawn)])
    );
}

/// Sec L-1.
#[tokio::test]
async fn undoing_a_termination_or_moving_the_admission_of_a_salaried_employee_needs_the_salary_permissions()
 {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.terminate("2026-11-10", &cassio, "2026-10-31").await;
    let usecase = kit.update_usecase("2026-11-11");
    let manager = member(kit.world.company_id, &["employee:update"]);

    let undo = usecase
        .handle(
            &manager,
            UpdateEmployeeRequest {
                terminated_on: Some(None),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await;
    let later = usecase
        .handle(
            &manager,
            UpdateEmployeeRequest {
                terminated_on: Some(Some(date("2026-11-30"))),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await;
    let admission = usecase
        .handle(
            &manager,
            UpdateEmployeeRequest {
                admitted_on: Some(date("2024-02-01")),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await;
    let earlier = usecase
        .handle(
            &manager,
            UpdateEmployeeRequest {
                terminated_on: Some(Some(date("2026-10-30"))),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await;
    let diarista = usecase
        .handle(
            &manager,
            UpdateEmployeeRequest {
                admitted_on: Some(date("2024-05-01")),
                ..UpdateEmployeeRequest::new(kit.world.antonio.id())
            },
        )
        .await;
    let with_permissions = usecase
        .handle(
            &member(
                kit.world.company_id,
                &[
                    "employee:update",
                    "employee_payment:read",
                    "employee_payment:create",
                ],
            ),
            UpdateEmployeeRequest {
                terminated_on: Some(None),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await;

    for result in [undo, later, admission] {
        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("employee_payment:read"))
        ));
    }
    assert!(
        earlier.is_ok(),
        "moving the termination earlier only withdraws"
    );
    assert!(diarista.is_ok());
    assert!(with_permissions.is_ok());
}

/// CR L1: a refusal of an earlier attempt, redelivered after the month was asked again.
#[tokio::test]
async fn a_late_rejected_after_a_retry_does_not_override_it() {
    let kit = Kit::new();
    kit.cassio("2026-11-04").await;
    let november = kit.launch("2026-11");
    kit.answer_at(
        LedgerCommand::Rejected {
            launch_id: november.id(),
            code: "not_found".to_string(),
        },
        moment("2026-11-04"),
    )
    .await;
    kit.job("2026-11-05").await;
    let (payment, title) = (Uuid::now_v7(), Uuid::now_v7());

    let late = kit
        .answer_at(
            LedgerCommand::Rejected {
                launch_id: november.id(),
                code: "invalid".to_string(),
            },
            moment("2026-11-04") + Duration::minutes(1),
        )
        .await;
    kit.answer_at(
        LedgerCommand::Registered {
            launch_id: november.id(),
            employee_payment_id: payment,
            title_id: title,
        },
        moment("2026-11-05"),
    )
    .await;

    assert!(!late);
    let stored = kit.launch("2026-11");
    assert_eq!(stored.status(), Launched);
    assert_eq!(stored.employee_payment_id(), Some(payment));
    assert_eq!(stored.rejection_code(), Some("not_found"));
}

/// DB L2 / QA L-1: a removed employee's stuck request is re-sent, so purge ends.
#[tokio::test]
async fn a_removed_employees_stuck_request_is_sent_again_until_finance_answers() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.remove("2026-11-04", &cassio).await;

    let run = kit.job("2026-11-06").await;

    assert_eq!(run.retried, 2);
    assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), 4);
    assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), 0);
    for month in ["2026-11", "2026-12"] {
        kit.answer(LedgerCommand::Rejected {
            launch_id: kit.launch(month).id(),
            code: "not_found".to_string(),
        })
        .await;
    }
    kit.purge(&cassio).await.unwrap();
}

/// DB L2: also an employee terminated before the previous month.
#[tokio::test]
async fn a_long_terminated_employees_stuck_request_is_sent_again() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.terminate("2026-11-04", &cassio, "2026-10-31").await;

    let run = kit.job("2027-02-01").await;

    assert_eq!(run.retried, 2);
    assert_eq!(run.launched, 0);
}

/// QA L-2: the refused month that pays the termination month is asked again after the
/// month turn.
#[tokio::test]
async fn a_refused_last_salary_is_asked_again_after_the_month_turn() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.answer(LedgerCommand::Rejected {
        launch_id: kit.launch("2026-11").id(),
        code: "category_kind_mismatch".to_string(),
    })
    .await;
    kit.terminate("2026-11-04", &cassio, "2026-10-31").await;
    assert_eq!(kit.launch("2026-11").status(), Rejected);

    let run = kit.job("2027-01-10").await;

    assert_eq!(run.retried, 2, "November asked again, December re-sent");
    assert_eq!(kit.launch("2026-11").status(), Requested);
    assert_eq!(kit.launch("2026-11").reference_month().label(), "2026-10");
}

/// CR L2.
#[tokio::test]
async fn a_partner_purge_withdraws_the_live_launches_and_drops_the_terms() {
    use crate::application::usecases::employee::clear_purged_partner::{
        ClearPurgedPartnerRequest, ClearPurgedPartnerUseCase,
    };

    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.answer(LedgerCommand::Registered {
        launch_id: kit.launch("2026-11").id(),
        employee_payment_id: Uuid::now_v7(),
        title_id: Uuid::now_v7(),
    })
    .await;

    ClearPurgedPartnerUseCase::new(kit.world.store.clone())
        .handle(
            &system(kit.world.company_id),
            ClearPurgedPartnerRequest {
                partner_id: kit.world.cassio_partner,
                inbox: inbox("staff.PartnerPurged"),
            },
        )
        .await
        .unwrap();

    assert_eq!(
        kit.months(),
        pairs(&[("2026-11", Withdrawing), ("2026-12", Requested)])
    );
    assert!(kit.launch("2026-12").awaits_withdrawal());
    assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), 1);
    assert!(
        kit.world
            .store
            .employee(cassio.id())
            .unwrap()
            .salary()
            .is_none()
    );
}

/// Erratum 2, E2-3.
#[tokio::test]
async fn withdrawing_a_requested_launch_enqueues_no_withdrawal_until_registered() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.terminate("2026-11-04", &cassio, "2026-10-31").await;
    let other = Kit::new();
    let maria = other.cassio("2026-11-04").await;
    other.remove("2026-11-04", &maria).await;

    assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), 0, "terminate");
    assert_eq!(other.count("EmployeeSalaryLaunchWithdrawn"), 0, "remove");
    kit.answer(LedgerCommand::Registered {
        launch_id: kit.launch("2026-12").id(),
        employee_payment_id: Uuid::now_v7(),
        title_id: Uuid::now_v7(),
    })
    .await;
    for month in ["2026-11", "2026-12"] {
        other
            .answer(LedgerCommand::Registered {
                launch_id: other.launch(month).id(),
                employee_payment_id: Uuid::now_v7(),
                title_id: Uuid::now_v7(),
            })
            .await;
    }

    let withdrawn = kit.world.store.events_of("EmployeeSalaryLaunchWithdrawn");
    assert_eq!(withdrawn.len(), 1);
    assert_eq!(
        withdrawn[0].payload["launch_id"],
        serde_json::json!(kit.launch("2026-12").id())
    );
    assert_eq!(other.count("EmployeeSalaryLaunchWithdrawn"), 2);
}

/// Erratum 2, E2-3.
#[tokio::test]
async fn rejected_launch_withdraws_without_an_event() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.answer(LedgerCommand::Rejected {
        launch_id: kit.launch("2026-12").id(),
        code: "not_found".to_string(),
    })
    .await;

    let canceled = kit.terminate("2026-11-04", &cassio, "2026-10-31").await;

    assert_eq!(canceled, ["2026-12"]);
    assert_eq!(kit.launch("2026-12").status(), Withdrawn);
    assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), 0);
}

/// Erratum 2, E2-3.
#[tokio::test]
async fn stuck_requested_resend_never_follows_a_withdrawal() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.answer(LedgerCommand::Registered {
        launch_id: kit.launch("2026-11").id(),
        employee_payment_id: Uuid::now_v7(),
        title_id: Uuid::now_v7(),
    })
    .await;
    kit.terminate("2026-11-04", &cassio, "2026-10-31").await;
    assert!(kit.launch("2026-12").awaits_withdrawal());
    let requested_before = kit.count("EmployeeSalaryLaunchRequested");

    let run = kit.job("2026-11-06").await;

    assert_eq!(run.retried, 1, "only the requested December");
    let requests = kit.world.store.events_of("EmployeeSalaryLaunchRequested");
    assert_eq!(requests.len(), requested_before + 1);
    assert_eq!(
        requests.last().unwrap().payload["launch_id"],
        serde_json::json!(kit.launch("2026-12").id())
    );
    assert_eq!(kit.count("EmployeeSalaryLaunchWithdrawn"), 0);
    assert!(kit.launch("2026-12").awaits_withdrawal());
    assert_eq!(kit.launch("2026-11").status(), Launched);
}

/// Maestro ruling (delta 1b): POST /terminate moving a termination later is a salary write.
#[tokio::test]
async fn terminate_moving_a_termination_later_needs_the_salary_permissions() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    let usecase = |day: &str| {
        TerminateEmployeeUseCase::new(
            kit.world.store.clone(),
            kit.world.store.clone(),
            Arc::new(kit.world.partners()),
            Arc::new(kit.world.memberships()),
            kit.world.salary_ports_at(clock(day)),
        )
    };
    let manager = member(kit.world.company_id, &["employee:update"]);
    let terminate = |id, day: &str| TerminateEmployeeRequest {
        id,
        terminated_on: Some(date(day)),
    };

    let first = usecase("2026-11-10")
        .handle(&manager, terminate(cassio.id(), "2026-10-31"))
        .await;
    let later = usecase("2026-11-10")
        .handle(&manager, terminate(cassio.id(), "2026-11-30"))
        .await;
    let earlier = usecase("2026-11-10")
        .handle(&manager, terminate(cassio.id(), "2026-10-30"))
        .await;
    let allowed = usecase("2026-11-10")
        .handle(
            &member(
                kit.world.company_id,
                &[
                    "employee:update",
                    "employee_payment:read",
                    "employee_payment:create",
                ],
            ),
            terminate(cassio.id(), "2026-11-30"),
        )
        .await;
    let diarista = usecase("2026-11-10")
        .handle(&manager, terminate(kit.world.antonio.id(), "2026-11-30"))
        .await;
    let diarista_later = usecase("2026-11-10")
        .handle(&manager, terminate(kit.world.antonio.id(), "2026-12-15"))
        .await;

    assert!(first.is_ok(), "a first termination stays free");
    assert!(matches!(
        later,
        Err(UseCaseError::Forbidden("employee_payment:read"))
    ));
    assert!(earlier.is_ok(), "moving it earlier stays free");
    assert!(allowed.is_ok());
    assert!(
        diarista.is_ok() && diarista_later.is_ok(),
        "no salary, no finance permission"
    );
}

// ---- Delta 2 (Erratum 4, user answers 1a and 2a; CR D1-L1) ----

mod first_salary {
    use std::sync::atomic::Ordering;

    use super::*;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::usecases::employee::SalaryPorts;

    fn ports(kit: &Kit, finance: FakeFinanceDirectory, day: &str) -> SalaryPorts {
        SalaryPorts {
            ledger: kit.world.store.clone(),
            finance: Arc::new(finance),
            clock: clock(day),
        }
    }

    async fn register_with(kit: &Kit, finance: FakeFinanceDirectory, admitted_on: &str) {
        RegisterEmployeeUseCase::new(
            kit.world.store.clone(),
            Arc::new(kit.world.partners()),
            Arc::new(kit.world.memberships()),
            ports(kit, finance, "2026-11-04"),
        )
        .handle(&kit.actor(), kit.registered(250_000, admitted_on))
        .await
        .unwrap();
    }

    fn due_months(kit: &Kit) -> Vec<String> {
        kit.months().into_iter().map(|(month, _)| month).collect()
    }

    /// E4-1, none: no Salário payment for October → the payable due in November is launched.
    #[tokio::test]
    async fn without_a_payment_for_the_reference_month_this_months_payable_is_launched() {
        let kit = Kit::new();
        let finance = kit.world.finance();
        let calls = finance.salary_month_calls.clone();

        register_with(&kit, finance, "2024-03-01").await;

        assert_eq!(due_months(&kit), ["2026-11", "2026-12"]);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            2,
            "the first-set check and the launch guard (AC-33)"
        );
        let stored = kit.world.store.employees().into_iter().last().unwrap();
        assert_eq!(stored.salary().unwrap().starts_month().label(), "2026-11");
    }

    /// FOL F2b on update: the overdue month informed as paid is never launched, not even by
    /// the job, and a later change of the salary keeps the information.
    #[tokio::test]
    async fn a_previous_month_informed_as_paid_on_update_stays_out_of_the_schedule() {
        let kit = Kit::new();
        let maria = kit.world.maria.clone();
        let set = |salary| UpdateEmployeeRequest {
            salary: Some(Some(salary)),
            salary_category_id: Some(Some(kit.world.salary_category)),
            previous_month_paid: Some(true),
            ..UpdateEmployeeRequest::new(maria.id())
        };

        kit.update("2026-11-20", set(180_000)).await.unwrap();
        kit.register_all().await;
        kit.job("2026-11-21").await;
        kit.update("2026-11-22", set(190_000)).await.unwrap();

        assert_eq!(due_months(&kit), ["2026-12", "2027-01"]);
        let stored = kit.world.store.employee(maria.id()).unwrap();
        assert_eq!(
            stored
                .salary()
                .unwrap()
                .informed_paid_month()
                .map(|month| month.label())
                .as_deref(),
            Some("2026-10")
        );
        let sets: Vec<_> = kit
            .world
            .store
            .actions()
            .into_iter()
            .filter(|action| action.action == "staff.employee.salary_set")
            .map(|action| action.after.unwrap())
            .collect();
        assert_eq!(sets[0]["previous_month_paid"], true);
        assert!(sets[1].get("previous_month_paid").is_none());
    }

    /// Hired on 10/11, so his first month due is December; on 20/11 the admission moves back to
    /// 2024, which opens October's salary, due on 07/11.
    async fn moved_back(kit: &Kit, paid: Option<bool>) -> Result<Employee, UseCaseError> {
        let cassio = kit
            .register("2026-11-12", kit.registered(250_000, "2026-11-10"))
            .await;
        kit.register_all().await;
        kit.update(
            "2026-11-20",
            UpdateEmployeeRequest {
                admitted_on: Some(date("2024-03-01")),
                previous_month_paid: paid,
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await?;
        Ok(kit.world.store.employee(cassio.id()).unwrap())
    }

    #[tokio::test]
    async fn an_admission_moved_back_over_a_month_past_due_asks_before_launching_it() {
        let kit = Kit::new();

        let refused = moved_back(&kit, None).await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                code: "previous_month_unanswered",
                ..
            }))
        ));
        assert_eq!(due_months(&kit), ["2026-12", "2027-01"]);
    }

    #[tokio::test]
    async fn an_admission_moved_back_keeps_a_month_informed_as_paid_out_and_audits_the_answer() {
        let kit = Kit::new();

        let cassio = moved_back(&kit, Some(true)).await.unwrap();
        kit.job("2026-11-21").await;

        assert_eq!(due_months(&kit), ["2026-12", "2027-01"]);
        let terms = cassio.salary().unwrap();
        assert_eq!(terms.starts_month().label(), "2026-12");
        assert_eq!(
            terms.informed_paid_month().map(|month| month.label()),
            Some("2026-10".to_string())
        );
        let answer = kit
            .world
            .store
            .actions()
            .into_iter()
            .rfind(|action| action.action == "staff.employee.salary_set")
            .unwrap()
            .after
            .unwrap();
        assert_eq!(answer["previous_month"], "2026-10");
        assert_eq!(answer["previous_month_paid"], true);
    }

    #[tokio::test]
    async fn an_admission_moved_back_launches_a_month_not_paid_yet_as_overdue() {
        let kit = Kit::new();

        moved_back(&kit, Some(false)).await.unwrap();

        let mut months = due_months(&kit);
        months.sort();
        assert_eq!(months, ["2026-11", "2026-12", "2027-01"]);
        assert_eq!(kit.launch("2026-11").due_on(), date("2026-11-07"));
    }

    /// E4-1, one manual Salário for October → launches start next month.
    #[tokio::test]
    async fn a_salario_already_paid_for_the_reference_month_moves_the_start_to_next_month() {
        let kit = Kit::new();
        let finance = kit.world.finance().salary_paid(
            kit.world.company_id,
            kit.world.cassio_partner,
            date("2026-10-01"),
        );

        register_with(&kit, finance, "2024-03-01").await;

        assert_eq!(
            due_months(&kit),
            ["2026-12", "2027-01"],
            "still two open launches (Q1)"
        );
        let stored = kit.world.store.employees().into_iter().last().unwrap();
        assert_eq!(stored.salary().unwrap().starts_month().label(), "2026-12");
        assert_eq!(
            kit.world.store.actions()[1].after.as_ref().unwrap()["starts_month"],
            "2026-12"
        );
        kit.job("2026-12-01").await;
        assert_eq!(
            due_months(&kit),
            ["2026-12", "2027-01"],
            "the window refills"
        );
    }

    /// E4-1: a canceled manual payment or a Diária of that month counts as none (finance
    /// answers only registered Salário payments; the fake holds none), and a month outside
    /// the window or another company's payment doesn't count either.
    #[tokio::test]
    async fn a_payment_of_another_month_or_company_does_not_move_the_start() {
        let kit = Kit::new();
        let finance = kit
            .world
            .finance()
            .salary_paid(
                kit.world.company_id,
                kit.world.cassio_partner,
                date("2027-03-01"),
            )
            .salary_paid(Uuid::now_v7(), kit.world.cassio_partner, date("2026-10-01"));

        register_with(&kit, finance, "2024-03-01").await;

        assert_eq!(due_months(&kit), ["2026-11", "2026-12"]);
    }

    /// E4-1: a new hire admitted in the current month is never checked for the first-set
    /// rule; the launch guard (AC-33) still reads the port once.
    #[tokio::test]
    async fn a_new_hire_admitted_this_month_is_not_checked() {
        let kit = Kit::new();
        let finance = kit.world.finance().salary_paid(
            kit.world.company_id,
            kit.world.cassio_partner,
            date("2026-10-01"),
        );
        let calls = finance.salary_month_calls.clone();

        register_with(&kit, finance, "2026-11-02").await;

        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(due_months(&kit), ["2026-12", "2027-01"]);
    }

    /// E4-1 on update (AC-26): an existing employee gets his first salary; only the first
    /// set checks, a later change never does.
    #[tokio::test]
    async fn the_first_salary_on_update_checks_and_a_later_change_does_not() {
        let kit = Kit::new();
        let maria = kit.world.maria.clone();
        let finance = kit.world.finance().salary_paid(
            kit.world.company_id,
            maria.partner_id(),
            date("2026-10-01"),
        );
        let calls = finance.salary_month_calls.clone();
        let usecase = UpdateEmployeeUseCase::new(
            kit.world.store.clone(),
            kit.world.store.clone(),
            Arc::new(kit.world.partners()),
            Arc::new(kit.world.memberships()),
            ports(&kit, finance, "2026-11-04"),
        );

        let first = usecase
            .handle(
                &kit.actor(),
                UpdateEmployeeRequest {
                    salary: Some(Some(180_000)),
                    salary_category_id: Some(Some(kit.world.salary_category)),
                    ..UpdateEmployeeRequest::new(maria.id())
                },
            )
            .await
            .unwrap();
        kit.register_all().await;
        usecase
            .handle(
                &kit.actor(),
                UpdateEmployeeRequest {
                    salary: Some(Some(190_000)),
                    ..UpdateEmployeeRequest::new(maria.id())
                },
            )
            .await
            .unwrap();

        let months: Vec<String> = first
            .launched
            .iter()
            .map(|launch| launch.due_month().label())
            .collect();
        assert_eq!(months, ["2026-12", "2027-01"]);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            3,
            "first set: the first-set check and the guard; the later change: the guard only"
        );
        assert_eq!(
            kit.world
                .store
                .employee(maria.id())
                .unwrap()
                .salary()
                .unwrap()
                .starts_month()
                .label(),
            "2026-12"
        );
    }
}

/// FOL F2 (user 2026-12-29): admitted on 20/11 with R$ 3.000,00, November pays 11 of 30 days.
#[tokio::test]
async fn the_admission_month_is_launched_proportional_and_the_next_one_in_full() {
    let kit = Kit::new();

    kit.register("2026-11-20", kit.registered(300_000, "2026-11-20"))
        .await;

    let december = kit.launch("2026-12");
    assert_eq!(
        (december.amount(), december.worked_days()),
        (110_000, Some(11))
    );
    let january = kit.launch("2027-01");
    assert_eq!(
        (january.amount(), january.worked_days()),
        (300_000, Some(31))
    );
}

#[tokio::test]
async fn an_admission_on_the_first_day_launches_the_full_month() {
    let kit = Kit::new();

    kit.register("2026-11-04", kit.registered(300_000, "2026-11-01"))
        .await;

    assert_eq!(kit.launch("2026-12").amount(), 300_000);
}

#[tokio::test]
async fn a_raise_keeps_the_admission_month_proportional() {
    let kit = Kit::new();
    kit.register("2026-11-20", kit.registered(300_000, "2026-11-20"))
        .await;
    kit.register_all().await;

    kit.update(
        "2026-11-21",
        UpdateEmployeeRequest {
            salary: Some(Some(330_000)),
            ..UpdateEmployeeRequest::new(kit.launch("2026-12").employee_id())
        },
    )
    .await
    .unwrap();

    assert_eq!(kit.launch("2026-12").pending_amount(), Some(121_000));
    assert_eq!(kit.launch("2027-01").pending_amount(), Some(330_000));
}

#[tokio::test]
async fn a_corrected_admission_recounts_the_days_of_the_launched_month() {
    let kit = Kit::new();
    let cassio = kit
        .register("2026-11-20", kit.registered(300_000, "2026-11-20"))
        .await;
    let correct = || UpdateEmployeeRequest {
        admitted_on: Some(date("2026-11-16")),
        ..UpdateEmployeeRequest::new(cassio.id())
    };

    let pending = kit.update("2026-11-20", correct()).await;
    kit.register_all().await;
    kit.update("2026-11-20", correct()).await.unwrap();

    assert!(matches!(
        pending,
        Err(UseCaseError::Conflict {
            code: "salary_launch_pending",
            ..
        })
    ));
    let december = kit.launch("2026-12");
    assert_eq!(
        (december.worked_days(), december.pending_worked_days()),
        (Some(11), Some(15)),
        "the days wait for finance"
    );
    assert_eq!(december.pending_amount(), Some(150_000));
    assert_eq!(kit.launch("2027-01").pending_amount(), None);

    let change_id = december.amount_change_id().unwrap();
    kit.answer(LedgerCommand::AmountChanged {
        launch_id: december.id(),
        change_id,
        amount: 150_000,
    })
    .await;
    let december = kit.launch("2026-12");
    assert_eq!(
        (december.amount(), december.worked_days()),
        (150_000, Some(15))
    );
}

/// Salary review, 1: finance refuses the change of a paid month, which keeps its days too.
#[tokio::test]
async fn a_paid_month_keeps_its_days_when_finance_refuses_the_recount() {
    let kit = Kit::new();
    let cassio = kit
        .register("2026-11-20", kit.registered(300_000, "2026-11-20"))
        .await;
    kit.register_all().await;
    kit.update(
        "2026-11-20",
        UpdateEmployeeRequest {
            admitted_on: Some(date("2026-11-16")),
            ..UpdateEmployeeRequest::new(cassio.id())
        },
    )
    .await
    .unwrap();

    let december = kit.launch("2026-12");
    kit.answer(LedgerCommand::AmountChangeRefused {
        launch_id: december.id(),
        change_id: december.amount_change_id().unwrap(),
        code: "settled".to_string(),
    })
    .await;

    let december = kit.launch("2026-12");
    assert_eq!(
        (december.amount(), december.worked_days()),
        (110_000, Some(11))
    );
    assert_eq!(
        (december.pending_amount(), december.pending_worked_days()),
        (None, None)
    );
}

/// Salary review, 1: a raise over a waiting recount asks for the new salary of the new days.
#[tokio::test]
async fn a_raise_over_a_waiting_recount_keeps_the_new_days() {
    let kit = Kit::new();
    let cassio = kit
        .register("2026-11-20", kit.registered(300_000, "2026-11-20"))
        .await;
    kit.register_all().await;
    for request in [
        UpdateEmployeeRequest {
            admitted_on: Some(date("2026-11-16")),
            ..UpdateEmployeeRequest::new(cassio.id())
        },
        UpdateEmployeeRequest {
            salary: Some(Some(330_000)),
            ..UpdateEmployeeRequest::new(cassio.id())
        },
    ] {
        kit.update("2026-11-21", request).await.unwrap();
    }

    let december = kit.launch("2026-12");
    assert_eq!(december.pending_amount(), Some(165_000));
    assert_eq!(december.pending_worked_days(), Some(15));
}

/// Salary review, 3: admitted on 20/11 and terminated on 22/11 pays 3 days of November; the
/// termination undone, 11 days again.
#[tokio::test]
async fn a_termination_in_the_admission_month_pays_only_the_days_between() {
    let kit = Kit::new();
    let cassio = kit
        .register("2026-11-20", kit.registered(300_000, "2026-11-20"))
        .await;
    kit.register_all().await;

    let withdrawn = kit.terminate("2026-11-22", &cassio, "2026-11-22").await;

    assert_eq!(withdrawn, ["2027-01"]);
    let december = kit.launch("2026-12");
    assert_eq!(
        (december.pending_amount(), december.pending_worked_days()),
        (Some(30_000), Some(3))
    );

    kit.update(
        "2026-11-23",
        UpdateEmployeeRequest {
            terminated_on: Some(None),
            ..UpdateEmployeeRequest::new(cassio.id())
        },
    )
    .await
    .unwrap();

    let december = kit.launch("2026-12");
    assert_eq!(
        (december.pending_amount(), december.pending_worked_days()),
        (Some(110_000), Some(11))
    );
}

#[tokio::test]
async fn a_termination_in_another_month_keeps_the_days_of_every_month() {
    let kit = Kit::new();
    let cassio = kit
        .register("2026-11-20", kit.registered(300_000, "2026-11-20"))
        .await;
    kit.register_all().await;

    kit.terminate("2026-11-25", &cassio, "2026-12-10").await;

    let (december, january) = (kit.launch("2026-12"), kit.launch("2027-01"));
    assert_eq!(
        (december.pending_amount(), december.worked_days()),
        (None, Some(11))
    );
    assert_eq!(
        (january.pending_amount(), january.worked_days()),
        (None, Some(31))
    );
}

mod edit_amount {
    use super::*;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::finance_directory::DirectorySalaryPayment;
    use crate::application::usecases::employee::SalaryPorts;
    use crate::application::usecases::salary::edit_amount::{
        EditSalaryLaunchAmountRequest, EditSalaryLaunchAmountUseCase,
    };

    const WRITER: [&str; 3] = [
        "employee:read",
        "employee_payment:read",
        "employee_payment:create",
    ];

    async fn launched() -> (Kit, Employee) {
        let kit = Kit::new();
        let cassio = kit.cassio("2026-11-04").await;
        kit.register_all().await;
        (kit, cassio)
    }

    fn payment(kit: &Kit, due_month: &str, status: &str, title: &str) -> FakeFinanceDirectory {
        kit.world.finance().payment(
            kit.world.company_id,
            kit.launch(due_month).id(),
            DirectorySalaryPayment {
                employee_payment_id: Uuid::now_v7(),
                payment_status: status.to_string(),
                title_id: Some(Uuid::now_v7()),
                title_status: Some(title.to_string()),
                open_amount: Some(250_000),
                title_next_due_on: None,
                title_overdue: Some(false),
            },
        )
    }

    async fn edit(
        kit: &Kit,
        actor: &Actor,
        finance: FakeFinanceDirectory,
        request: EditSalaryLaunchAmountRequest,
    ) -> Result<SalaryLaunch, UseCaseError> {
        EditSalaryLaunchAmountUseCase::new(
            kit.world.store.clone(),
            SalaryPorts {
                ledger: kit.world.store.clone(),
                finance: Arc::new(finance),
                clock: clock("2026-11-10"),
            },
        )
        .handle(actor, request)
        .await
        .map(|response| response.data)
    }

    fn december(kit: &Kit, amount: i64) -> EditSalaryLaunchAmountRequest {
        let launch = kit.launch("2026-12");
        EditSalaryLaunchAmountRequest {
            employee_id: launch.employee_id(),
            launch_id: launch.id(),
            amount: Some(amount),
            reason: Some("Faltas de novembro".to_string()),
        }
    }

    async fn open_edit(kit: &Kit, amount: i64) -> Result<SalaryLaunch, UseCaseError> {
        edit(
            kit,
            &member(kit.world.company_id, &WRITER),
            payment(kit, "2026-12", "registered", "open"),
            december(kit, amount),
        )
        .await
    }

    async fn answer_change(kit: &Kit) {
        let launch = kit.launch("2026-12");
        kit.answer(LedgerCommand::AmountChanged {
            launch_id: launch.id(),
            change_id: launch.amount_change_id().unwrap(),
            amount: launch.pending_amount().unwrap(),
        })
        .await;
    }

    #[tokio::test]
    async fn an_open_month_is_edited_with_the_reason_and_both_amounts_in_the_audit() {
        let (kit, _) = launched().await;

        let edited = open_edit(&kit, 200_000).await.unwrap();

        assert_eq!(edited.pending_amount(), Some(200_000));
        assert_eq!(edited.scheduled_amount(), Some(250_000));
        assert_eq!(kit.count("EmployeeSalaryLaunchAmountChanged"), 1);
        let action = kit.world.store.actions().into_iter().next_back().unwrap();
        assert_eq!(action.action, "staff.employee.salary_launch_edit");
        assert_eq!(action.before.unwrap()["amount"], 250_000);
        let after = action.after.unwrap();
        assert_eq!(after["amount"], 200_000);
        assert_eq!(after["reason"], "Faltas de novembro");
        assert_eq!(
            action.personal_fields,
            ["/amount", "/scheduled_amount", "/reason"]
        );
        assert_eq!(
            action.read_permission.as_deref(),
            Some("employee_payment:read")
        );
    }

    #[tokio::test]
    async fn a_raise_leaves_an_edited_month_and_keeps_what_the_salary_gives() {
        let (kit, cassio) = launched().await;
        open_edit(&kit, 200_000).await.unwrap();
        answer_change(&kit).await;
        let version = kit.world.store.employee(cassio.id()).unwrap().version();

        kit.update(
            "2026-11-11",
            UpdateEmployeeRequest {
                salary: Some(Some(270_000)),
                salary_starts_reference_month: Some(date("2026-11-01")),
                version: Some(version),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await
        .unwrap();

        let december = kit.launch("2026-12");
        assert_eq!(
            (december.amount(), december.pending_amount()),
            (200_000, None)
        );
        assert_eq!(december.scheduled_amount(), Some(270_000));
    }

    #[tokio::test]
    async fn an_edited_month_keeps_its_days_only_when_it_has_a_payment() {
        use crate::application::ports::finance_directory::DirectoryPaidSalary;

        for (has_settlement, days, scheduled) in [(true, 11, 110_000), (false, 15, 150_000)] {
            let kit = Kit::new();
            let cassio = kit
                .register("2026-11-20", kit.registered(300_000, "2026-11-20"))
                .await;
            kit.register_all().await;
            open_edit(&kit, 90_000).await.unwrap();
            answer_change(&kit).await;
            let finance = kit.world.finance().salary_payment(
                kit.world.company_id,
                cassio.partner_id(),
                DirectoryPaidSalary {
                    reference_month: date("2026-11-01"),
                    origin: "scheduled_salary".to_string(),
                    amount: 90_000,
                    has_settlement,
                },
            );

            UpdateEmployeeUseCase::new(
                kit.world.store.clone(),
                kit.world.store.clone(),
                Arc::new(kit.world.partners()),
                Arc::new(kit.world.memberships()),
                SalaryPorts {
                    ledger: kit.world.store.clone(),
                    finance: Arc::new(finance),
                    clock: clock("2026-11-20"),
                },
            )
            .handle(
                &kit.actor(),
                UpdateEmployeeRequest {
                    admitted_on: Some(date("2026-11-16")),
                    ..UpdateEmployeeRequest::new(cassio.id())
                },
            )
            .await
            .unwrap();

            let december = kit.launch("2026-12");
            assert_eq!(december.amount(), 90_000);
            assert_eq!(december.worked_days(), Some(days));
            assert_eq!(december.pending_worked_days(), None);
            assert_eq!(december.scheduled_amount(), Some(scheduled));
        }
    }

    #[tokio::test]
    async fn the_last_month_of_a_terminated_employee_is_edited() {
        let (kit, cassio) = launched().await;
        kit.terminate("2026-11-10", &cassio, "2026-11-10").await;

        let edited = open_edit(&kit, 90_000).await.unwrap();

        assert_eq!(edited.pending_amount(), Some(90_000));
    }

    #[tokio::test]
    async fn a_month_with_a_settlement_or_a_canceled_payment_is_refused() {
        let (kit, _) = launched().await;
        let actor = owner(kit.world.company_id);

        for (status, title, expected) in [
            ("registered", "partial", "salary_launch_settled"),
            ("registered", "settled", "salary_launch_settled"),
            ("canceled", "open", "salary_launch_not_editable"),
        ] {
            let refused = edit(
                &kit,
                &actor,
                payment(&kit, "2026-12", status, title),
                december(&kit, 200_000),
            )
            .await;
            assert!(matches!(
                refused,
                Err(UseCaseError::Domain(shared_kernel::DomainError::Rule { code, .. }))
                    if code == expected
            ));
        }
        assert_eq!(kit.launch("2026-12").pending_amount(), None);
    }

    #[tokio::test]
    async fn a_change_still_waiting_for_finance_is_a_conflict() {
        let (kit, _) = launched().await;
        open_edit(&kit, 200_000).await.unwrap();

        assert!(matches!(
            open_edit(&kit, 210_000).await,
            Err(UseCaseError::Conflict {
                code: "salary_launch_pending",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn the_amount_and_the_reason_are_required() {
        let (kit, _) = launched().await;
        let actor = owner(kit.world.company_id);
        let field = |result: Result<SalaryLaunch, UseCaseError>| match result {
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid { field, .. })) => field,
            other => panic!("expected invalid, got {:?}", other.err()),
        };

        for amount in [None, Some(0)] {
            let request = EditSalaryLaunchAmountRequest {
                amount,
                ..december(&kit, 1)
            };
            assert_eq!(
                field(edit(&kit, &actor, kit.world.finance(), request).await),
                "amount"
            );
        }
        let request = EditSalaryLaunchAmountRequest {
            reason: Some(" ".to_string()),
            ..december(&kit, 200_000)
        };
        assert_eq!(
            field(edit(&kit, &actor, kit.world.finance(), request).await),
            "reason"
        );
    }

    #[tokio::test]
    async fn needs_both_salary_permissions_and_stays_in_the_company() {
        let (kit, _) = launched().await;

        let reader = member(
            kit.world.company_id,
            &["employee:read", "employee_payment:read"],
        );
        let forbidden = edit(&kit, &reader, kit.world.finance(), december(&kit, 200_000)).await;
        let elsewhere = edit(
            &kit,
            &owner(Uuid::now_v7()),
            kit.world.finance(),
            december(&kit, 200_000),
        )
        .await;
        let of_another = edit(
            &kit,
            &owner(kit.world.company_id),
            kit.world.finance(),
            EditSalaryLaunchAmountRequest {
                employee_id: kit.world.maria.id(),
                ..december(&kit, 200_000)
            },
        )
        .await;

        assert!(matches!(
            forbidden,
            Err(UseCaseError::Forbidden("employee_payment:create"))
        ));
        assert!(matches!(elsewhere, Err(UseCaseError::NotFound("employee"))));
        assert!(matches!(
            of_another,
            Err(UseCaseError::NotFound("salary_launch"))
        ));
    }
}

/// Erratum 4, E4-2 (2a): the termination month is launched in full, no proration.
#[tokio::test]
async fn a_mid_month_termination_keeps_the_full_salary_of_the_termination_month() {
    let kit = Kit::new();
    let cassio = kit.cassio("2026-11-04").await;
    kit.register_all().await;

    let canceled = kit.terminate("2026-11-10", &cassio, "2026-11-15").await;

    assert!(canceled.is_empty(), "December pays November and stays");
    let december = kit.launch("2026-12");
    assert_eq!(december.reference_month().label(), "2026-11");
    assert_eq!(december.amount(), 250_000);
    assert_eq!(december.status(), Launched);
}

/// CR D1-L1: the admission check also runs inside `decide`, on the locked rows.
#[test]
fn decide_refuses_an_admission_past_a_held_month_on_the_locked_rows() {
    use crate::enterprise::services::salary_ledger::decide;
    use crate::enterprise::value_objects::month::Month;
    use crate::enterprise::value_objects::salary::{PlannedMonth, SalaryChange, SalaryTerms};

    let world = World::new();
    let mut employee = world.jose.clone();
    let terms = SalaryTerms::apply(
        employee.kind(),
        None,
        &SalaryChange {
            amount: Some(Some(250_000)),
            pay_day: None,
            category_id: Some(Some(world.salary_category)),
        },
        true,
        Month::parse("2026-11").unwrap(),
    )
    .unwrap();
    employee.set_salary(terms);
    let november = Month::parse("2026-11").unwrap();
    let held = SalaryLaunch::new(
        employee.company_id(),
        employee.id(),
        employee.salary().unwrap(),
        PlannedMonth {
            due_month: november,
            reference_month: november.previous(),
            due_on: date("2026-11-07"),
        },
        moment("2026-11-04"),
    );
    employee.change_admission(date("2026-11-03"));
    let command = LedgerCommand::Reconcile {
        today: date("2026-11-05"),
        retry_rejected: false,
        paid: Default::default(),
        with_payment: Default::default(),
        raise: None,
    };

    let refused = decide(
        &employee,
        std::slice::from_ref(&held),
        &Default::default(),
        &Default::default(),
        &command,
        &owner(world.company_id),
        moment("2026-11-05"),
    );
    employee.change_admission(date("2026-10-31"));
    let allowed = decide(
        &employee,
        &[held],
        &Default::default(),
        &Default::default(),
        &command,
        &owner(world.company_id),
        moment("2026-11-05"),
    );

    assert!(matches!(
        refused,
        Err(shared_kernel::DomainError::Invalid {
            field: "admitted_on",
            ..
        })
    ));
    assert!(allowed.is_ok());
}

// ---- #74 S1: the duplicate guard (AC-33, AC-34, AC-36) ----

mod duplicate_guard {
    use super::*;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::usecases::employee::SalaryPorts;
    use crate::enterprise::services::salary_ledger::decide;
    use crate::enterprise::value_objects::month::Month;

    fn month(text: &str) -> Month {
        Month::parse(text).unwrap()
    }

    fn paid_by_hand(kit: &Kit, partner: Uuid, reference: &str) -> FakeFinanceDirectory {
        kit.world
            .finance()
            .salary_paid(kit.world.company_id, partner, date(reference))
    }

    async fn register_with(
        kit: &Kit,
        finance: FakeFinanceDirectory,
        partner: Uuid,
        day: &str,
    ) -> Employee {
        let mut request = kit.registered(250_000, "2024-03-01");
        request.partner_id = partner;
        RegisterEmployeeUseCase::new(
            kit.world.store.clone(),
            Arc::new(kit.world.partners().with(
                kit.world.company_id,
                kit.world.pedro_partner,
                "Pedro Alves",
                "71428793860",
                &[shared_kernel::value_objects::PartnerType::Employee],
            )),
            Arc::new(kit.world.memberships()),
            SalaryPorts {
                ledger: kit.world.store.clone(),
                finance: Arc::new(finance),
                clock: clock(day),
            },
        )
        .handle(&kit.actor(), request)
        .await
        .unwrap()
        .data
    }

    fn due_months_of(kit: &Kit, employee: &Employee) -> Vec<String> {
        kit.world
            .store
            .launches()
            .into_iter()
            .filter(|launch| launch.employee_id() == employee.id())
            .map(|launch| launch.due_month().label())
            .collect()
    }

    async fn reject_both(kit: &Kit) {
        for month in ["2026-11", "2026-12"] {
            kit.answer(LedgerCommand::Rejected {
                launch_id: kit.launch(month).id(),
                code: "not_found".to_string(),
            })
            .await;
        }
    }

    /// CR M1: a rejected month whose reference month a clerk paid by hand is not asked again.
    #[tokio::test]
    async fn a_rejected_month_paid_by_hand_is_not_asked_again_by_the_job() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        reject_both(&kit).await;
        let requests = kit.count("EmployeeSalaryLaunchRequested");

        let counts = kit
            .job_with(
                "2026-11-05",
                paid_by_hand(&kit, kit.world.cassio_partner, "2026-10-01"),
            )
            .await;

        assert_eq!(
            (counts.retried, counts.launched, counts.skipped_paid),
            (1, 0, 1)
        );
        assert_eq!(kit.launch("2026-11").status(), Rejected, "stays rejected");
        assert_eq!(kit.launch("2026-11").attempts(), 1, "no write");
        assert_eq!(kit.launch("2026-12").status(), Requested, "the unpaid one");
        assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), requests + 1);
    }

    /// CR M1: the natural fix of a rejection, a terms change, asks nothing for that month.
    #[tokio::test]
    async fn a_terms_change_does_not_ask_a_rejected_month_paid_by_hand() {
        let kit = Kit::new();
        let cassio = kit.cassio("2026-11-04").await;
        kit.answer(LedgerCommand::Rejected {
            launch_id: kit.launch("2026-11").id(),
            code: "not_found".to_string(),
        })
        .await;
        kit.answer(LedgerCommand::Registered {
            launch_id: kit.launch("2026-12").id(),
            employee_payment_id: Uuid::now_v7(),
            title_id: Uuid::now_v7(),
        })
        .await;
        let requests = kit.count("EmployeeSalaryLaunchRequested");
        let version = kit.world.store.employee(cassio.id()).unwrap().version();

        UpdateEmployeeUseCase::new(
            kit.world.store.clone(),
            kit.world.store.clone(),
            Arc::new(kit.world.partners()),
            Arc::new(kit.world.memberships()),
            SalaryPorts {
                ledger: kit.world.store.clone(),
                finance: Arc::new(paid_by_hand(&kit, kit.world.cassio_partner, "2026-10-01")),
                clock: clock("2026-11-05"),
            },
        )
        .handle(
            &kit.actor(),
            UpdateEmployeeRequest {
                salary: Some(Some(270_000)),
                version: Some(version),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await
        .unwrap();

        assert_eq!(kit.launch("2026-11").status(), Rejected);
        assert_eq!(kit.launch("2026-11").amount(), 250_000);
        assert_eq!(
            kit.count("EmployeeSalaryLaunchRequested"),
            requests,
            "the amount change of December is another event"
        );
    }

    /// AC-34 on a rejected row: the manual payment canceled → the next run asks again.
    #[tokio::test]
    async fn a_canceled_manual_payment_frees_the_rejected_month() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        reject_both(&kit).await;
        kit.job_with(
            "2026-11-05",
            paid_by_hand(&kit, kit.world.cassio_partner, "2026-10-01"),
        )
        .await;
        assert_eq!(kit.launch("2026-11").status(), Rejected);

        let counts = kit.job("2026-11-06").await;

        assert_eq!(counts.retried, 1);
        assert_eq!(kit.launch("2026-11").status(), Requested);
        assert_eq!(kit.launch("2026-11").attempts(), 2);
    }

    /// AC-34, the window does not slide: a month skipped for a manual payment that is
    /// canceled three months later is launched by the next job run.
    #[tokio::test]
    async fn a_manual_payment_canceled_months_later_frees_the_skipped_month() {
        let kit = Kit::new();
        register_with(
            &kit,
            paid_by_hand(&kit, kit.world.cassio_partner, "2026-11-01"),
            kit.world.cassio_partner,
            "2026-11-04",
        )
        .await;
        assert_eq!(kit.months().len(), 1, "December skipped, only November");
        let still_paid = kit
            .job_with(
                "2027-02-10",
                paid_by_hand(&kit, kit.world.cassio_partner, "2026-11-01"),
            )
            .await;
        assert_eq!(still_paid.skipped_paid, 1);
        assert!(!kit.months().iter().any(|(month, _)| month == "2026-12"));

        let canceled = kit.job("2027-02-11").await;

        assert!(canceled.launched >= 1);
        assert!(kit.months().iter().any(|(month, _)| month == "2026-12"));
        assert_eq!(kit.launch("2026-12").status(), Requested);
    }

    /// The existing behaviour holds when nothing is paid.
    #[tokio::test]
    async fn a_rejected_month_not_paid_is_still_asked_again() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        reject_both(&kit).await;

        let counts = kit
            .job_with(
                "2026-11-05",
                paid_by_hand(&kit, kit.world.cassio_partner, "2026-09-01"),
            )
            .await;

        assert_eq!((counts.retried, counts.skipped_paid), (2, 0));
    }

    #[test]
    fn decide_skips_a_paid_month_and_still_launches_the_next() {
        let world = World::new();
        let mut employee = world.jose.clone();
        let terms = crate::enterprise::value_objects::salary::SalaryTerms::apply(
            employee.kind(),
            None,
            &crate::enterprise::value_objects::salary::SalaryChange {
                amount: Some(Some(250_000)),
                pay_day: None,
                category_id: Some(Some(world.salary_category)),
            },
            true,
            month("2026-11"),
        )
        .unwrap();
        employee.set_salary(terms);
        let command = LedgerCommand::Job {
            today: date("2026-11-04"),
            paid: [month("2026-10")].into(),
            settled: Default::default(),
        };

        let effects = decide(
            &employee,
            &[],
            &Default::default(),
            &Default::default(),
            &command,
            &owner(world.company_id),
            moment("2026-11-04"),
        )
        .unwrap();

        let launched: Vec<String> = effects
            .inserted
            .iter()
            .map(|launch| launch.due_month().label())
            .collect();
        assert_eq!(launched, ["2026-12"]);
        assert_eq!(effects.skipped_paid, 1);
        assert_eq!(effects.events.len(), 1, "no event for the skipped month");
    }

    #[tokio::test]
    async fn the_job_skips_a_month_paid_by_hand_launches_the_next_and_is_idempotent() {
        let kit = Kit::new();
        let cassio = kit.cassio("2026-11-04").await;
        kit.register_all().await;
        let paid = || paid_by_hand(&kit, kit.world.cassio_partner, "2026-12-01");

        let december = kit.job_with("2026-12-01", paid()).await;
        let again = kit.job_with("2026-12-01", paid()).await;
        let january = kit.job_with("2027-01-01", paid()).await;

        assert_eq!((december.launched, december.skipped_paid), (0, 1));
        assert_eq!((again.launched, again.skipped_paid), (0, 1));
        assert_eq!((january.launched, january.skipped_paid), (1, 1));
        assert_eq!(
            due_months_of(&kit, &cassio),
            ["2026-11", "2026-12", "2027-02"],
            "no ledger row for the skipped month, the window moved on"
        );
    }

    #[tokio::test]
    async fn a_canceled_manual_payment_frees_the_month_for_the_next_run() {
        let kit = Kit::new();
        let cassio = kit.cassio("2026-11-04").await;
        kit.register_all().await;
        let skipped = kit
            .job_with(
                "2026-12-01",
                paid_by_hand(&kit, kit.world.cassio_partner, "2026-12-01"),
            )
            .await;

        let freed = kit.job_with("2026-12-02", kit.world.finance()).await;

        assert_eq!(skipped.skipped_paid, 1);
        assert_eq!((freed.launched, freed.skipped_paid), (1, 0));
        assert_eq!(
            due_months_of(&kit, &cassio),
            ["2026-11", "2026-12", "2027-01"]
        );
    }

    #[tokio::test]
    async fn one_employee_paid_by_hand_and_one_not_in_the_same_run() {
        let kit = Kit::new();
        let cassio = kit.cassio("2026-11-04").await;
        let pedro = register_with(
            &kit,
            kit.world.finance(),
            kit.world.pedro_partner,
            "2026-11-04",
        )
        .await;
        kit.register_all().await;

        let counts = kit
            .job_with(
                "2026-12-01",
                paid_by_hand(&kit, kit.world.cassio_partner, "2026-12-01"),
            )
            .await;

        assert_eq!((counts.launched, counts.skipped_paid), (1, 1));
        assert!(!due_months_of(&kit, &cassio).contains(&"2027-01".to_string()));
        assert!(due_months_of(&kit, &pedro).contains(&"2027-01".to_string()));
    }

    #[tokio::test]
    async fn the_guard_keys_on_the_reference_month_not_on_the_due_month() {
        let kit = Kit::new();

        let cassio = register_with(
            &kit,
            paid_by_hand(&kit, kit.world.cassio_partner, "2026-12-01"),
            kit.world.cassio_partner,
            "2026-11-04",
        )
        .await;

        assert_eq!(
            due_months_of(&kit, &cassio),
            ["2026-11", "2026-12"],
            "a salary due in December refers to November: only a payment of reference December blocks January"
        );
    }

    #[tokio::test]
    async fn a_reconcile_beyond_the_first_month_skips_a_paid_month() {
        let kit = Kit::new();

        let cassio = register_with(
            &kit,
            paid_by_hand(&kit, kit.world.cassio_partner, "2026-11-01"),
            kit.world.cassio_partner,
            "2026-11-04",
        )
        .await;

        assert_eq!(due_months_of(&kit, &cassio), ["2026-11"]);
    }

    #[tokio::test]
    async fn the_first_set_decision_of_ac_26_is_unchanged() {
        let kit = Kit::new();

        let cassio = register_with(
            &kit,
            paid_by_hand(&kit, kit.world.cassio_partner, "2026-10-01"),
            kit.world.cassio_partner,
            "2026-11-04",
        )
        .await;

        assert_eq!(due_months_of(&kit, &cassio), ["2026-12", "2027-01"]);
        assert_eq!(cassio.salary().unwrap().starts_month().label(), "2026-12");
    }

    #[tokio::test]
    async fn another_companys_payment_never_counts() {
        let kit = Kit::new();
        let cassio = kit.cassio("2026-11-04").await;
        kit.register_all().await;
        let elsewhere = kit.world.finance().salary_paid(
            Uuid::now_v7(),
            kit.world.cassio_partner,
            date("2026-12-01"),
        );

        let counts = kit.job_with("2026-12-01", elsewhere).await;

        assert_eq!((counts.launched, counts.skipped_paid), (1, 0));
        assert!(due_months_of(&kit, &cassio).contains(&"2027-01".to_string()));
    }

    #[tokio::test]
    async fn a_month_the_system_already_launched_is_never_withdrawn_or_redecided() {
        let kit = Kit::new();
        let cassio = kit.cassio("2026-11-04").await;
        kit.register_all().await;
        let before = kit.world.store.launches().len();

        let counts = kit
            .job_with(
                "2026-11-20",
                paid_by_hand(&kit, kit.world.cassio_partner, "2026-11-01").salary_paid(
                    kit.world.company_id,
                    kit.world.cassio_partner,
                    date("2026-10-01"),
                ),
            )
            .await;

        assert_eq!(
            (counts.launched, counts.retried, counts.skipped_paid),
            (0, 0, 0)
        );
        assert_eq!(kit.world.store.launches().len(), before);
        assert_eq!(
            kit.months(),
            pairs(&[("2026-11", Launched), ("2026-12", Launched)])
        );
        assert_eq!(due_months_of(&kit, &cassio), ["2026-11", "2026-12"]);
    }
}

mod other_record;
mod qa_s1_calibre;
mod qa_s1_guard;
mod stopped;

/// #74 S2, launch on settlement (ADR 0015 Change 1; AC-37 to AC-42).
mod settled {
    use shared_kernel::events::InboxEntry;

    use crate::application::usecases::employee::SalaryPorts;

    use super::super::settled::{LaunchOnSettlementRequest, LaunchOnSettlementUseCase};
    use super::*;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;

    fn paid_by_hand(kit: &Kit, partner: Uuid, reference: &str) -> FakeFinanceDirectory {
        kit.world
            .finance()
            .salary_paid(kit.world.company_id, partner, date(reference))
    }

    impl Kit {
        async fn settle_with(
            &self,
            day: &str,
            due_month: &str,
            finance: FakeFinanceDirectory,
            companies: FakeCompanyDirectory,
            entry: InboxEntry,
        ) -> bool {
            self.settle_launch(day, self.launch(due_month).id(), finance, companies, entry)
                .await
        }

        async fn settle_launch(
            &self,
            day: &str,
            launch_id: Uuid,
            finance: FakeFinanceDirectory,
            companies: FakeCompanyDirectory,
            inbox: InboxEntry,
        ) -> bool {
            LaunchOnSettlementUseCase::new(
                self.world.store.clone(),
                self.world.store.clone(),
                Arc::new(finance),
                Arc::new(companies),
                clock(day),
            )
            .handle(
                &system(self.world.company_id),
                LaunchOnSettlementRequest { launch_id, inbox },
            )
            .await
            .unwrap()
            .data
        }

        async fn settle(&self, day: &str, due_month: &str) -> bool {
            self.settle_with(
                day,
                due_month,
                self.world.finance(),
                self.world.companies(),
                inbox("staff.test"),
            )
            .await
        }

        fn due(&self) -> Vec<String> {
            self.months().into_iter().map(|(month, _)| month).collect()
        }
    }

    /// AC-37: payment 1 paid on 07/11 launches "Salário 12/2026", due 01/2027.
    #[tokio::test]
    async fn the_first_month_settled_launches_the_month_after_the_next() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        kit.register_all().await;

        let applied = kit.settle("2026-11-07", "2026-11").await;

        assert!(applied);
        assert_eq!(kit.due(), ["2026-11", "2026-12", "2027-01"]);
        let january = kit.launch("2027-01");
        assert_eq!(january.status(), Requested);
        assert_eq!(january.reference_month().label(), "2026-12");
        assert_eq!(january.due_on(), date("2027-01-07"));
        assert_eq!(january.amount(), 250_000);
        assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), 3);
        let audit = kit
            .world
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "staff.employee.salary_launch_settled")
            .unwrap();
        let after = audit.after.unwrap();
        assert_eq!(after["settled_due_month"], "2026-11");
        assert_eq!(after["launched_due_months"], serde_json::json!(["2027-01"]));
    }

    /// AC-39: December paid early in November → only January, not February.
    #[tokio::test]
    async fn the_cap_is_the_current_month_plus_two() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        kit.register_all().await;

        kit.settle("2026-11-10", "2026-12").await;

        assert_eq!(kit.due(), ["2026-11", "2026-12", "2027-01"]);
        assert!(!kit.due().contains(&"2027-02".to_string()));
        assert_eq!(
            kit.launch("2027-01").status(),
            Requested,
            "the one month within C + 2"
        );
    }

    /// AC-39 and AC-40: February is launched by the job when the month turns (the floor).
    #[tokio::test]
    async fn the_month_turn_still_launches_what_the_cap_held_back() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        kit.register_all().await;
        kit.settle("2026-11-10", "2026-12").await;

        let december = kit.job("2026-12-01").await;
        let january = kit.job("2027-01-01").await;

        assert_eq!(december.launched, 0, "the window is December and January");
        assert_eq!(january.launched, 1, "February joins the window in January");
        assert_eq!(kit.due(), ["2026-11", "2026-12", "2027-01", "2027-02"]);
    }

    /// AC-40: nothing settled → the job alone still launches C and C + 1.
    #[tokio::test]
    async fn without_a_settlement_the_job_launches_as_before() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        kit.register_all().await;

        kit.job("2026-12-01").await;

        assert_eq!(kit.due(), ["2026-11", "2026-12", "2027-01"]);
    }

    /// A repeated delivery (the inbox), a re-settlement after an estorno (a new event) and
    /// a settlement of the next month insert nothing twice (AC-41).
    #[tokio::test]
    async fn a_repeated_or_re_settled_event_inserts_nothing_more() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        kit.register_all().await;
        let entry = inbox("staff.test");
        let first = kit
            .settle_with(
                "2026-11-07",
                "2026-11",
                kit.world.finance(),
                kit.world.companies(),
                entry,
            )
            .await;
        let redelivered = kit
            .settle_with(
                "2026-11-07",
                "2026-11",
                kit.world.finance(),
                kit.world.companies(),
                entry,
            )
            .await;
        let re_settled = kit.settle("2026-11-09", "2026-11").await;

        assert_eq!((first, redelivered, re_settled), (true, false, false));
        assert_eq!(kit.due(), ["2026-11", "2026-12", "2027-01"]);
        assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), 3);
    }

    /// The event can overtake finance's `Registered` answer: the row is still `requested`
    /// and its month is known.
    #[tokio::test]
    async fn the_event_before_the_registered_answer_still_launches() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;

        kit.settle("2026-11-07", "2026-11").await;

        assert_eq!(kit.due(), ["2026-11", "2026-12", "2027-01"]);
    }

    /// AC-41, termination: the bound is the month that pays the termination month.
    #[tokio::test]
    async fn a_terminated_employee_gets_nothing_beyond_the_bound() {
        let kit = Kit::new();
        let cassio = kit.cassio("2026-11-04").await;
        kit.register_all().await;
        kit.terminate("2026-11-06", &cassio, "2026-11-30").await;

        let applied = kit.settle("2026-11-07", "2026-11").await;

        assert!(!applied);
        assert_eq!(kit.due(), ["2026-11", "2026-12"]);
    }

    /// The month right after a termination bound is not launched, the one inside still is.
    #[tokio::test]
    async fn a_termination_in_december_still_allows_january() {
        let kit = Kit::new();
        let cassio = kit.cassio("2026-11-04").await;
        kit.register_all().await;
        kit.terminate("2026-11-06", &cassio, "2026-12-20").await;

        kit.settle("2026-11-07", "2026-11").await;

        assert_eq!(kit.due(), ["2026-11", "2026-12", "2027-01"]);
    }

    /// A removed company gets no scheduled work: acknowledged, no write, and the event is
    /// not recorded as processed.
    #[tokio::test]
    async fn a_removed_company_is_acknowledged_without_a_write() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        kit.register_all().await;
        let before = kit.world.store.events().len();

        let applied = kit
            .settle_with(
                "2026-11-07",
                "2026-11",
                kit.world.finance(),
                FakeCompanyDirectory::default(),
                inbox("staff.test"),
            )
            .await;

        assert!(!applied);
        assert_eq!(kit.due(), ["2026-11", "2026-12"]);
        assert_eq!(kit.world.store.events().len(), before);
    }

    #[tokio::test]
    async fn an_unknown_launch_or_another_companys_launch_is_acknowledged() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        let other = Uuid::now_v7();

        let unknown = kit
            .settle_launch(
                "2026-11-07",
                Uuid::now_v7(),
                kit.world.finance(),
                kit.world.companies(),
                inbox("staff.test"),
            )
            .await;
        let of_other_company = LaunchOnSettlementUseCase::new(
            kit.world.store.clone(),
            kit.world.store.clone(),
            Arc::new(kit.world.finance()),
            Arc::new(kit.world.companies().with(other, "Outra", "98765432000198")),
            clock("2026-11-07"),
        )
        .handle(
            &system(other),
            LaunchOnSettlementRequest {
                launch_id: kit.launch("2026-11").id(),
                inbox: inbox("staff.test"),
            },
        )
        .await
        .unwrap()
        .data;

        assert_eq!((unknown, of_other_company), (false, false));
        assert_eq!(kit.due(), ["2026-11", "2026-12"]);
    }

    /// AC-33 on the month S2 would launch: a manual Salário for December (the reference of
    /// January's due month) is respected, and AC-38 counts the skipped month as present.
    #[tokio::test]
    async fn a_month_paid_by_hand_is_not_launched() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        kit.register_all().await;

        let applied = kit
            .settle_with(
                "2026-11-07",
                "2026-11",
                paid_by_hand(&kit, kit.world.cassio_partner, "2026-12-01"),
                kit.world.companies(),
                inbox("staff.test"),
            )
            .await;

        assert!(!applied);
        assert_eq!(kit.due(), ["2026-11", "2026-12"]);
    }

    /// A manual payment for another month does not block the launch.
    #[tokio::test]
    async fn a_manual_payment_of_another_month_does_not_block() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        kit.register_all().await;

        kit.settle_with(
            "2026-11-07",
            "2026-11",
            paid_by_hand(&kit, kit.world.cassio_partner, "2026-10-01"),
            kit.world.companies(),
            inbox("staff.test"),
        )
        .await;

        assert_eq!(kit.due(), ["2026-11", "2026-12", "2027-01"]);
    }

    /// AC-41, PJ: the same rules with its due day (AC-21). The registration launches 12 and
    /// 01; February (due 02/2027, day 28) can only come from the settlement of December.
    #[tokio::test]
    async fn a_pj_gets_the_next_month_on_its_own_day() {
        let kit = Kit::new();
        kit.register(
            "2026-11-04",
            RegisterEmployeeRequest {
                kind: Some("contractor".to_string()),
                pay_day: Some(28),
                salary: Some(400_000),
                ..kit.registered(0, "2026-11-01")
            },
        )
        .await;
        kit.register_all().await;
        assert_eq!(kit.due(), ["2026-12", "2027-01"]);
        kit.settle("2026-11-07", "2026-12").await;
        assert_eq!(kit.due(), ["2026-12", "2027-01"], "2027-02 is beyond C + 2");

        let applied = kit.settle("2026-12-10", "2026-12").await;

        assert!(applied);
        assert_eq!(kit.due(), ["2026-12", "2027-01", "2027-02"]);
        assert_eq!(kit.launch("2027-02").due_on(), date("2027-02-28"));
    }

    /// AC-38: a month skipped for a manual payment counts as present; the next one is
    /// still launched.
    #[tokio::test]
    async fn a_next_month_paid_by_hand_does_not_stop_the_one_after() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        kit.register_all().await;

        let applied = kit
            .settle_with(
                "2026-12-10",
                "2026-12",
                paid_by_hand(&kit, kit.world.cassio_partner, "2026-12-01"),
                kit.world.companies(),
                inbox("staff.test"),
            )
            .await;

        assert!(applied);
        assert_eq!(
            kit.due(),
            ["2026-11", "2026-12", "2027-02"],
            "01 skipped, 02 launched"
        );
    }

    /// A removed employee (terms gone) is left alone.
    #[tokio::test]
    async fn a_removed_employee_launches_nothing() {
        let kit = Kit::new();
        let cassio = kit.cassio("2026-11-04").await;
        kit.register_all().await;
        let _ = kit.remove("2026-11-06", &cassio).await;

        let applied = kit.settle("2026-11-07", "2026-11").await;

        assert!(!applied);
        assert!(!kit.due().contains(&"2027-01".to_string()));
    }

    /// The job skips a removed company, the resend of stuck requests included.
    #[tokio::test]
    async fn the_job_skips_a_removed_company_and_its_stuck_resends() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        let requested = kit.count("EmployeeSalaryLaunchRequested");

        let counts = LaunchSalariesUseCase::new(
            kit.world.store.clone(),
            kit.world.store.clone(),
            Arc::new(kit.world.finance()),
            Arc::new(FakeCompanyDirectory::default()),
            clock("2026-12-01"),
        )
        .handle(&Caller::system(None), LaunchSalariesRequest)
        .await
        .unwrap()
        .data;

        assert_eq!(
            (counts.companies, counts.launched, counts.retried),
            (0, 0, 0)
        );
        assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), requested);
        assert_eq!(kit.due(), ["2026-11", "2026-12"]);
    }

    /// The company whose employees can't be read comes first; the next one is still launched.
    #[tokio::test]
    async fn one_companys_failure_is_counted_and_the_others_go_on() {
        let broken = Kit::new();
        let kit = Kit::new();
        assert!(broken.world.company_id < kit.world.company_id);
        kit.world
            .store
            .add_employee(broken.cassio("2026-11-04").await);
        kit.world.store.fail_employees_of(broken.world.company_id);
        kit.cassio("2026-11-04").await;
        kit.register_all().await;

        let counts = LaunchSalariesUseCase::new(
            kit.world.store.clone(),
            kit.world.store.clone(),
            Arc::new(kit.world.finance()),
            Arc::new(
                kit.world
                    .companies()
                    .with(broken.world.company_id, "Fazenda Boa Vista", ""),
            ),
            clock("2026-12-01"),
        )
        .handle(&Caller::system(None), LaunchSalariesRequest)
        .await
        .unwrap()
        .data;

        assert_eq!(
            (
                counts.failed,
                counts.companies,
                counts.employees,
                counts.launched
            ),
            (1, 1, 1, 1)
        );
        assert_eq!(kit.due(), ["2026-11", "2026-12", "2027-01"]);
        let run = kit.world.store.actions().pop().unwrap();
        assert_eq!(run.action, "staff.salary_launch_run");
        assert_eq!(run.after.unwrap()["failed"], 1);
    }

    fn settled_payment(
        kit: &Kit,
        launch_month: &str,
        title_status: Option<&str>,
        payment_status: &str,
    ) -> FakeFinanceDirectory {
        kit.world.finance().payment(
            kit.world.company_id,
            kit.launch(launch_month).id(),
            crate::application::ports::finance_directory::DirectorySalaryPayment {
                employee_payment_id: Uuid::now_v7(),
                payment_status: payment_status.to_string(),
                title_id: Some(Uuid::now_v7()),
                title_status: title_status.map(str::to_string),
                open_amount: Some(0),
                title_next_due_on: None,
                title_overdue: Some(false),
            },
        )
    }

    async fn cassio_launched(kit: &Kit) {
        kit.cassio("2026-11-04").await;
        kit.register_all().await;
    }

    /// AC-42, test 1: a month settled before the update is ensured by the job.
    #[tokio::test]
    async fn the_job_ensures_the_months_after_a_settled_one() {
        let kit = Kit::new();
        cassio_launched(&kit).await;

        let counts = kit
            .job_with(
                "2026-11-10",
                settled_payment(&kit, "2026-11", Some("settled"), "registered"),
            )
            .await;

        assert_eq!(counts.ensured_on_settlement, 1);
        assert_eq!(
            kit.due(),
            ["2026-11", "2026-12", "2027-01"],
            "the cap is C + 2"
        );
    }

    /// Test 2: a second run inserts nothing, and the run record carries the count.
    #[tokio::test]
    async fn a_second_run_ensures_nothing() {
        let kit = Kit::new();
        cassio_launched(&kit).await;
        let finance = || settled_payment(&kit, "2026-11", Some("settled"), "registered");

        kit.job_with("2026-11-10", finance()).await;
        let again = kit.job_with("2026-11-11", finance()).await;

        assert_eq!((again.launched, again.ensured_on_settlement), (0, 0));
        assert_eq!(kit.due(), ["2026-11", "2026-12", "2027-01"]);
        let runs: Vec<_> = kit
            .world
            .store
            .actions()
            .into_iter()
            .filter(|action| action.action == "staff.salary_launch_run")
            .collect();
        assert_eq!(runs[0].after.as_ref().unwrap()["ensured_on_settlement"], 1);
    }

    /// Tests 3 and 4, AC-38 and AC-41: a partial, a reverted (open) or a removed payable, or
    /// a canceled payment, launches nothing; months already launched stay.
    #[tokio::test]
    async fn a_partial_reverted_removed_or_canceled_payable_launches_nothing() {
        for (title, payment) in [
            (Some("partial"), "registered"),
            (Some("open"), "registered"),
            (None, "registered"),
            (Some("settled"), "canceled"),
        ] {
            let kit = Kit::new();
            cassio_launched(&kit).await;

            let counts = kit
                .job_with(
                    "2026-11-10",
                    settled_payment(&kit, "2026-11", title, payment),
                )
                .await;

            assert_eq!(counts.ensured_on_settlement, 0, "{title:?} {payment}");
            assert_eq!(kit.due(), ["2026-11", "2026-12"], "{title:?} {payment}");
        }
    }

    /// Test 5: a candidate beyond the window that finance pays by hand is skipped, and the
    /// event and the job agree on it.
    #[tokio::test]
    async fn the_job_skips_a_candidate_paid_by_hand_beyond_the_window() {
        let kit = Kit::new();
        cassio_launched(&kit).await;
        let finance = settled_payment(&kit, "2026-11", Some("settled"), "registered").salary_paid(
            kit.world.company_id,
            kit.world.cassio_partner,
            date("2026-12-01"),
        );

        let counts = kit.job_with("2026-11-10", finance).await;

        assert_eq!(counts.ensured_on_settlement, 0);
        assert_eq!(kit.due(), ["2026-11", "2026-12"]);
    }

    async fn update_with(kit: &Kit, finance: FakeFinanceDirectory, day: &str, salary: i64) {
        let cassio = kit.world.store.employees().into_iter().last().unwrap();
        UpdateEmployeeUseCase::new(
            kit.world.store.clone(),
            kit.world.store.clone(),
            Arc::new(kit.world.partners()),
            Arc::new(kit.world.memberships()),
            SalaryPorts {
                ledger: kit.world.store.clone(),
                finance: Arc::new(finance),
                clock: clock(day),
            },
        )
        .handle(
            &kit.actor(),
            UpdateEmployeeRequest {
                salary: Some(Some(salary)),
                version: Some(cassio.version()),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await
        .unwrap();
    }

    /// Delta A.5, tests 1 and 2: a rejected C + 2 row (created by S2) whose month is paid by
    /// hand is not asked again by a terms change; once the payment is canceled it is.
    #[tokio::test]
    async fn a_rejected_row_at_c_plus_two_paid_by_hand_is_not_asked_again_on_an_update() {
        let kit = Kit::new();
        cassio_launched(&kit).await;
        kit.settle("2026-11-07", "2026-11").await;
        kit.answer(LedgerCommand::Rejected {
            launch_id: kit.launch("2027-01").id(),
            code: "not_found".to_string(),
        })
        .await;
        let requests = kit.count("EmployeeSalaryLaunchRequested");

        update_with(
            &kit,
            paid_by_hand(&kit, kit.world.cassio_partner, "2026-12-01"),
            "2026-11-08",
            270_000,
        )
        .await;

        assert_eq!(kit.launch("2027-01").status(), Rejected);
        assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), requests);

        update_with(&kit, kit.world.finance(), "2026-11-09", 280_000).await;

        assert_eq!(kit.launch("2027-01").status(), Requested);
        assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), requests + 1);
    }

    /// Delta A.5, test 3: the read stops at the termination bound.
    #[tokio::test]
    async fn the_paid_read_stops_at_the_termination_bound() {
        let kit = Kit::new();
        let cassio = kit.cassio("2026-11-04").await;
        kit.terminate("2026-11-05", &cassio, "2026-10-31").await;
        let employee = kit.world.store.employee(cassio.id()).unwrap();
        let finance = ["2026-10-01", "2026-11-01", "2026-12-01"].into_iter().fold(
            kit.world.finance(),
            |finance, month| {
                finance.salary_paid(kit.world.company_id, kit.world.cassio_partner, date(month))
            },
        );

        let paid = super::super::paid_reference_months(&finance, &employee, date("2026-11-06"))
            .await
            .unwrap();

        assert_eq!(
            paid.iter().map(|month| month.label()).collect::<Vec<_>>(),
            ["2026-10"],
            "due 11 is the last month the termination keeps"
        );
    }

    /// The widened read for an active employee reaches C + 2's reference.
    #[tokio::test]
    async fn the_paid_read_of_an_active_employee_reaches_the_cap() {
        let kit = Kit::new();
        let cassio = kit.cassio("2026-11-04").await;
        let employee = kit.world.store.employee(cassio.id()).unwrap();
        let finance = paid_by_hand(&kit, kit.world.cassio_partner, "2026-12-01");

        let paid = super::super::paid_reference_months(&finance, &employee, date("2026-11-06"))
            .await
            .unwrap();

        assert_eq!(
            paid.iter().map(|m| m.label()).collect::<Vec<_>>(),
            ["2026-12"]
        );
    }

    /// CR R-L1: a candidate beyond the window paid by hand is counted once, however many
    /// settled months reach it, and a window month is counted only by `schedule`.
    #[tokio::test]
    async fn a_skipped_candidate_is_counted_once_in_the_run_record() {
        let kit = Kit::new();
        cassio_launched(&kit).await;
        let finance = settled_payment(&kit, "2026-11", Some("settled"), "registered")
            .payment(
                kit.world.company_id,
                kit.launch("2026-12").id(),
                crate::application::ports::finance_directory::DirectorySalaryPayment {
                    employee_payment_id: Uuid::now_v7(),
                    payment_status: "registered".to_string(),
                    title_id: Some(Uuid::now_v7()),
                    title_status: Some("settled".to_string()),
                    open_amount: Some(0),
                    title_next_due_on: None,
                    title_overdue: Some(false),
                },
            )
            .salary_paid(
                kit.world.company_id,
                kit.world.cassio_partner,
                date("2026-12-01"),
            );

        let counts = kit.job_with("2026-11-10", finance).await;

        assert_eq!(
            counts.skipped_paid, 1,
            "01/2027 once, not once per settled month"
        );
        assert_eq!(kit.due(), ["2026-11", "2026-12"]);
    }

    /// Test 6: the event and the job on the same month give one row, in either order.
    #[tokio::test]
    async fn the_event_and_the_job_on_the_same_month_launch_one_row() {
        let first_event = Kit::new();
        cassio_launched(&first_event).await;
        first_event.settle("2026-11-07", "2026-11").await;
        first_event
            .job_with(
                "2026-11-10",
                settled_payment(&first_event, "2026-11", Some("settled"), "registered"),
            )
            .await;
        assert_eq!(first_event.due(), ["2026-11", "2026-12", "2027-01"]);

        let first_job = Kit::new();
        cassio_launched(&first_job).await;
        first_job
            .job_with(
                "2026-11-10",
                settled_payment(&first_job, "2026-11", Some("settled"), "registered"),
            )
            .await;
        let applied = first_job.settle("2026-11-11", "2026-11").await;
        assert!(!applied);
        assert_eq!(first_job.due(), ["2026-11", "2026-12", "2027-01"]);
    }

    /// CR L1: one company whose read fails does not stop the daily run.
    #[tokio::test]
    async fn a_company_that_cannot_be_read_does_not_stop_the_run() {
        struct Unreadable;

        #[async_trait::async_trait]
        impl crate::application::ports::company_directory::CompanyDirectory for Unreadable {
            async fn find(
                &self,
                _company_id: Uuid,
            ) -> Result<
                Option<crate::application::ports::company_directory::DirectoryCompany>,
                UseCaseError,
            > {
                Err(UseCaseError::Repository(
                    shared_kernel::RepositoryError::Unexpected("read failed".into()),
                ))
            }
        }
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;

        let counts = LaunchSalariesUseCase::new(
            kit.world.store.clone(),
            kit.world.store.clone(),
            Arc::new(kit.world.finance()),
            Arc::new(Unreadable),
            clock("2026-12-01"),
        )
        .handle(&Caller::system(None), LaunchSalariesRequest)
        .await
        .unwrap()
        .data;

        assert_eq!((counts.failed, counts.launched), (1, 0));
    }

    /// Only `System` consumes the event.
    #[tokio::test]
    async fn a_person_cannot_run_the_consumer() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;

        let result = LaunchOnSettlementUseCase::new(
            kit.world.store.clone(),
            kit.world.store.clone(),
            Arc::new(kit.world.finance()),
            Arc::new(kit.world.companies()),
            clock("2026-11-07"),
        )
        .handle(
            &kit.actor(),
            LaunchOnSettlementRequest {
                launch_id: kit.launch("2026-11").id(),
                inbox: inbox("staff.test"),
            },
        )
        .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden(_))));
    }
}

/// #74 S1b, a manual Salário replaced a launch (ADR 0015 Change 1, AC-35).
mod replaced {
    use super::super::replaced::{ReplacedByManualRequest, ReplacedByManualUseCase};
    use super::*;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;

    impl Kit {
        async fn replace_in(
            &self,
            companies: FakeCompanyDirectory,
            launch_id: Uuid,
            entry: shared_kernel::events::InboxEntry,
        ) -> bool {
            ReplacedByManualUseCase::new(
                self.world.store.clone(),
                Arc::new(companies),
                clock("2026-11-07"),
            )
            .handle(
                &system(self.world.company_id),
                ReplacedByManualRequest {
                    launch_id,
                    inbox: entry,
                },
            )
            .await
            .unwrap()
            .data
        }

        async fn replace(&self, due_month: &str) -> bool {
            self.replace_in(
                self.world.companies(),
                self.launch(due_month).id(),
                inbox("staff.test"),
            )
            .await
        }
    }

    /// Launched, withdrawing and requested rows all become `withdrawn`; idempotent.
    #[tokio::test]
    async fn a_launched_and_a_withdrawing_month_become_withdrawn_and_only_once() {
        let kit = Kit::new();
        let cassio = kit.cassio("2026-11-04").await;
        kit.register_all().await;
        kit.terminate("2026-11-05", &cassio, "2026-10-31").await;
        assert_eq!(kit.launch("2026-11").status(), Launched);
        assert_eq!(kit.launch("2026-12").status(), Withdrawing);

        let entry = inbox("staff.test");
        let launch_id = kit.launch("2026-11").id();
        let first = kit
            .replace_in(kit.world.companies(), launch_id, entry)
            .await;
        let again = kit
            .replace_in(kit.world.companies(), launch_id, entry)
            .await;
        let other_event = kit.replace("2026-11").await;
        let withdrawing = kit.replace("2026-12").await;

        assert_eq!(
            (first, again, other_event, withdrawing),
            (true, false, false, true)
        );
        for month in ["2026-11", "2026-12"] {
            assert_eq!(kit.launch(month).status(), Withdrawn);
            assert_eq!(
                kit.launch(month).cancel_reason(),
                Some("replaced_by_manual")
            );
        }
        let audits: Vec<_> = kit
            .world
            .store
            .actions()
            .into_iter()
            .filter(|action| action.action == "staff.employee.salary_launch_cancel")
            .collect();
        assert_eq!(audits.len(), 2);
        assert_eq!(
            audits[0].after.as_ref().unwrap()["reason"],
            "replaced_by_manual"
        );
    }

    /// L3 (Delta A.8): a `kept` row (the withdrawal was refused for settlements, since
    /// reversed) joins the replacement, so the month is free for AC-34's relaunch.
    #[tokio::test]
    async fn a_kept_month_is_replaced_and_audited_like_the_others() {
        let kit = Kit::new();
        let cassio = kit.cassio("2026-11-04").await;
        kit.register_all().await;
        kit.terminate("2026-11-05", &cassio, "2026-10-31").await;
        kit.answer(LedgerCommand::CancelRefused {
            launch_id: kit.launch("2026-12").id(),
            code: "title_has_settlements".to_string(),
        })
        .await;
        assert_eq!(kit.launch("2026-12").status(), Kept);
        assert_eq!(kit.launch("2026-12").cancel_reason(), Some("terminated"));

        assert!(kit.replace("2026-12").await);

        let row = kit.launch("2026-12");
        assert_eq!(row.status(), Withdrawn);
        assert_eq!(row.withdrawal_requested_at(), None);
        assert_eq!(row.cancel_reason(), Some("replaced_by_manual"));
        let audit = kit
            .world
            .store
            .actions()
            .into_iter()
            .rfind(|action| action.action == "staff.employee.salary_launch_cancel")
            .unwrap();
        assert_eq!(
            audit.after.as_ref().unwrap()["reason"],
            "replaced_by_manual"
        );
    }

    /// `requested`: the outbox does not order `Registered` before this event, and a later
    /// `Registered` for the withdrawn row is ignored.
    #[tokio::test]
    async fn a_requested_month_is_replaced_and_a_late_registered_is_ignored() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;

        assert!(kit.replace("2026-11").await);
        let late = kit
            .answer(LedgerCommand::Registered {
                launch_id: kit.launch("2026-11").id(),
                employee_payment_id: Uuid::now_v7(),
                title_id: Uuid::now_v7(),
            })
            .await;

        assert!(!late);
        assert_eq!(kit.launch("2026-11").status(), Withdrawn);
        assert_eq!(kit.launch("2026-11").employee_payment_id(), None);
    }

    /// A removed company, or a launch that is not there: acknowledged with no write.
    #[tokio::test]
    async fn a_removed_company_or_an_unknown_launch_is_acknowledged() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        let launch_id = kit.launch("2026-11").id();

        let removed = kit
            .replace_in(
                FakeCompanyDirectory::default(),
                launch_id,
                inbox("staff.test"),
            )
            .await;
        let unknown = kit
            .replace_in(kit.world.companies(), Uuid::now_v7(), inbox("staff.test"))
            .await;

        assert_eq!((removed, unknown), (false, false));
        assert_eq!(kit.launch("2026-11").status(), Requested);
    }

    /// Finance's `paid_by_hand` refusal: `withdrawn`, never retried by the job.
    #[tokio::test]
    async fn a_paid_by_hand_refusal_is_withdrawn_and_the_job_never_retries_it() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        kit.answer(LedgerCommand::Rejected {
            launch_id: kit.launch("2026-11").id(),
            code: "paid_by_hand".to_string(),
        })
        .await;
        assert_eq!(kit.launch("2026-11").status(), Withdrawn);
        let requests = kit.count("EmployeeSalaryLaunchRequested");

        let counts = kit
            .job_with(
                "2026-11-09",
                kit.world.finance().salary_paid(
                    kit.world.company_id,
                    kit.world.cassio_partner,
                    date("2026-10-01"),
                ),
            )
            .await;

        // December, still `requested` for a day, is re-sent; November is not touched.
        assert_eq!((counts.retried, counts.launched), (1, 0));
        assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), requests + 1);
        assert_eq!(kit.launch("2026-11").status(), Withdrawn);
        assert_eq!(kit.launch("2026-11").attempts(), 1);
    }

    /// AC-34: the manual payment canceled later, the next job launches the month again.
    #[tokio::test]
    async fn after_the_manual_payment_is_canceled_the_next_job_launches_the_month() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        kit.register_all().await;
        kit.replace("2026-11").await;
        let skipped = kit
            .job_with(
                "2026-11-09",
                kit.world.finance().salary_paid(
                    kit.world.company_id,
                    kit.world.cassio_partner,
                    date("2026-10-01"),
                ),
            )
            .await;
        assert_eq!((skipped.launched, skipped.skipped_paid), (0, 1));

        let freed = kit.job("2026-11-10").await;

        assert_eq!(freed.launched, 1);
        assert_eq!(
            kit.launch("2026-11").status(),
            Requested,
            "a new row for the month"
        );
    }

    /// A pending termination on the row is superseded by the manual payment.
    #[tokio::test]
    async fn a_pending_termination_is_superseded() {
        let kit = Kit::new();
        let cassio = kit.cassio("2026-11-04").await;
        kit.terminate("2026-11-05", &cassio, "2026-10-31").await;
        assert!(kit.launch("2026-12").withdrawal_requested_at().is_some());

        kit.replace("2026-12").await;

        let row = kit.launch("2026-12");
        assert_eq!(row.withdrawal_requested_at(), None);
        assert_eq!(row.cancel_reason(), Some("replaced_by_manual"));
    }
}

/// #74 S3, a raise from a start reference month (ADR 0015 Change 1, AC-46, AC-47).
mod raise {
    use shared_kernel::UseCaseError;

    use super::*;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::finance_directory::DirectoryPaidSalary;
    use crate::application::usecases::employee::SalaryPorts;
    use crate::application::usecases::employee::update::UpdateEmployeeResponse;

    impl Kit {
        async fn raise_with(
            &self,
            day: &str,
            finance: FakeFinanceDirectory,
            amount: i64,
            start: Option<&str>,
        ) -> Result<UpdateEmployeeResponse, UseCaseError> {
            let cassio = self.world.store.employees().into_iter().last().unwrap();
            UpdateEmployeeUseCase::new(
                self.world.store.clone(),
                self.world.store.clone(),
                Arc::new(self.world.partners()),
                Arc::new(self.world.memberships()),
                SalaryPorts {
                    ledger: self.world.store.clone(),
                    finance: Arc::new(finance),
                    clock: clock(day),
                },
            )
            .handle(
                &self.actor(),
                UpdateEmployeeRequest {
                    salary: Some(Some(amount)),
                    salary_starts_reference_month: start.map(date),
                    version: Some(cassio.version()),
                    ..UpdateEmployeeRequest::new(cassio.id())
                },
            )
            .await
        }

        async fn raise(
            &self,
            day: &str,
            amount: i64,
            start: Option<&str>,
        ) -> Result<UpdateEmployeeResponse, UseCaseError> {
            self.raise_with(day, self.world.finance(), amount, start)
                .await
        }
    }

    fn pending(kit: &Kit, due_month: &str) -> Option<i64> {
        kit.launch(due_month).pending_amount()
    }

    async fn cassio_launched(kit: &Kit) -> Employee {
        let cassio = kit.cassio("2026-11-04").await;
        kit.register_all().await;
        cassio
    }

    /// The selection: launched rows with a reference month from the start on. A retroactive
    /// start takes the overdue month of October too.
    #[tokio::test]
    async fn a_retroactive_start_changes_every_launched_month_from_it() {
        let kit = Kit::new();
        cassio_launched(&kit).await;

        let response = kit
            .raise("2026-11-08", 270_000, Some("2026-10-01"))
            .await
            .unwrap();

        assert_eq!(
            response
                .amount_changed_months
                .unwrap()
                .iter()
                .map(|month| month.label())
                .collect::<Vec<_>>(),
            ["2026-10", "2026-11"]
        );
        assert_eq!(pending(&kit, "2026-11"), Some(270_000));
        assert_eq!(pending(&kit, "2026-12"), Some(270_000));
        assert_eq!(
            kit.launch("2026-11").amount(),
            250_000,
            "until finance answers"
        );
        assert_eq!(kit.count("EmployeeSalaryLaunchAmountChanged"), 2);
        assert_eq!(
            kit.world.store.history_of(response.data.id()).rows().len(),
            1,
            "the old amount is kept before the start"
        );
    }

    /// Absent start: the current reference month.
    #[tokio::test]
    async fn without_a_start_the_raise_applies_from_the_current_month() {
        let kit = Kit::new();
        cassio_launched(&kit).await;

        kit.raise("2026-11-08", 270_000, None).await.unwrap();

        assert_eq!(
            pending(&kit, "2026-11"),
            None,
            "reference October is before it"
        );
        assert_eq!(pending(&kit, "2026-12"), Some(270_000));
    }

    /// AC-46: any past month, at most the next one.
    #[tokio::test]
    async fn the_start_is_at_most_the_next_month_and_a_first_day() {
        let kit = Kit::new();
        cassio_launched(&kit).await;

        let late = kit.raise("2026-11-08", 270_000, Some("2027-01-01")).await;
        let middle_of_month = kit.raise("2026-11-08", 270_000, Some("2026-11-15")).await;
        let next = kit.raise("2026-11-08", 270_000, Some("2026-12-01")).await;

        assert_eq!(invalid_field(late), "salary_starts_reference_month");
        assert_eq!(
            invalid_field(middle_of_month),
            "salary_starts_reference_month"
        );
        assert!(next.is_ok(), "the next month is accepted");
    }

    /// AC-46 (neutral: the amount may go down) and the 409 of C1-S3: the API's texts are the
    /// ones the screens show (QA Frontend O1, O2).
    #[tokio::test]
    async fn the_refusal_texts_are_the_ones_of_the_acceptance_criteria() {
        let kit = Kit::new();
        cassio_launched(&kit).await;
        let late = kit.raise("2026-11-08", 270_000, Some("2027-01-01")).await;
        match late {
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid { field, message })) => {
                assert_eq!(field, "salary_starts_reference_month");
                assert_eq!(
                    message,
                    "A alteração do salário pode começar no mês atual, num mês passado ou no próximo mês."
                );
            }
            _ => panic!("expected the AC-46 refusal"),
        }

        let pending = Kit::new();
        pending.cassio("2026-11-04").await;
        match pending
            .raise("2026-11-08", 270_000, Some("2026-10-01"))
            .await
        {
            Err(UseCaseError::Conflict { code, message }) => {
                assert_eq!(code, "salary_launch_pending");
                assert_eq!(
                    message,
                    "Os meses ainda estão sendo lançados. Tente de novo em instantes."
                );
            }
            _ => panic!("expected the 409"),
        }
    }

    /// A month still being launched in range refuses with a 409.
    #[tokio::test]
    async fn a_month_still_being_launched_refuses_the_raise() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;

        let result = kit.raise("2026-11-08", 270_000, Some("2026-10-01")).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Conflict {
                code: "salary_launch_pending",
                ..
            })
        ));
        assert_eq!(
            kit.world
                .store
                .employees()
                .last()
                .unwrap()
                .salary()
                .unwrap()
                .amount(),
            250_000
        );
    }

    /// The answers: matching `change_id` applies, a stale one is ignored, a second raise
    /// replaces the first, a refusal keeps the amount.
    #[tokio::test]
    async fn the_answers_apply_the_matching_change_only() {
        let kit = Kit::new();
        cassio_launched(&kit).await;
        kit.raise("2026-11-08", 270_000, Some("2026-10-01"))
            .await
            .unwrap();
        let first = kit.launch("2026-11").amount_change_id().unwrap();
        kit.raise("2026-11-09", 280_000, Some("2026-10-01"))
            .await
            .unwrap();
        let second = kit.launch("2026-11").amount_change_id().unwrap();
        assert_ne!(first, second);
        assert_eq!(
            pending(&kit, "2026-11"),
            Some(280_000),
            "the second replaces the first"
        );

        let stale = kit
            .answer(LedgerCommand::AmountChanged {
                launch_id: kit.launch("2026-11").id(),
                change_id: first,
                amount: 280_000,
            })
            .await;
        let applied = kit
            .answer(LedgerCommand::AmountChanged {
                launch_id: kit.launch("2026-11").id(),
                change_id: second,
                amount: 280_000,
            })
            .await;
        let refused_id = kit.launch("2026-12").amount_change_id().unwrap();
        let refused = kit
            .answer(LedgerCommand::AmountChangeRefused {
                launch_id: kit.launch("2026-12").id(),
                change_id: refused_id,
                code: "title_has_settlements".to_string(),
            })
            .await;

        assert_eq!((stale, applied, refused), (false, true, true));
        let november = kit.launch("2026-11");
        assert_eq!(
            (november.amount(), november.pending_amount()),
            (280_000, None)
        );
        let december = kit.launch("2026-12");
        assert_eq!(
            (december.amount(), december.pending_amount()),
            (250_000, None)
        );
        let audits: Vec<_> = kit
            .world
            .store
            .actions()
            .into_iter()
            .filter(|action| action.action == "staff.employee.salary_launch_amount")
            .collect();
        assert_eq!(audits.len(), 2);
        assert_eq!(
            audits[1].after.as_ref().unwrap()["code"],
            "title_has_settlements"
        );
    }

    fn changed(kit: &Kit, due_month: &str, change_id: Uuid, amount: i64) -> LedgerCommand {
        LedgerCommand::AmountChanged {
            launch_id: kit.launch(due_month).id(),
            change_id,
            amount,
        }
    }

    fn resent(kit: &Kit) -> Vec<shared_kernel::events::EmployeeSalaryLaunchAmountChanged> {
        kit.world
            .store
            .events_of("EmployeeSalaryLaunchAmountChanged")
            .iter()
            .map(|event| event.decode().unwrap())
            .collect()
    }

    /// Delta A.10 test 1: raise A, raise B, B answered, then A's older answer arrives.
    #[tokio::test]
    async fn a_stale_answer_after_the_clear_resends_the_amount_in_force() {
        let kit = Kit::new();
        cassio_launched(&kit).await;
        kit.raise("2026-11-08", 380_000, Some("2026-10-01"))
            .await
            .unwrap();
        let a = kit.launch("2026-11").amount_change_id().unwrap();
        kit.raise("2026-11-09", 400_000, Some("2026-10-01"))
            .await
            .unwrap();
        let b = kit.launch("2026-11").amount_change_id().unwrap();
        kit.answer(changed(&kit, "2026-11", b, 400_000)).await;
        assert_eq!(kit.launch("2026-11").amount(), 400_000);
        let before = kit.count("EmployeeSalaryLaunchAmountChanged");

        let healed = kit.answer(changed(&kit, "2026-11", a, 380_000)).await;

        assert!(healed);
        let events = resent(&kit);
        assert_eq!(events.len(), before + 1);
        let last = events.last().unwrap();
        assert_eq!(last.amount, 400_000);
        assert_ne!(last.change_id, a);
        assert_ne!(last.change_id, b);
        assert_eq!(pending(&kit, "2026-11"), Some(400_000));
        assert_eq!(
            kit.launch("2026-11").amount(),
            400_000,
            "the amount is untouched"
        );
        kit.answer(changed(&kit, "2026-11", last.change_id, 400_000))
            .await;
        let row = kit.launch("2026-11");
        assert_eq!((row.amount(), row.pending_amount()), (400_000, None));
    }

    /// Delta A.10 test 2: the stale answer arrives while B is pending.
    #[tokio::test]
    async fn a_stale_answer_while_pending_resends_the_pending_amount() {
        let kit = Kit::new();
        cassio_launched(&kit).await;
        kit.raise("2026-11-08", 380_000, Some("2026-10-01"))
            .await
            .unwrap();
        let a = kit.launch("2026-11").amount_change_id().unwrap();
        kit.raise("2026-11-09", 400_000, Some("2026-10-01"))
            .await
            .unwrap();
        let b = kit.launch("2026-11").amount_change_id().unwrap();

        kit.answer(changed(&kit, "2026-11", a, 380_000)).await;

        let c = kit.launch("2026-11").amount_change_id().unwrap();
        assert_ne!(c, b);
        assert_eq!(resent(&kit).last().unwrap().amount, 400_000);
        assert_eq!(resent(&kit).last().unwrap().change_id, c);
        assert_eq!(pending(&kit, "2026-11"), Some(400_000));
        let count = kit.count("EmployeeSalaryLaunchAmountChanged");
        let ignored = kit.answer(changed(&kit, "2026-11", b, 400_000)).await;
        assert!(!ignored, "B's answer equals the target");
        assert_eq!(kit.count("EmployeeSalaryLaunchAmountChanged"), count);
        kit.answer(changed(&kit, "2026-11", c, 400_000)).await;
        let row = kit.launch("2026-11");
        assert_eq!((row.amount(), row.pending_amount()), (400_000, None));
    }

    /// Delta A.10 tests 3 and 6: a stale answer with the target amount does nothing; the
    /// resend is audited as `System` with the personal fields.
    #[tokio::test]
    async fn a_stale_answer_with_the_target_amount_is_ignored_and_a_resend_is_audited() {
        let kit = Kit::new();
        cassio_launched(&kit).await;
        kit.raise("2026-11-08", 270_000, Some("2026-10-01"))
            .await
            .unwrap();
        let first = kit.launch("2026-11").amount_change_id().unwrap();
        let count = kit.count("EmployeeSalaryLaunchAmountChanged");
        let actions = kit.world.store.actions().len();

        let same = kit
            .answer(changed(&kit, "2026-11", Uuid::now_v7(), 270_000))
            .await;

        assert!(!same);
        assert_eq!(kit.count("EmployeeSalaryLaunchAmountChanged"), count);
        assert_eq!(kit.world.store.actions().len(), actions);
        assert_eq!(kit.launch("2026-11").amount_change_id(), Some(first));

        kit.answer(changed(&kit, "2026-11", Uuid::now_v7(), 250_000))
            .await;
        let audit = kit
            .world
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "staff.employee.salary_launch_amount_resent")
            .expect("the resend is audited");
        assert_eq!(audit.before.as_ref().unwrap()["finance_amount"], 250_000);
        assert_eq!(audit.after.as_ref().unwrap()["amount"], 270_000);
        assert_eq!(
            audit.personal_fields,
            vec!["/finance_amount".to_string(), "/amount".to_string()]
        );
        assert_eq!(audit.actor, shared_kernel::CallerKind::System);
    }

    /// QA Security L-1: the audit applies each personal path inside each image, so a path
    /// that names `/before/...` matches nothing and the amount survives an erasure. Every
    /// path of every salary action must resolve inside the `before` or the `after` image.
    #[tokio::test]
    async fn every_personal_path_of_a_salary_audit_resolves_inside_an_image() {
        let kit = Kit::new();
        cassio_launched(&kit).await;
        kit.raise("2026-11-08", 380_000, Some("2026-10-01"))
            .await
            .unwrap();
        let first = kit.launch("2026-11").amount_change_id().unwrap();
        kit.answer(changed(&kit, "2026-11", first, 380_000)).await;
        kit.answer(changed(&kit, "2026-11", Uuid::now_v7(), 250_000))
            .await;
        let december = kit.launch("2026-12").amount_change_id().unwrap();
        kit.answer(LedgerCommand::AmountChangeRefused {
            launch_id: kit.launch("2026-12").id(),
            change_id: december,
            code: "title_has_settlements".to_string(),
        })
        .await;

        let actions = kit.world.store.actions();
        let seen: Vec<&str> = actions.iter().map(|a| a.action.as_str()).collect();
        for needed in [
            "staff.employee.salary_raise",
            "staff.employee.salary_launch_amount",
            "staff.employee.salary_launch_amount_resent",
        ] {
            assert!(
                seen.contains(&needed),
                "{needed} was not produced: {seen:?}"
            );
        }
        for action in actions.iter().filter(|a| !a.personal_fields.is_empty()) {
            for path in &action.personal_fields {
                let found = action
                    .before
                    .as_ref()
                    .is_some_and(|v| v.pointer(path).is_some())
                    || action
                        .after
                        .as_ref()
                        .is_some_and(|v| v.pointer(path).is_some());
                assert!(
                    found,
                    "{}: {path} matches nothing in either image",
                    action.action
                );
            }
        }
    }

    /// Delta A.10 test 4: a stale refusal is ignored.
    #[tokio::test]
    async fn a_stale_refusal_is_ignored() {
        let kit = Kit::new();
        cassio_launched(&kit).await;
        kit.raise("2026-11-08", 270_000, Some("2026-10-01"))
            .await
            .unwrap();
        let count = kit.count("EmployeeSalaryLaunchAmountChanged");

        let applied = kit
            .answer(LedgerCommand::AmountChangeRefused {
                launch_id: kit.launch("2026-11").id(),
                change_id: Uuid::now_v7(),
                code: "title_has_settlements".to_string(),
            })
            .await;

        assert!(!applied);
        assert_eq!(pending(&kit, "2026-11"), Some(270_000));
        assert_eq!(kit.count("EmployeeSalaryLaunchAmountChanged"), count);
    }

    /// Delta A.10 test 5: the same stale answer delivered twice resends once (inbox).
    #[tokio::test]
    async fn the_same_stale_answer_delivered_twice_resends_once() {
        let kit = Kit::new();
        cassio_launched(&kit).await;
        kit.raise("2026-11-08", 270_000, Some("2026-10-01"))
            .await
            .unwrap();
        let count = kit.count("EmployeeSalaryLaunchAmountChanged");
        let stale = changed(&kit, "2026-11", Uuid::now_v7(), 250_000);
        let entry = inbox("staff.test");
        for _ in 0..2 {
            RecordSalaryAnswerUseCase::new(kit.world.store.clone())
                .handle(
                    &system(kit.world.company_id),
                    RecordSalaryAnswerRequest {
                        command: stale.clone(),
                        inbox: entry,
                        answered_at: moment("2030-01-01"),
                    },
                )
                .await
                .unwrap();
        }

        assert_eq!(kit.count("EmployeeSalaryLaunchAmountChanged"), count + 1);
    }

    /// Months not launched yet use the new terms; a rejected month is asked again at the
    /// amount in force for its reference month.
    #[tokio::test]
    async fn rejected_months_are_asked_again_at_the_amount_of_their_reference_month() {
        let kit = Kit::new();
        kit.cassio("2026-11-04").await;
        for month in ["2026-11", "2026-12"] {
            kit.answer(LedgerCommand::Rejected {
                launch_id: kit.launch(month).id(),
                code: "not_found".to_string(),
            })
            .await;
        }

        kit.raise("2026-11-08", 270_000, Some("2026-11-01"))
            .await
            .unwrap();

        assert_eq!(
            kit.launch("2026-11").amount(),
            250_000,
            "reference October: the old amount"
        );
        assert_eq!(
            kit.launch("2026-12").amount(),
            270_000,
            "reference November: the new one"
        );
        kit.job("2026-12-01").await;
        assert_eq!(kit.launch("2027-01").amount(), 270_000);
    }

    /// AC-47: what was already paid for less than the new amount, listed once.
    #[tokio::test]
    async fn the_months_paid_at_the_old_amount_are_listed() {
        let kit = Kit::new();
        cassio_launched(&kit).await;
        let paid = |month: &str, origin: &str, settled: bool| DirectoryPaidSalary {
            reference_month: date(month),
            origin: origin.to_string(),
            amount: 250_000,
            has_settlement: settled,
        };
        let finance = kit
            .world
            .finance()
            .salary_payment(
                kit.world.company_id,
                kit.world.cassio_partner,
                paid("2026-09-01", "manual", false),
            )
            .salary_payment(
                kit.world.company_id,
                kit.world.cassio_partner,
                paid("2026-10-01", "manual", false),
            )
            .salary_payment(
                kit.world.company_id,
                kit.world.cassio_partner,
                paid("2026-11-01", "scheduled_salary", false),
            );

        let response = kit
            .raise_with("2026-11-08", finance, 270_000, Some("2026-10-01"))
            .await
            .unwrap();

        let list = response.paid_at_old_amount.unwrap();
        assert_eq!(
            list.months.len(),
            1,
            "September is before the start, November is being changed"
        );
        assert_eq!(list.months[0].reference_month.label(), "2026-10");
        assert_eq!(list.months[0].missing_amount, Some(20_000));
        assert_eq!(list.total_missing, 20_000);
    }

    /// Salary review, 2: the admission month launched at the full amount, before the days were
    /// kept, is compared with the full new amount; one with its days, in proportion.
    #[tokio::test]
    async fn the_raise_compares_a_paid_month_with_the_days_of_its_own_launch() {
        for (keeps_days, paid, missing) in [(false, 300_000, 30_000), (true, 110_000, 11_000)] {
            let kit = Kit::new();
            kit.register("2026-11-20", kit.registered(300_000, "2026-11-20"))
                .await;
            kit.register_all().await;
            if !keeps_days {
                let december = kit.launch("2026-12").id();
                kit.world
                    .store
                    .update_launch(december, SalaryLaunch::without_days);
            }
            let finance = kit.world.finance().salary_payment(
                kit.world.company_id,
                kit.world.cassio_partner,
                DirectoryPaidSalary {
                    reference_month: date("2026-11-01"),
                    origin: "scheduled_salary".to_string(),
                    amount: paid,
                    has_settlement: true,
                },
            );

            let response = kit
                .raise_with("2026-12-08", finance, 330_000, Some("2026-11-01"))
                .await
                .unwrap();

            assert_eq!(response.paid_at_old_amount.unwrap().total_missing, missing);
        }
    }

    /// The same amount, or only another field, is not a raise.
    #[tokio::test]
    async fn the_same_amount_changes_nothing() {
        let kit = Kit::new();
        cassio_launched(&kit).await;

        let response = kit
            .raise("2026-11-08", 250_000, Some("2026-10-01"))
            .await
            .unwrap();

        assert_eq!(response.amount_changed_months, None);
        assert_eq!(kit.count("EmployeeSalaryLaunchAmountChanged"), 0);
        assert!(
            kit.world
                .store
                .history_of(response.data.id())
                .rows()
                .is_empty()
        );
    }

    /// A manual payment replacing the month clears its pending change.
    #[tokio::test]
    async fn a_replaced_month_loses_its_pending_change() {
        let kit = Kit::new();
        cassio_launched(&kit).await;
        kit.raise("2026-11-08", 270_000, Some("2026-10-01"))
            .await
            .unwrap();

        kit.answer(LedgerCommand::ReplacedByManual {
            launch_id: kit.launch("2026-11").id(),
        })
        .await;

        let row = kit.launch("2026-11");
        assert_eq!(row.pending_amount(), None);
        assert_eq!(row.amount_change_id(), None);
    }
}
