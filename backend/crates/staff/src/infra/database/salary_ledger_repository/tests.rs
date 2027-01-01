use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use shared_kernel::events::{
    ActionPerformed, CompanyPurged, Event, EventEnvelope, EventSubscriber, PartnerPurged,
    ScheduledSalaryCanceled, ScheduledSalaryRegistered, ScheduledSalaryRejected,
    ScheduledSalaryReplacedByManual, ScheduledSalarySettled,
};
use shared_kernel::{Caller, UseCaseError};
use sqlx::PgPool;

use super::*;
use crate::application::ports::fakes::clock::FixedClock;
use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::usecases::employee::SalaryPorts;
use crate::application::usecases::employee::change_kind::{
    ChangeEmployeeKindRequest, ChangeEmployeeKindUseCase,
};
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
use crate::application::usecases::fixtures::{World, at, date, owner};
use crate::application::usecases::salary::edit_amount::{
    EditSalaryLaunchAmountRequest, EditSalaryLaunchAmountUseCase,
};
use crate::application::usecases::salary::resume::{
    ResumeSalaryLaunchesRequest, ResumeSalaryLaunchesUseCase,
};
use crate::application::usecases::salary::run::{LaunchSalariesRequest, LaunchSalariesUseCase};
use crate::application::usecases::salary::settled::{
    LaunchOnSettlementRequest, LaunchOnSettlementUseCase,
};
use crate::application::usecases::salary::stop::{
    StopSalaryLaunchesRequest, StopSalaryLaunchesUseCase,
};
use crate::enterprise::entities::salary_launch::SalaryLaunchStatus;
use crate::infra::database::employee_repository::PgEmployeeRepository;
use crate::infra::database::testing::{action, actions, events, migrate};
use crate::infra::database::time_punch_repository::PgTimePunchRepository;
use crate::infra::events::{subscribers, subscribers_at};

struct Pg {
    pool: PgPool,
    world: World,
}

fn moment(day: &str) -> DateTime<Utc> {
    at(date(day), "10:00")
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let world = World::new();
        let employees = PgEmployeeRepository::new(pool.clone());
        for employee in [&world.jose, &world.maria, &world.antonio] {
            employees
                .register(employee, &action(employee.id()))
                .await
                .unwrap();
        }
        Self {
            pool: pool.clone(),
            world,
        }
    }

    fn ledger(&self) -> PgSalaryLedgerRepository {
        PgSalaryLedgerRepository::new(self.pool.clone())
    }

    fn ports(&self, day: &str) -> SalaryPorts {
        SalaryPorts {
            ledger: Arc::new(self.ledger()),
            finance: Arc::new(self.world.finance()),
            clock: Arc::new(FixedClock(moment(day))),
        }
    }

    fn employees(&self) -> Arc<PgEmployeeRepository> {
        Arc::new(PgEmployeeRepository::new(self.pool.clone()))
    }

    fn punches(&self) -> Arc<PgTimePunchRepository> {
        Arc::new(PgTimePunchRepository::new(self.pool.clone()))
    }

    /// Cassio, Registrado since 2024, R$ 2.500,00 set on 04/11/2026: November and
    /// December requested.
    async fn cassio(&self) -> Employee {
        RegisterEmployeeUseCase::new(
            self.employees(),
            Arc::new(self.world.partners()),
            Arc::new(self.world.memberships()),
            self.ports("2026-11-04"),
        )
        .handle(
            &owner(self.world.company_id),
            RegisterEmployeeRequest {
                partner_id: self.world.cassio_partner,
                kind: Some("registered".to_string()),
                user_id: None,
                job_title: Some("Operador".to_string()),
                admitted_on: Some(date("2024-03-01")),
                notes: None,
                salary: Some(250_000),
                pay_day: None,
                salary_category_id: Some(self.world.salary_category),
                previous_month_paid: None,
                expected_to_punch: None,
                cost_center_id: None,
            },
        )
        .await
        .unwrap()
        .data
    }

    fn terminate_usecase(&self, day: &str) -> TerminateEmployeeUseCase {
        TerminateEmployeeUseCase::new(
            self.employees(),
            self.punches(),
            Arc::new(self.world.partners()),
            Arc::new(self.world.memberships()),
            self.ports(day),
        )
    }

    async fn launch(&self, employee: &Employee, due_month: &str) -> SalaryLaunch {
        self.ledger()
            .launches(
                self.world.company_id,
                employee.id(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap()
            .items
            .into_iter()
            .find(|launch| launch.due_month().label() == due_month)
            .unwrap()
    }

    async fn statuses(&self, employee: &Employee) -> Vec<(String, SalaryLaunchStatus)> {
        let mut rows: Vec<(String, SalaryLaunchStatus)> = self
            .ledger()
            .launches(
                self.world.company_id,
                employee.id(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap()
            .items
            .iter()
            .map(|launch| (launch.due_month().label(), launch.status()))
            .collect();
        rows.reverse();
        rows
    }

    fn subscriber(&self, event_type: &str) -> Arc<dyn EventSubscriber> {
        subscribers(
            self.pool.clone(),
            Arc::new(self.world.finance()),
            Arc::new(self.world.companies()),
        )
        .into_iter()
        .find(|subscriber| subscriber.event_type() == event_type)
        .unwrap()
    }

    async fn deliver<E: Event>(&self, event: &E) {
        let envelope = EventEnvelope::new(&Caller::system(None), event);
        let subscriber = self.subscriber(&envelope.event_type);
        for _ in 0..2 {
            subscriber.handle(&envelope).await.unwrap();
        }
    }

    fn registered(&self, launch: &SalaryLaunch) -> ScheduledSalaryRegistered {
        ScheduledSalaryRegistered {
            company_id: self.world.company_id,
            launch_id: launch.id(),
            employee_payment_id: Uuid::now_v7(),
            title_id: Uuid::now_v7(),
        }
    }

    async fn waiting_on_a_lock(&self) {
        for _ in 0..100 {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(&self.pool)
            .await
            .unwrap();
            if waiting > 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the second connection never waited for the employee row");
    }

    async fn count(&self, table: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM staff.{table} WHERE company_id = $1"
        )))
        .bind(self.world.company_id)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn a_register_writes_the_terms_the_months_their_requests_and_the_audit_together(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;

    let cassio = pg.cassio().await;

    let stored = pg
        .employees()
        .find_by_id(pg.world.company_id, cassio.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.salary(), cassio.salary());
    assert_eq!(
        pg.statuses(&cassio).await,
        [
            ("2026-11".to_string(), SalaryLaunchStatus::Requested),
            ("2026-12".to_string(), SalaryLaunchStatus::Requested),
        ]
    );
    let november = pg.launch(&cassio, "2026-11").await;
    assert_eq!(november.due_on(), date("2026-11-07"));
    assert_eq!(november.reference_month().label(), "2026-10");
    assert_eq!(november.version(), 1);
    let requests = events(&pool, "EmployeeSalaryLaunchRequested").await;
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0]["launch_id"], json!(november.id()));
    assert_eq!(requests[0]["reference_month"], "2026-10-01");
    assert_eq!(requests[0]["due_on"], "2026-11-07");
    assert_eq!(requests[0]["partner_id"], json!(pg.world.cassio_partner));
    let set = actions(&pool, "staff.employee.salary_set").await;
    assert_eq!(set.len(), 1);
    assert_eq!(set[0]["read_permission"], "employee_payment:read");
    assert_eq!(set[0]["after"]["amount"], 250_000);
    let register = actions(&pool, "staff.employee.register").await;
    assert!(register[0]["after"].get("salary").is_none());
}

#[sqlx::test(migrations = false)]
async fn a_change_of_kind_writes_both_records_and_keeps_the_access(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let antonio = &pg.world.antonio;
    let change = || {
        ChangeEmployeeKindUseCase::new(
            pg.employees(),
            pg.punches(),
            Arc::new(pg.world.partners()),
            Arc::new(pg.world.memberships()),
            pg.ports("2026-11-20"),
        )
    };
    let request = |category| ChangeEmployeeKindRequest {
        id: antonio.id(),
        kind: Some("registered".to_string()),
        starts_on: Some(date("2026-11-10")),
        salary: Some(300_000),
        pay_day: None,
        salary_category_id: Some(category),
        previous_month_paid: None,
    };
    let actor = owner(pg.world.company_id);
    let stored = async |id| {
        pg.employees()
            .find_by_id(pg.world.company_id, id)
            .await
            .unwrap()
            .unwrap()
    };

    let refused = change()
        .handle(&actor, request(pg.world.income_category))
        .await;
    assert!(refused.is_err());
    assert_eq!(stored(antonio.id()).await.terminated_on(), None);

    let started = change()
        .handle(&actor, request(pg.world.salary_category))
        .await
        .unwrap()
        .data;

    assert_eq!(
        stored(antonio.id()).await.terminated_on(),
        Some(date("2026-11-09"))
    );
    let new_record = stored(started.id()).await;
    assert_eq!(new_record.user_id(), antonio.user_id());
    assert_eq!(new_record.salary(), started.salary());
    assert_eq!(pg.launch(&started, "2026-12").await.amount(), 210_000);
    assert!(events(&pool, "EmployeeTerminated").await.is_empty());
}

/// Cassio, with November launched, becomes a contractor from 01/11 on: the new record's
/// November waits for the old one's cancellation.
async fn contractor_waiting(pg: &Pg) -> (Employee, Employee) {
    let cassio = pg.cassio().await;
    let december = pg.launch(&cassio, "2026-12").await;
    pg.deliver(&pg.registered(&december)).await;
    let finance = pg.world.finance().salary_paid(
        pg.world.company_id,
        pg.world.cassio_partner,
        date("2026-11-01"),
    );
    let contractor = ChangeEmployeeKindUseCase::new(
        pg.employees(),
        pg.punches(),
        Arc::new(pg.world.partners()),
        Arc::new(pg.world.memberships()),
        SalaryPorts {
            finance: Arc::new(finance),
            ..pg.ports("2026-11-20")
        },
    )
    .handle(
        &owner(pg.world.company_id),
        ChangeEmployeeKindRequest {
            id: cassio.id(),
            kind: Some("contractor".to_string()),
            starts_on: Some(date("2026-11-01")),
            salary: Some(300_000),
            pay_day: Some(10),
            salary_category_id: Some(pg.world.salary_category),
            previous_month_paid: None,
        },
    )
    .await
    .unwrap()
    .data;
    let waiting = pg.launch(&contractor, "2026-12").await;
    assert_eq!(waiting.rejection_code(), Some("waiting_cancellation"));
    (cassio, contractor)
}

#[sqlx::test(migrations = false)]
async fn a_month_waits_for_the_cancellation_of_the_persons_other_record(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (cassio, contractor) = contractor_waiting(&pg).await;
    let old = pg.launch(&cassio, "2026-12").await;
    assert_eq!(old.status(), SalaryLaunchStatus::Withdrawing);
    let asked = events(&pool, "EmployeeSalaryLaunchRequested").await.len();

    pg.deliver(&ScheduledSalaryCanceled {
        company_id: pg.world.company_id,
        launch_id: old.id(),
    })
    .await;

    assert_eq!(
        pg.launch(&contractor, "2026-12").await.status(),
        SalaryLaunchStatus::Requested
    );
    assert_eq!(
        events(&pool, "EmployeeSalaryLaunchRequested").await.len(),
        asked + 1
    );
}

#[sqlx::test(migrations = false)]
async fn a_rehire_in_the_month_of_the_old_salary_writes_it_as_not_launched(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    let december = pg.launch(&cassio, "2026-12").await;
    pg.deliver(&pg.registered(&december)).await;
    sqlx::query("UPDATE staff.employees SET terminated_on = '2026-11-10' WHERE id = $1")
        .bind(cassio.id())
        .execute(&pool)
        .await
        .unwrap();
    let finance = pg.world.finance().salary_paid(
        pg.world.company_id,
        pg.world.cassio_partner,
        date("2026-11-01"),
    );

    let rehired = RegisterEmployeeUseCase::new(
        pg.employees(),
        Arc::new(pg.world.partners()),
        Arc::new(pg.world.memberships()),
        SalaryPorts {
            finance: Arc::new(finance),
            ..pg.ports("2026-11-20")
        },
    )
    .handle(
        &owner(pg.world.company_id),
        RegisterEmployeeRequest {
            partner_id: pg.world.cassio_partner,
            kind: Some("registered".to_string()),
            user_id: None,
            job_title: Some("Operador".to_string()),
            admitted_on: Some(date("2026-11-20")),
            notes: None,
            salary: Some(300_000),
            pay_day: None,
            salary_category_id: Some(pg.world.salary_category),
            previous_month_paid: None,
            expected_to_punch: None,
            cost_center_id: None,
        },
    )
    .await
    .unwrap()
    .data;

    let held = pg.launch(&rehired, "2026-12").await;
    assert_eq!(held.status(), SalaryLaunchStatus::Rejected);
    assert_eq!(held.rejection_code(), Some("other_record_salary"));
    assert_eq!(
        pg.launch(&cassio, "2026-12").await.status(),
        SalaryLaunchStatus::Launched
    );
}

#[sqlx::test(migrations = false)]
async fn the_daily_job_asks_a_waiting_month_whose_answer_was_missed(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (cassio, contractor) = contractor_waiting(&pg).await;
    let run = || {
        LaunchSalariesUseCase::new(
            Arc::new(pg.ledger()),
            pg.employees(),
            Arc::new(pg.world.finance()),
            Arc::new(pg.world.companies()),
            Arc::new(FixedClock(moment("2026-11-22"))),
        )
    };
    run()
        .handle(&Caller::system(None), LaunchSalariesRequest)
        .await
        .unwrap();
    assert_eq!(
        events(&pool, "EmployeeSalaryLaunchWithdrawn").await.len(),
        2,
        "the cancellation without an answer is sent again"
    );
    assert_eq!(
        pg.launch(&contractor, "2026-12").await.status(),
        SalaryLaunchStatus::Rejected
    );

    sqlx::query("UPDATE staff.salary_launches SET status = 'withdrawn' WHERE id = $1")
        .bind(pg.launch(&cassio, "2026-12").await.id())
        .execute(&pool)
        .await
        .unwrap();
    run()
        .handle(&Caller::system(None), LaunchSalariesRequest)
        .await
        .unwrap();

    assert_eq!(
        pg.launch(&contractor, "2026-12").await.status(),
        SalaryLaunchStatus::Requested
    );
}

#[sqlx::test(migrations = false)]
async fn finance_answers_are_applied_once_and_bump_the_version(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    let november = pg.launch(&cassio, "2026-11").await;

    pg.deliver(&pg.registered(&november)).await;

    let launched = pg.launch(&cassio, "2026-11").await;
    assert_eq!(launched.status(), SalaryLaunchStatus::Launched);
    assert_eq!(launched.version(), 2);
    assert!(launched.title_id().is_some());
    let audits = actions(&pool, "staff.employee.salary_launch").await;
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0]["after"]["launch_id"], json!(november.id()));
    assert_eq!(audits[0]["actor"]["kind"], "system");
}

#[sqlx::test(migrations = false)]
async fn an_answer_for_another_company_is_acknowledged_with_no_write(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    let november = pg.launch(&cassio, "2026-11").await;

    pg.deliver(&ScheduledSalaryRegistered {
        company_id: Uuid::now_v7(),
        ..pg.registered(&november)
    })
    .await;

    assert_eq!(pg.launch(&cassio, "2026-11").await, november);
    assert!(
        actions(&pool, "staff.employee.salary_launch")
            .await
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn an_answer_for_an_unknown_launch_is_acknowledged(pool: PgPool) {
    let pg = Pg::new(&pool).await;

    pg.deliver(&ScheduledSalaryCanceled {
        company_id: pg.world.company_id,
        launch_id: Uuid::now_v7(),
    })
    .await;
}

/// E1-M1, required test (QA [Backend]). The termination is on 31/10 so that December
/// (requested) is after the month that pays the termination month (U-2: November pays
/// October); the race is the one of the ADR's 30/11 example, one month earlier.
#[sqlx::test(migrations = false)]
async fn terminate_racing_scheduled_salary_registered_still_withdraws(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    let december = pg.launch(&cassio, "2026-12").await;

    // A: terminate holds the employee row.
    let mut tx_a = pool.begin().await.unwrap();
    let mut terminated = cassio.clone();
    terminated
        .terminate(Some(date("2026-10-31")), None)
        .unwrap();
    let actor = owner(pg.world.company_id);
    let terminate_action =
        ActionPerformed::new(&actor, "staff.employee.terminate", "employee", cassio.id());
    let effects = save_in(
        &mut tx_a,
        &terminated,
        &[terminate_action],
        &LedgerCommand::Reconcile {
            today: date("2026-11-10"),
            retry_rejected: false,
            paid: Default::default(),
            with_payment: Default::default(),
            raise: None,
        },
        &actor,
        moment("2026-11-10"),
    )
    .await
    .unwrap();
    assert_eq!(effects.withdrawn_months.len(), 1);

    // B: finance's answer for December must wait for A.
    let subscriber = pg.subscriber(ScheduledSalaryRegistered::TYPE);
    let envelope = EventEnvelope::new(&Caller::system(None), &pg.registered(&december));
    let b = tokio::spawn(async move {
        subscriber
            .handle(&envelope)
            .await
            .map_err(|e| e.to_string())
    });
    pg.waiting_on_a_lock().await;
    assert!(!b.is_finished());

    tx_a.commit().await.unwrap();
    b.await.unwrap().unwrap();

    let stored = pg.launch(&cassio, "2026-12").await;
    assert_eq!(stored.status(), SalaryLaunchStatus::Withdrawing);
    assert_eq!(stored.version(), december.version() + 2);
    let withdrawn = events(&pool, "EmployeeSalaryLaunchWithdrawn").await;
    assert_eq!(withdrawn.len(), 1);
    assert_eq!(withdrawn[0]["launch_id"], json!(december.id()));
    assert_eq!(withdrawn[0]["reason"], "terminated");
}

/// E1-M1, the mirror: the answer holds the lock first; terminate waits, then withdraws.
#[sqlx::test(migrations = false)]
async fn terminate_racing_scheduled_salary_registered_still_withdraws_when_the_answer_commits_first(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    let december = pg.launch(&cassio, "2026-12").await;

    // B: finance's answer holds the employee row.
    let mut tx_b = pool.begin().await.unwrap();
    let applied = answer_in(
        &mut tx_b,
        pg.world.company_id,
        &LedgerCommand::Registered {
            launch_id: december.id(),
            employee_payment_id: Uuid::now_v7(),
            title_id: Uuid::now_v7(),
        },
        &shared_kernel::Actor::system(None, pg.world.company_id),
        moment("2026-11-10"),
        &InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "staff.ScheduledSalaryRegistered",
        },
    )
    .await
    .unwrap();
    assert!(applied);

    // A: the terminate use case must wait for B, then must not fail.
    let usecase = pg.terminate_usecase("2026-11-10");
    let company_id = pg.world.company_id;
    let cassio_id = cassio.id();
    let a = tokio::spawn(async move {
        usecase
            .handle(
                &owner(company_id),
                TerminateEmployeeRequest {
                    id: cassio_id,
                    terminated_on: Some(date("2026-10-31")),
                },
            )
            .await
            .map(|response| response.withdrawn_months.len())
    });
    pg.waiting_on_a_lock().await;
    assert!(!a.is_finished());

    tx_b.commit().await.unwrap();
    let withdrawn_months: Result<usize, UseCaseError> = a.await.unwrap();
    assert_eq!(withdrawn_months.unwrap(), 1);

    let stored = pg.launch(&cassio, "2026-12").await;
    assert_eq!(stored.status(), SalaryLaunchStatus::Withdrawing);
    assert_eq!(stored.version(), december.version() + 2);
    let withdrawn = events(&pool, "EmployeeSalaryLaunchWithdrawn").await;
    assert_eq!(withdrawn.len(), 1);
    assert_eq!(withdrawn[0]["launch_id"], json!(december.id()));
}

/// N1: the answers reach a removed employee; then the purge succeeds (E1-M2).
#[sqlx::test(migrations = false)]
async fn a_removed_employee_gets_his_cancellations_and_is_then_purged(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    for month in ["2026-11", "2026-12"] {
        let launch = pg.launch(&cassio, month).await;
        pg.deliver(&pg.registered(&launch)).await;
    }
    let purge = PurgeEmployeeUseCase::new(
        pg.employees(),
        pg.punches(),
        Arc::new(pg.world.partners()),
        Arc::new(pg.world.memberships()),
        Arc::new(pg.ledger()),
    );
    let boss = owner(pg.world.company_id);

    let refused = purge
        .handle(&boss, PurgeEmployeeRequest { id: cassio.id() })
        .await;
    RemoveEmployeeUseCase::new(
        pg.employees(),
        pg.punches(),
        Arc::new(pg.world.partners()),
        Arc::new(pg.world.memberships()),
        pg.ports("2026-11-10"),
    )
    .handle(&boss, RemoveEmployeeRequest { id: cassio.id() })
    .await
    .unwrap();
    let withdrawn = events(&pool, "EmployeeSalaryLaunchWithdrawn").await;
    assert_eq!(withdrawn.len(), 2);
    assert!(withdrawn.iter().all(|event| event["reason"] == "removed"));
    for month in ["2026-11", "2026-12"] {
        let launch = pg.launch(&cassio, month).await;
        pg.deliver(&ScheduledSalaryCanceled {
            company_id: pg.world.company_id,
            launch_id: launch.id(),
        })
        .await;
    }
    assert_eq!(
        pg.statuses(&cassio).await,
        [
            ("2026-11".to_string(), SalaryLaunchStatus::Withdrawn),
            ("2026-12".to_string(), SalaryLaunchStatus::Withdrawn),
        ]
    );
    purge
        .handle(&boss, PurgeEmployeeRequest { id: cassio.id() })
        .await
        .unwrap();

    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
            code: "employee_has_salary_launches",
            ..
        }))
    ));
    assert_eq!(pg.count("salary_launches").await, 0);
    assert_eq!(pg.count("employee_salaries").await, 0);
    let audit = actions(&pool, "staff.employee.purge").await;
    assert_eq!(audit[0]["after"]["salary_launches"], 2);
    let cancels = actions(&pool, "staff.employee.salary_launch_cancel").await;
    assert_eq!(cancels.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn the_repository_purge_refuses_live_launches_under_the_lock(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;

    let result = pg.employees().purge(&cassio, &action(cassio.id())).await;

    assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    assert_eq!(pg.count("salary_launches").await, 2);
}

#[sqlx::test(migrations = false)]
async fn the_job_launches_the_new_month_once_and_records_its_run(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    let run = |day: &str| {
        LaunchSalariesUseCase::new(
            Arc::new(pg.ledger()),
            pg.employees(),
            Arc::new(FakeFinanceDirectory::default()),
            Arc::new(pg.world.companies()),
            Arc::new(FixedClock(moment(day))),
        )
    };

    let first = run("2026-12-01")
        .handle(&Caller::system(None), LaunchSalariesRequest)
        .await
        .unwrap()
        .data;
    let again = run("2026-12-01")
        .handle(&Caller::system(None), LaunchSalariesRequest)
        .await
        .unwrap()
        .data;

    assert_eq!((first.launched, again.launched), (1, 0));
    assert_eq!(first.employees, 1);
    assert_eq!(
        pg.launch(&cassio, "2027-01").await.due_on(),
        date("2027-01-07")
    );
    let runs = actions(&pool, "staff.salary_launch_run").await;
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0]["after"]["launched"], 1);
}

#[sqlx::test(migrations = false)]
async fn the_job_asks_again_a_request_stuck_for_a_day(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    let november = pg.launch(&cassio, "2026-11").await;

    LaunchSalariesUseCase::new(
        Arc::new(pg.ledger()),
        pg.employees(),
        Arc::new(FakeFinanceDirectory::default()),
        Arc::new(pg.world.companies()),
        Arc::new(FixedClock(
            moment("2026-11-05") + chrono::Duration::hours(1),
        )),
    )
    .handle(&Caller::system(None), LaunchSalariesRequest)
    .await
    .unwrap();

    let after = pg.launch(&cassio, "2026-11").await;
    assert_eq!(after.attempts(), 2);
    assert_eq!(after.version(), november.version() + 1);
    assert_eq!(
        events(&pool, "EmployeeSalaryLaunchRequested").await.len(),
        4
    );
}

#[sqlx::test(migrations = false)]
async fn a_partner_purge_drops_the_terms_and_keeps_the_ledger(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;

    pg.deliver(&PartnerPurged {
        partner_id: pg.world.cassio_partner,
        company_id: pg.world.company_id,
    })
    .await;

    assert_eq!(pg.count("employee_salaries").await, 0);
    assert_eq!(pg.count("salary_launches").await, 2);
    let stored = pg
        .employees()
        .find_by_id(pg.world.company_id, cassio.id())
        .await
        .unwrap()
        .unwrap();
    assert!(stored.salary().is_none());
}

#[sqlx::test(migrations = false)]
async fn a_company_purge_deletes_the_terms_and_the_ledger(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.cassio().await;
    let other = Pg {
        pool: pool.clone(),
        world: World::new(),
    };
    for employee in [&other.world.jose] {
        PgEmployeeRepository::new(pool.clone())
            .register(employee, &action(employee.id()))
            .await
            .unwrap();
    }
    other.cassio().await;

    pg.deliver(&CompanyPurged {
        company_id: pg.world.company_id,
    })
    .await;

    assert_eq!(pg.count("salary_launches").await, 0);
    assert_eq!(pg.count("employee_salaries").await, 0);
    assert_eq!(pg.count("employees").await, 0);
    assert_eq!(other.count("salary_launches").await, 2);
    let records = actions(&pool, "staff.company_purged").await;
    assert_eq!(records[0]["after"]["salary_launches"], 2);
    assert_eq!(records[0]["after"]["employee_salaries"], 1);
}

// ---------------------------------------------------------------------------------------
// QA [Backend], ADR 0015 S1: independent verification on PostgreSQL.
// ---------------------------------------------------------------------------------------

mod qa {
    use std::collections::BTreeSet;

    use shared_kernel::events::{ScheduledSalaryCancelRefused, ScheduledSalaryRejected};

    use super::*;
    use crate::application::usecases::employee::update::{
        UpdateEmployeeRequest, UpdateEmployeeUseCase,
    };
    use crate::infra::database::export::export_company;

    fn job(pg: &Pg, now: DateTime<Utc>) -> LaunchSalariesUseCase {
        LaunchSalariesUseCase::new(
            Arc::new(pg.ledger()),
            pg.employees(),
            Arc::new(FakeFinanceDirectory::default()),
            Arc::new(pg.world.companies()),
            Arc::new(FixedClock(now)),
        )
    }

    async fn run_job(pg: &Pg, now: DateTime<Utc>) -> crate::LaunchRunCounts {
        job(pg, now)
            .handle(&Caller::system(None), LaunchSalariesRequest)
            .await
            .unwrap()
            .data
    }

    fn update_usecase(pg: &Pg, day: &str) -> UpdateEmployeeUseCase {
        UpdateEmployeeUseCase::new(
            pg.employees(),
            pg.punches(),
            Arc::new(pg.world.partners()),
            Arc::new(pg.world.memberships()),
            pg.ports(day),
        )
    }

    fn remove_usecase(pg: &Pg, day: &str) -> RemoveEmployeeUseCase {
        RemoveEmployeeUseCase::new(
            pg.employees(),
            pg.punches(),
            Arc::new(pg.world.partners()),
            Arc::new(pg.world.memberships()),
            pg.ports(day),
        )
    }

    fn purge_usecase(pg: &Pg) -> PurgeEmployeeUseCase {
        PurgeEmployeeUseCase::new(
            pg.employees(),
            pg.punches(),
            Arc::new(pg.world.partners()),
            Arc::new(pg.world.memberships()),
            Arc::new(pg.ledger()),
        )
    }

    async fn amounts(pg: &Pg, employee: &Employee) -> Vec<(String, i64, NaiveDate)> {
        let mut rows: Vec<(String, i64, NaiveDate)> = pg
            .ledger()
            .launches(
                pg.world.company_id,
                employee.id(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap()
            .items
            .iter()
            .filter(|launch| launch.status() != SalaryLaunchStatus::Withdrawn)
            .map(|launch| (launch.due_month().label(), launch.amount(), launch.due_on()))
            .collect();
        rows.reverse();
        rows
    }

    fn requested(month: &str) -> (String, SalaryLaunchStatus) {
        (month.to_string(), SalaryLaunchStatus::Requested)
    }

    /// AC-22 + the derived window: two open launches; every month turn adds one, by the
    /// job, once; the day of the run is Brasília's (23:30 on 30/11 in Brasília is
    /// already 01/12 in UTC and must not launch January).
    #[sqlx::test(migrations = false)]
    async fn qa_the_job_keeps_two_months_ahead_across_month_turns_in_brasilia_time(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await;

        let late_november = at(date("2026-11-30"), "23:30");
        let before = run_job(&pg, late_november).await;
        let december = run_job(&pg, at(date("2026-12-01"), "00:05")).await;
        let december_again = run_job(&pg, at(date("2026-12-01"), "12:00")).await;
        let january = run_job(&pg, at(date("2027-01-01"), "00:05")).await;

        assert_eq!(
            before.launched, 0,
            "30/11 23:30 in Brasília is still November"
        );
        assert_eq!(december.launched, 1);
        assert_eq!(december_again.launched, 0);
        assert_eq!(january.launched, 1);
        assert_eq!(
            pg.statuses(&cassio).await,
            [
                requested("2026-11"),
                requested("2026-12"),
                requested("2027-01"),
                requested("2027-02"),
            ]
        );
        assert_eq!(
            pg.launch(&cassio, "2027-02").await.due_on(),
            date("2027-02-05")
        );
        assert_eq!(
            pg.launch(&cassio, "2027-02")
                .await
                .reference_month()
                .label(),
            "2027-01"
        );
        // One new launch per month turn; the re-run of the same day adds none. The
        // other requests are the E1-L4 re-asks of rows finance never answered.
        let requests = events(&pool, "EmployeeSalaryLaunchRequested").await;
        let distinct: BTreeSet<String> = requests
            .iter()
            .map(|event| event["launch_id"].to_string())
            .collect();
        assert_eq!(distinct.len(), 4);
        assert_eq!(
            december_again.retried, 0,
            "no second re-ask in the same day"
        );
    }

    /// Q-E7 / AC-26: employees registered before the change (no salary) launch nothing;
    /// setting the salary later launches from that month on, the current one overdue.
    #[sqlx::test(migrations = false)]
    async fn qa_existing_employees_without_salary_launch_nothing_until_it_is_set(pool: PgPool) {
        let pg = Pg::new(&pool).await;

        let counts = run_job(&pg, moment("2026-11-20")).await;
        assert_eq!(
            (counts.companies, counts.employees, counts.launched),
            (0, 0, 0)
        );
        assert_eq!(pg.count("salary_launches").await, 0);

        let jose = pg.world.jose.clone();
        let launched = update_usecase(&pg, "2026-11-20")
            .handle(
                &owner(pg.world.company_id),
                UpdateEmployeeRequest {
                    salary: Some(Some(180_000)),
                    salary_category_id: Some(Some(pg.world.salary_category)),
                    previous_month_paid: Some(false),
                    ..UpdateEmployeeRequest::new(jose.id())
                },
            )
            .await
            .unwrap()
            .launched;

        assert_eq!(
            launched
                .iter()
                .map(|launch| (launch.due_month().label(), launch.due_on()))
                .collect::<Vec<_>>(),
            [
                ("2026-11".to_string(), date("2026-11-07")),
                ("2026-12".to_string(), date("2026-12-05")),
            ]
        );
        let stored = pg
            .employees()
            .find_by_id(pg.world.company_id, jose.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.salary().unwrap().starts_month().label(), "2026-11");
        assert_eq!(run_job(&pg, moment("2026-11-21")).await.launched, 0);
    }

    /// FOL F2b: the month informed as paid is stored, survives a later change, and the job
    /// never launches it.
    #[sqlx::test(migrations = false)]
    async fn a_previous_month_informed_as_paid_is_stored_and_never_launched(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let jose = pg.world.jose.clone();
        let set = |day: &'static str, salary: i64| {
            let usecase = update_usecase(&pg, day);
            let actor = owner(pg.world.company_id);
            let request = UpdateEmployeeRequest {
                salary: Some(Some(salary)),
                salary_category_id: Some(Some(pg.world.salary_category)),
                previous_month_paid: Some(true),
                ..UpdateEmployeeRequest::new(jose.id())
            };
            async move { usecase.handle(&actor, request).await.unwrap() }
        };

        set("2026-11-20", 180_000).await;
        for due_month in ["2026-12", "2027-01"] {
            let launch = pg.launch(&jose, due_month).await;
            pg.deliver(&pg.registered(&launch)).await;
        }
        set("2026-11-22", 190_000).await;
        run_job(&pg, moment("2026-11-23")).await;

        let stored = pg
            .employees()
            .find_by_id(pg.world.company_id, jose.id())
            .await
            .unwrap()
            .unwrap();
        let terms = stored.salary().unwrap();
        assert_eq!(terms.amount(), 190_000);
        assert_eq!(terms.starts_month().label(), "2026-12");
        assert_eq!(
            terms.informed_paid_month().map(|month| month.label()),
            Some("2026-10".to_string())
        );
        assert_eq!(pg.count("salary_launches").await, 2);
    }

    /// FOL F2b: an admission moved back stores the month informed as paid and the new start.
    #[sqlx::test(migrations = false)]
    async fn an_admission_moved_back_stores_the_month_informed_as_paid(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let jose = pg.world.jose.clone();
        let save = |day: &'static str, request: UpdateEmployeeRequest| {
            let usecase = update_usecase(&pg, day);
            let actor = owner(pg.world.company_id);
            async move { usecase.handle(&actor, request).await.unwrap() }
        };
        save(
            "2026-11-12",
            UpdateEmployeeRequest {
                admitted_on: Some(date("2026-11-10")),
                salary: Some(Some(180_000)),
                salary_category_id: Some(Some(pg.world.salary_category)),
                ..UpdateEmployeeRequest::new(jose.id())
            },
        )
        .await;
        let december = pg.launch(&jose, "2026-12").await;
        assert_eq!(
            (december.amount(), december.worked_days()),
            (126_000, Some(21)),
            "21 of 30 days"
        );
        for month in ["2026-12", "2027-01"] {
            let launch = pg.launch(&jose, month).await;
            pg.deliver(&pg.registered(&launch)).await;
        }
        save(
            "2026-11-20",
            UpdateEmployeeRequest {
                admitted_on: Some(jose.admitted_on()),
                previous_month_paid: Some(true),
                ..UpdateEmployeeRequest::new(jose.id())
            },
        )
        .await;

        let stored = pg
            .employees()
            .find_by_id(pg.world.company_id, jose.id())
            .await
            .unwrap()
            .unwrap();
        let terms = stored.salary().unwrap();
        assert_eq!(terms.starts_month().label(), "2026-12");
        assert_eq!(
            terms.informed_paid_month().map(|month| month.label()),
            Some("2026-10".to_string())
        );
        assert_eq!(pg.count("salary_launches").await, 2);
        let december = pg.launch(&jose, "2026-12").await;
        assert_eq!(
            (december.worked_days(), december.pending_worked_days()),
            (Some(21), Some(30))
        );
        assert_eq!(december.pending_amount(), Some(180_000));

        pg.deliver(&shared_kernel::events::ScheduledSalaryAmountChanged {
            company_id: pg.world.company_id,
            launch_id: december.id(),
            change_id: december.amount_change_id().unwrap(),
            amount: 180_000,
        })
        .await;
        let december = pg.launch(&jose, "2026-12").await;
        assert_eq!(
            (december.worked_days(), december.pending_worked_days()),
            (Some(30), None)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn an_edited_amount_is_stored_with_what_the_salary_gives(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await;
        let launch = pg.launch(&cassio, "2026-12").await;
        pg.deliver(&pg.registered(&launch)).await;

        EditSalaryLaunchAmountUseCase::new(pg.employees(), pg.ports("2026-11-10"))
            .handle(
                &owner(pg.world.company_id),
                EditSalaryLaunchAmountRequest {
                    employee_id: cassio.id(),
                    launch_id: launch.id(),
                    amount: Some(launch.amount() - 50_000),
                    reason: Some("Faltas".to_string()),
                },
            )
            .await
            .unwrap();

        let stored = pg.launch(&cassio, "2026-12").await;
        assert_eq!(stored.amount(), launch.amount());
        assert_eq!(stored.pending_amount(), Some(launch.amount() - 50_000));
        assert_eq!(stored.scheduled_amount(), Some(launch.amount()));
    }

    #[sqlx::test(migrations = false)]
    async fn a_stop_is_stored_and_a_resume_closes_it(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await;
        let launch = pg.launch(&cassio, "2026-12").await;
        pg.deliver(&pg.registered(&launch)).await;
        let actor = owner(pg.world.company_id);

        StopSalaryLaunchesUseCase::new(pg.employees(), pg.ports("2026-11-10"))
            .handle(
                &actor,
                StopSalaryLaunchesRequest {
                    employee_id: cassio.id(),
                    month: Some("2026-11".to_string()),
                    only_this_month: false,
                    reason: Some("Afastado".to_string()),
                },
            )
            .await
            .unwrap();

        let stopped = pg.launch(&cassio, "2026-12").await;
        assert_eq!(stopped.status(), SalaryLaunchStatus::Withdrawing);
        assert_eq!(stopped.cancel_reason(), Some("stopped"));

        let resumed = ResumeSalaryLaunchesUseCase::new(pg.employees(), pg.ports("2026-12-10"))
            .handle(
                &actor,
                ResumeSalaryLaunchesRequest {
                    employee_id: cassio.id(),
                    month: Some("2026-12".to_string()),
                },
            )
            .await
            .unwrap();

        assert_eq!(resumed.launched_months.len(), 1);
        let stored = pg
            .ledger()
            .stops(pg.world.company_id, cassio.id())
            .await
            .unwrap();
        assert_eq!(stored, resumed.data);
        assert_eq!(
            stored.rows()[0].last.map(|month| month.label()).as_deref(),
            Some("2026-11")
        );
        let elsewhere = pg
            .ledger()
            .stops(Uuid::now_v7(), cassio.id())
            .await
            .unwrap();
        assert!(elsewhere.rows().is_empty());
    }

    /// A month launched before the days were kept (NULL) keeps its full amount.
    #[sqlx::test(migrations = false)]
    async fn a_month_launched_before_the_proportional_rule_keeps_its_amount(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let jose = pg.world.jose.clone();
        let actor = owner(pg.world.company_id);
        update_usecase(&pg, "2026-11-12")
            .handle(
                &actor,
                UpdateEmployeeRequest {
                    admitted_on: Some(date("2026-11-10")),
                    salary: Some(Some(180_000)),
                    salary_category_id: Some(Some(pg.world.salary_category)),
                    ..UpdateEmployeeRequest::new(jose.id())
                },
            )
            .await
            .unwrap();
        for month in ["2026-12", "2027-01"] {
            let launch = pg.launch(&jose, month).await;
            pg.deliver(&pg.registered(&launch)).await;
        }
        sqlx::query("UPDATE staff.salary_launches SET worked_days = NULL, amount = 180000")
            .execute(&pool)
            .await
            .unwrap();

        update_usecase(&pg, "2026-11-13")
            .handle(
                &actor,
                UpdateEmployeeRequest {
                    admitted_on: Some(date("2026-11-20")),
                    ..UpdateEmployeeRequest::new(jose.id())
                },
            )
            .await
            .unwrap();

        let december = pg.launch(&jose, "2026-12").await;
        assert_eq!(
            (december.amount(), december.pending_amount()),
            (180_000, None)
        );
        assert_eq!(december.worked_days(), None);
    }

    /// AC-25 / Q-E3: a raise applies only to months not launched yet; a rejected month is
    /// asked again at once with the new terms and keeps its last code (E1-L6).
    #[sqlx::test(migrations = false)]
    async fn qa_a_raise_reaches_only_unlaunched_months_and_rejected_ones(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await;
        let november = pg.launch(&cassio, "2026-11").await;
        let december = pg.launch(&cassio, "2026-12").await;
        pg.deliver(&pg.registered(&november)).await;
        pg.deliver(&ScheduledSalaryRejected {
            company_id: pg.world.company_id,
            launch_id: december.id(),
            code: "category_kind_mismatch".to_string(),
        })
        .await;

        update_usecase(&pg, "2026-11-10")
            .handle(
                &owner(pg.world.company_id),
                UpdateEmployeeRequest {
                    salary: Some(Some(270_000)),
                    ..UpdateEmployeeRequest::new(cassio.id())
                },
            )
            .await
            .unwrap();
        run_job(&pg, at(date("2026-12-01"), "00:05")).await;

        assert_eq!(
            amounts(&pg, &cassio).await,
            [
                ("2026-11".to_string(), 250_000, date("2026-11-07")),
                ("2026-12".to_string(), 270_000, date("2026-12-05")),
                ("2027-01".to_string(), 270_000, date("2027-01-07")),
            ]
        );
        let retried = pg.launch(&cassio, "2026-12").await;
        assert_eq!(retried.id(), december.id(), "same launch_id for finance");
        assert_eq!(retried.status(), SalaryLaunchStatus::Requested);
        // Asked again on the raise (10/11), then once more by the job of 01/12 because
        // finance never answered (stuck > 24 h, E1-L4).
        assert_eq!(retried.attempts(), 3);
        assert_eq!(retried.rejection_code(), Some("category_kind_mismatch"));
        let requests = events(&pool, "EmployeeSalaryLaunchRequested").await;
        let december_requests: Vec<_> = requests
            .iter()
            .filter(|event| event["launch_id"] == json!(december.id()))
            .collect();
        assert_eq!(december_requests.len(), 3);
        assert_eq!(december_requests[0]["amount"], 250_000);
        assert!(
            december_requests[1..]
                .iter()
                .all(|event| event["amount"] == 270_000)
        );
    }

    /// E1-L4 / Decision 4: a rejected month is asked again only after 12 h, a stuck
    /// request only after 24 h, with the same launch; re-running the job the same hour
    /// asks nothing more.
    #[sqlx::test(migrations = false)]
    async fn qa_the_job_retries_on_its_own_clock_and_never_twice_the_same_run(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await; // asked on 04/11 10:00
        let november = pg.launch(&cassio, "2026-11").await;
        pg.deliver(&ScheduledSalaryRejected {
            company_id: pg.world.company_id,
            launch_id: november.id(),
            code: "partner_not_employee".to_string(),
        })
        .await;

        let early = run_job(&pg, at(date("2026-11-04"), "20:00")).await;
        assert_eq!(
            early.retried, 0,
            "10 h after the request: neither 12 h nor 24 h"
        );
        let next_day = run_job(&pg, at(date("2026-11-05"), "00:05")).await;
        assert_eq!(next_day.retried, 1, "the rejected November after 14 h");
        let same_run = run_job(&pg, at(date("2026-11-05"), "00:06")).await;
        assert_eq!(same_run.retried, 0);
        let two_days = run_job(&pg, at(date("2026-11-06"), "00:05")).await;
        // December has been requested since 04/11 10:00 (38 h) and November since
        // 05/11 00:05 (24 h exactly, not older): only December.
        assert_eq!(two_days.retried, 1);

        let nov = pg.launch(&cassio, "2026-11").await;
        let dec = pg.launch(&cassio, "2026-12").await;
        assert_eq!((nov.id(), nov.attempts()), (november.id(), 2));
        assert_eq!(dec.attempts(), 2);
        assert_eq!(dec.status(), SalaryLaunchStatus::Requested);
    }

    /// Termination keeps the month that pays it, withdraws later ones; undoing it before
    /// finance answered keeps the month (no withdrawal reaches finance).
    #[sqlx::test(migrations = false)]
    async fn qa_terminate_then_undo_before_the_answer_keeps_the_month(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await;
        let november = pg.launch(&cassio, "2026-11").await;
        let december = pg.launch(&cassio, "2026-12").await;
        pg.deliver(&pg.registered(&november)).await;

        let terminated = pg
            .terminate_usecase("2026-11-10")
            .handle(
                &owner(pg.world.company_id),
                TerminateEmployeeRequest {
                    id: cassio.id(),
                    terminated_on: Some(date("2026-10-31")),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            terminated
                .withdrawn_months
                .iter()
                .map(|month| month.label())
                .collect::<Vec<_>>(),
            ["2026-12"]
        );
        assert!(
            pg.launch(&cassio, "2026-12")
                .await
                .withdrawal_requested_at()
                .is_some()
        );

        update_usecase(&pg, "2026-11-11")
            .handle(
                &owner(pg.world.company_id),
                UpdateEmployeeRequest {
                    terminated_on: Some(None),
                    ..UpdateEmployeeRequest::new(cassio.id())
                },
            )
            .await
            .unwrap();
        pg.deliver(&pg.registered(&december)).await;

        assert_eq!(
            pg.statuses(&cassio).await,
            [
                ("2026-11".to_string(), SalaryLaunchStatus::Launched),
                ("2026-12".to_string(), SalaryLaunchStatus::Launched),
            ]
        );
        assert!(
            events(&pool, "EmployeeSalaryLaunchWithdrawn")
                .await
                .is_empty()
        );
    }

    /// Termination of a launched month, finance cancels it, then the termination is
    /// undone: the month comes back as a new launch (new key), never two live rows.
    #[sqlx::test(migrations = false)]
    async fn qa_terminate_cancel_then_undo_relaunches_the_month_once(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await;
        let december = pg.launch(&cassio, "2026-12").await;
        pg.deliver(&pg.registered(&december)).await;
        pg.terminate_usecase("2026-11-10")
            .handle(
                &owner(pg.world.company_id),
                TerminateEmployeeRequest {
                    id: cassio.id(),
                    terminated_on: Some(date("2026-10-31")),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            pg.launch(&cassio, "2026-12").await.status(),
            SalaryLaunchStatus::Withdrawing
        );
        pg.deliver(&ScheduledSalaryCanceled {
            company_id: pg.world.company_id,
            launch_id: december.id(),
        })
        .await;
        // The job does not relaunch for a terminated employee.
        assert_eq!(run_job(&pg, moment("2026-11-12")).await.launched, 0);

        update_usecase(&pg, "2026-11-13")
            .handle(
                &owner(pg.world.company_id),
                UpdateEmployeeRequest {
                    terminated_on: Some(None),
                    ..UpdateEmployeeRequest::new(cassio.id())
                },
            )
            .await
            .unwrap();
        run_job(&pg, moment("2026-11-14")).await;

        let live: Vec<_> = amounts(&pg, &cassio).await;
        assert_eq!(
            live.iter().map(|row| row.0.as_str()).collect::<Vec<_>>(),
            ["2026-11", "2026-12"]
        );
        assert_eq!(
            pg.count("salary_launches").await,
            3,
            "the withdrawn row stays"
        );
        let new_december = pg.launch(&cassio, "2026-12").await;
        assert_ne!(new_december.id(), december.id());
        assert_eq!(new_december.status(), SalaryLaunchStatus::Requested);
    }

    /// N1 with the other answers: a removed employee still receives Registered (→
    /// withdrawing, reason removed) and Rejected (→ withdrawn) for months that were only
    /// requested; then Canceled and CancelRefused; purge succeeds with `kept` rows.
    #[sqlx::test(migrations = false)]
    async fn qa_removed_employee_requested_months_follow_every_answer_then_purge(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await;
        let november = pg.launch(&cassio, "2026-11").await;
        let december = pg.launch(&cassio, "2026-12").await;
        let boss = owner(pg.world.company_id);

        let removed = remove_usecase(&pg, "2026-11-05")
            .handle(&boss, RemoveEmployeeRequest { id: cassio.id() })
            .await
            .unwrap();
        assert_eq!(removed.withdrawn_months.len(), 2);
        assert!(
            events(&pool, "EmployeeSalaryLaunchWithdrawn")
                .await
                .is_empty(),
            "no withdrawal before finance answered the request"
        );
        let refused = purge_usecase(&pg)
            .handle(&boss, PurgeEmployeeRequest { id: cassio.id() })
            .await;
        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                code: "employee_has_salary_launches",
                ref message,
            })) if message == "Remova o funcionário antes: isso cancela os salários lançados ainda não pagos."
        ));

        pg.deliver(&pg.registered(&november)).await;
        pg.deliver(&ScheduledSalaryRejected {
            company_id: pg.world.company_id,
            launch_id: december.id(),
            code: "partner_not_employee".to_string(),
        })
        .await;
        let withdrawn = events(&pool, "EmployeeSalaryLaunchWithdrawn").await;
        assert_eq!(withdrawn.len(), 1);
        assert_eq!(withdrawn[0]["launch_id"], json!(november.id()));
        assert_eq!(withdrawn[0]["reason"], "removed");
        pg.deliver(&ScheduledSalaryCancelRefused {
            company_id: pg.world.company_id,
            launch_id: november.id(),
            code: "title_has_settlements".to_string(),
        })
        .await;
        assert_eq!(
            pg.statuses(&cassio).await,
            [
                ("2026-11".to_string(), SalaryLaunchStatus::Kept),
                ("2026-12".to_string(), SalaryLaunchStatus::Withdrawn),
            ]
        );

        purge_usecase(&pg)
            .handle(&boss, PurgeEmployeeRequest { id: cassio.id() })
            .await
            .unwrap();
        assert_eq!(pg.count("salary_launches").await, 0);
        assert_eq!(pg.count("employee_salaries").await, 0);
        // A late duplicate after the purge is acknowledged.
        pg.deliver(&ScheduledSalaryCanceled {
            company_id: pg.world.company_id,
            launch_id: november.id(),
        })
        .await;
    }

    /// M1, another pair of writers: remove racing ScheduledSalaryRegistered, both orders.
    #[sqlx::test(migrations = false)]
    async fn qa_remove_racing_registered_withdraws_in_both_orders(pool: PgPool) {
        // Order 1: remove holds the employee row; the answer waits.
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await;
        let december = pg.launch(&cassio, "2026-12").await;
        let mut tx = pool.begin().await.unwrap();
        let mut removed = cassio.clone();
        removed.remove();
        let actor = owner(pg.world.company_id);
        save_in(
            &mut tx,
            &removed,
            &[],
            &LedgerCommand::Remove,
            &actor,
            moment("2026-11-10"),
        )
        .await
        .unwrap();
        let subscriber = pg.subscriber(ScheduledSalaryRegistered::TYPE);
        let envelope = EventEnvelope::new(&Caller::system(None), &pg.registered(&december));
        let b = tokio::spawn(async move {
            subscriber
                .handle(&envelope)
                .await
                .map_err(|e| e.to_string())
        });
        pg.waiting_on_a_lock().await;
        assert!(!b.is_finished());
        tx.commit().await.unwrap();
        b.await.unwrap().unwrap();
        let stored = pg.launch(&cassio, "2026-12").await;
        assert_eq!(stored.status(), SalaryLaunchStatus::Withdrawing);
        assert_eq!(stored.version(), december.version() + 2);
        let withdrawn = events(&pool, "EmployeeSalaryLaunchWithdrawn").await;
        assert_eq!(withdrawn.len(), 1);
        assert_eq!(withdrawn[0]["reason"], "removed");
    }

    #[sqlx::test(migrations = false)]
    async fn qa_remove_racing_registered_when_the_answer_commits_first(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await;
        let december = pg.launch(&cassio, "2026-12").await;
        let mut tx = pool.begin().await.unwrap();
        assert!(
            answer_in(
                &mut tx,
                pg.world.company_id,
                &LedgerCommand::Registered {
                    launch_id: december.id(),
                    employee_payment_id: Uuid::now_v7(),
                    title_id: Uuid::now_v7(),
                },
                &shared_kernel::Actor::system(None, pg.world.company_id),
                moment("2026-11-10"),
                &InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "staff.ScheduledSalaryRegistered",
                },
            )
            .await
            .unwrap()
        );
        let usecase = remove_usecase(&pg, "2026-11-10");
        let company_id = pg.world.company_id;
        let cassio_id = cassio.id();
        let a = tokio::spawn(async move {
            usecase
                .handle(&owner(company_id), RemoveEmployeeRequest { id: cassio_id })
                .await
                .map(|response| response.withdrawn_months.len())
        });
        pg.waiting_on_a_lock().await;
        assert!(!a.is_finished());
        tx.commit().await.unwrap();
        assert_eq!(a.await.unwrap().unwrap(), 2);
        let stored = pg.launch(&cassio, "2026-12").await;
        assert_eq!(stored.status(), SalaryLaunchStatus::Withdrawing);
        assert_eq!(stored.version(), december.version() + 2);
        let withdrawn = events(&pool, "EmployeeSalaryLaunchWithdrawn").await;
        assert_eq!(withdrawn.len(), 1);
        assert_eq!(withdrawn[0]["launch_id"], json!(december.id()));
    }

    /// M1: the job and a terminate serialize on the employee row: a termination
    /// committed while the job waits is seen by the job (it launches nothing after the
    /// month that pays the termination).
    #[sqlx::test(migrations = false)]
    async fn qa_job_waiting_on_a_terminate_sees_the_termination(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await;
        let mut tx = pool.begin().await.unwrap();
        let mut terminated = cassio.clone();
        terminated
            .terminate(Some(date("2026-11-30")), None)
            .unwrap();
        let actor = owner(pg.world.company_id);
        save_in(
            &mut tx,
            &terminated,
            &[],
            &LedgerCommand::Reconcile {
                today: date("2026-11-30"),
                retry_rejected: false,
                paid: Default::default(),
                with_payment: Default::default(),
                raise: None,
            },
            &actor,
            moment("2026-11-30"),
        )
        .await
        .unwrap();
        let ledger = Arc::new(pg.ledger());
        let employees = pg.employees();
        let companies = pg.world.companies();
        let b = tokio::spawn(async move {
            LaunchSalariesUseCase::new(
                ledger,
                employees,
                Arc::new(FakeFinanceDirectory::default()),
                Arc::new(companies),
                Arc::new(FixedClock(at(date("2026-12-01"), "00:05"))),
            )
            .handle(&Caller::system(None), LaunchSalariesRequest)
            .await
            .map(|response| response.data.launched)
            .map_err(|e| e.to_string())
        });
        pg.waiting_on_a_lock().await;
        assert!(!b.is_finished());
        tx.commit().await.unwrap();

        assert_eq!(
            b.await.unwrap().unwrap(),
            0,
            "January is after the paying month"
        );
        assert_eq!(
            pg.statuses(&cassio).await,
            [requested("2026-11"), requested("2026-12")]
        );
    }

    /// L5 isolation: company B's answer naming company A's launch id writes nothing in
    /// either company.
    #[sqlx::test(migrations = false)]
    async fn qa_an_answer_from_another_company_with_a_real_launch_id_writes_nothing(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await;
        let other = Pg {
            pool: pool.clone(),
            world: World::new(),
        };
        let other_cassio = other.cassio().await;
        let november = pg.launch(&cassio, "2026-11").await;
        let other_november = other.launch(&other_cassio, "2026-11").await;

        other
            .deliver(&ScheduledSalaryRegistered {
                company_id: other.world.company_id,
                launch_id: november.id(),
                employee_payment_id: Uuid::now_v7(),
                title_id: Uuid::now_v7(),
            })
            .await;

        assert_eq!(pg.launch(&cassio, "2026-11").await, november);
        assert_eq!(other.launch(&other_cassio, "2026-11").await, other_november);
        assert!(
            actions(&pool, "staff.employee.salary_launch")
                .await
                .is_empty()
        );
    }

    /// N2: salarios_lancados.csv carries the due month and the reference month (U-2).
    #[sqlx::test(migrations = false)]
    async fn qa_the_export_has_both_months_of_each_launch(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await;
        let november = pg.launch(&cassio, "2026-11").await;
        let december = pg.launch(&cassio, "2026-12").await;

        let files = export_company(&pool, pg.world.company_id).await.unwrap();
        let file = files
            .iter()
            .find(|file| file.path() == "funcionarios/salarios_lancados.csv")
            .unwrap();
        let csv = String::from_utf8(file.bytes().to_vec()).unwrap();
        let lines: Vec<&str> = csv.trim_start_matches('\u{feff}').lines().collect();

        assert!(lines[0].starts_with("Id;Id do funcionário;Mês do vencimento;Mês de referência;"));
        assert_eq!(lines.len(), 3);
        assert!(lines[1].starts_with(&format!(
            "{};{};11/2026;10/2026;",
            november.id(),
            cassio.id()
        )));
        assert!(lines[1].contains("07/11/2026"));
        assert!(lines[2].starts_with(&format!(
            "{};{};12/2026;11/2026;",
            december.id(),
            cassio.id()
        )));
        let elsewhere = export_company(&pool, Uuid::now_v7()).await.unwrap();
        assert!(elsewhere.is_empty());
    }

    /// A PJ hired in November with day 10: December and January on the 10th; the job's
    /// month turn keeps the day even on a Sunday (10/01/2027 is a Sunday).
    #[sqlx::test(migrations = false)]
    async fn qa_a_pj_keeps_his_day_across_the_month_turn(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let pj = RegisterEmployeeUseCase::new(
            pg.employees(),
            Arc::new(pg.world.partners()),
            Arc::new(pg.world.memberships()),
            pg.ports("2026-11-04"),
        )
        .handle(
            &owner(pg.world.company_id),
            RegisterEmployeeRequest {
                partner_id: pg.world.cassio_partner,
                kind: Some("contractor".to_string()),
                user_id: None,
                job_title: Some("Manutenção".to_string()),
                admitted_on: Some(date("2026-11-01")),
                notes: None,
                salary: Some(400_000),
                pay_day: Some(10),
                salary_category_id: Some(pg.world.salary_category),
                previous_month_paid: None,
                expected_to_punch: None,
                cost_center_id: None,
            },
        )
        .await
        .unwrap()
        .data;
        run_job(&pg, at(date("2027-01-01"), "00:05")).await;

        assert_eq!(
            amounts(&pg, &pj).await,
            [
                ("2026-12".to_string(), 400_000, date("2026-12-10")),
                ("2027-01".to_string(), 400_000, date("2027-01-10")),
                ("2027-02".to_string(), 400_000, date("2027-02-10")),
            ]
        );
    }
}

// ---------------------------------------------------------------------------------------
// QA [Backend], delta 1 recheck on PostgreSQL (the job's selection SQL, late answers,
// partner purge).
// ---------------------------------------------------------------------------------------

mod qa_delta1 {
    use shared_kernel::events::ScheduledSalaryRejected;

    use super::*;

    async fn run_job(pg: &Pg, now: DateTime<Utc>) -> crate::LaunchRunCounts {
        LaunchSalariesUseCase::new(
            Arc::new(pg.ledger()),
            pg.employees(),
            Arc::new(FakeFinanceDirectory::default()),
            Arc::new(pg.world.companies()),
            Arc::new(FixedClock(now)),
        )
        .handle(&Caller::system(None), LaunchSalariesRequest)
        .await
        .unwrap()
        .data
    }

    async fn deliver_at<E: Event>(pg: &Pg, event: &E, occurred_at: DateTime<Utc>) {
        let mut envelope = EventEnvelope::new(&Caller::system(None), event);
        envelope.occurred_at = occurred_at;
        pg.subscriber(&envelope.event_type)
            .handle(&envelope)
            .await
            .unwrap();
    }

    fn rejected(pg: &Pg, launch: &SalaryLaunch, code: &str) -> ScheduledSalaryRejected {
        ScheduledSalaryRejected {
            company_id: pg.world.company_id,
            launch_id: launch.id(),
            code: code.to_string(),
        }
    }

    /// L-1: a removed employee (no longer in the salaried-employee query) still has his
    /// stuck requests re-sent by the job; finance's refusals then free the purge.
    #[sqlx::test(migrations = false)]
    async fn qa_d1_the_job_resends_a_removed_employees_stuck_requests_then_purge_works(
        pool: PgPool,
    ) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await;
        let boss = owner(pg.world.company_id);
        RemoveEmployeeUseCase::new(
            pg.employees(),
            pg.punches(),
            Arc::new(pg.world.partners()),
            Arc::new(pg.world.memberships()),
            pg.ports("2026-11-04"),
        )
        .handle(&boss, RemoveEmployeeRequest { id: cassio.id() })
        .await
        .unwrap();

        let run = run_job(&pg, moment("2026-11-06")).await;

        assert_eq!((run.employees, run.retried, run.launched), (1, 2, 0));
        assert_eq!(
            events(&pool, "EmployeeSalaryLaunchRequested").await.len(),
            4
        );
        assert!(
            events(&pool, "EmployeeSalaryLaunchWithdrawn")
                .await
                .is_empty()
        );
        for month in ["2026-11", "2026-12"] {
            let launch = pg.launch(&cassio, month).await;
            assert_eq!(launch.attempts(), 2);
            assert!(launch.withdrawal_requested_at().is_some());
            // Finance answers the re-sent request (after it, CR L1).
            deliver_at(
                &pg,
                &rejected(&pg, &launch, "not_found"),
                moment("2026-11-06") + chrono::Duration::minutes(1),
            )
            .await;
        }
        PurgeEmployeeUseCase::new(
            pg.employees(),
            pg.punches(),
            Arc::new(pg.world.partners()),
            Arc::new(pg.world.memberships()),
            Arc::new(pg.ledger()),
        )
        .handle(&boss, PurgeEmployeeRequest { id: cassio.id() })
        .await
        .unwrap();
        assert_eq!(pg.count("salary_launches").await, 0);
        // Nothing is left for the job.
        let after = run_job(&pg, moment("2026-11-08")).await;
        assert_eq!((after.companies, after.employees), (0, 0));
    }

    /// L-2: an employee terminated on 31/10 whose November (October's salary, the month
    /// that pays the termination month) was refused is asked again by the job after the
    /// month turn, though he is long out of the salaried-employee query.
    #[sqlx::test(migrations = false)]
    async fn qa_d1_a_refused_termination_month_salary_is_asked_again_in_january(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await;
        let november = pg.launch(&cassio, "2026-11").await;
        let december = pg.launch(&cassio, "2026-12").await;
        pg.deliver(&rejected(&pg, &november, "category_kind_mismatch"))
            .await;
        pg.deliver(&rejected(&pg, &december, "category_kind_mismatch"))
            .await;
        pg.terminate_usecase("2026-11-04")
            .handle(
                &owner(pg.world.company_id),
                TerminateEmployeeRequest {
                    id: cassio.id(),
                    terminated_on: Some(date("2026-10-31")),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            pg.statuses(&cassio).await,
            [
                ("2026-11".to_string(), SalaryLaunchStatus::Rejected),
                ("2026-12".to_string(), SalaryLaunchStatus::Withdrawn),
            ]
        );

        let run = run_job(&pg, moment("2027-01-10")).await;

        assert_eq!((run.retried, run.launched), (1, 0));
        let asked = pg.launch(&cassio, "2026-11").await;
        assert_eq!(asked.id(), november.id());
        assert_eq!(asked.status(), SalaryLaunchStatus::Requested);
        assert_eq!(asked.attempts(), 2);
        assert_eq!(asked.reference_month().label(), "2026-10");
        assert_eq!(
            pg.statuses(&cassio).await,
            [
                ("2026-11".to_string(), SalaryLaunchStatus::Requested),
                ("2026-12".to_string(), SalaryLaunchStatus::Withdrawn),
            ],
            "December is never relaunched after the termination"
        );
    }

    /// CR L1 through the real subscriber: a Rejected whose event occurred before the row
    /// was last asked is ignored; the answer to the current attempt applies.
    #[sqlx::test(migrations = false)]
    async fn qa_d1_a_late_rejected_is_ignored_and_the_current_answer_applies(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await; // asked 04/11 10:00
        let november = pg.launch(&cassio, "2026-11").await;
        run_job(&pg, moment("2026-11-05") + chrono::Duration::hours(1)).await; // re-sent

        deliver_at(
            &pg,
            &rejected(&pg, &november, "invalid"),
            moment("2026-11-04") + chrono::Duration::minutes(5),
        )
        .await;
        let after_late = pg.launch(&cassio, "2026-11").await;
        deliver_at(
            &pg,
            &rejected(&pg, &november, "not_found"),
            moment("2026-11-05") + chrono::Duration::hours(2),
        )
        .await;

        assert_eq!(after_late.status(), SalaryLaunchStatus::Requested);
        assert_eq!(after_late.rejection_code(), None);
        assert_eq!(after_late.attempts(), 2);
        let stored = pg.launch(&cassio, "2026-11").await;
        assert_eq!(stored.status(), SalaryLaunchStatus::Rejected);
        assert_eq!(stored.rejection_code(), Some("not_found"));
        assert_eq!(stored.version(), after_late.version() + 1);
    }

    /// CR L2 on PostgreSQL: PartnerPurged withdraws the live launches like a removal
    /// (a launched month → withdrawing with reason `removed`; a requested one waits for
    /// the answer), then drops the terms; the job launches nothing new afterwards.
    #[sqlx::test(migrations = false)]
    async fn qa_d1_a_partner_purge_withdraws_live_launches(pool: PgPool) {
        let pg = Pg::new(&pool).await;
        let cassio = pg.cassio().await;
        let november = pg.launch(&cassio, "2026-11").await;
        pg.deliver(&pg.registered(&november)).await;

        pg.deliver(&PartnerPurged {
            partner_id: pg.world.cassio_partner,
            company_id: pg.world.company_id,
        })
        .await;

        let nov = pg.launch(&cassio, "2026-11").await;
        let dec = pg.launch(&cassio, "2026-12").await;
        assert_eq!(nov.status(), SalaryLaunchStatus::Withdrawing);
        assert_eq!(dec.status(), SalaryLaunchStatus::Requested);
        assert!(dec.withdrawal_requested_at().is_some());
        let withdrawn = events(&pool, "EmployeeSalaryLaunchWithdrawn").await;
        assert_eq!(withdrawn.len(), 1);
        assert_eq!(withdrawn[0]["launch_id"], json!(november.id()));
        assert_eq!(withdrawn[0]["reason"], "removed");
        assert_eq!(pg.count("employee_salaries").await, 0);
        assert_eq!(
            run_job(&pg, at(date("2026-12-01"), "00:05")).await.launched,
            0
        );
    }
}

impl Pg {
    fn settlement(&self, day: &str, companies: FakeCompanyDirectory) -> LaunchOnSettlementUseCase {
        LaunchOnSettlementUseCase::new(
            Arc::new(self.ledger()),
            self.employees(),
            Arc::new(self.world.finance()),
            Arc::new(companies),
            Arc::new(FixedClock(moment(day))),
        )
    }

    async fn settled(
        &self,
        usecase: &LaunchOnSettlementUseCase,
        launch: &SalaryLaunch,
        entry: shared_kernel::events::InboxEntry,
    ) -> bool {
        usecase
            .handle(
                &shared_kernel::Actor::system(None, self.world.company_id),
                LaunchOnSettlementRequest {
                    launch_id: launch.id(),
                    inbox: entry,
                },
            )
            .await
            .unwrap()
            .data
    }
}

fn entry() -> shared_kernel::events::InboxEntry {
    shared_kernel::events::InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "staff.ScheduledSalarySettled",
    }
}

/// #74 S2, AC-37: November settled on 07/11 launches January's due month, once, whatever
/// the redeliveries and re-settlements; the request goes out through the outbox.
#[sqlx::test(migrations = false)]
async fn a_settlement_launches_the_month_within_the_cap_once(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    let november = pg.launch(&cassio, "2026-11").await;
    let usecase = pg.settlement("2026-11-07", pg.world.companies());
    let first_entry = entry();

    let first = pg.settled(&usecase, &november, first_entry).await;
    let redelivered = pg.settled(&usecase, &november, first_entry).await;
    let re_settled = pg.settled(&usecase, &november, entry()).await;

    assert_eq!((first, redelivered, re_settled), (true, false, false));
    assert_eq!(
        pg.statuses(&cassio).await,
        [
            ("2026-11".to_string(), SalaryLaunchStatus::Requested),
            ("2026-12".to_string(), SalaryLaunchStatus::Requested),
            ("2027-01".to_string(), SalaryLaunchStatus::Requested),
        ]
    );
    let january = pg.launch(&cassio, "2027-01").await;
    assert_eq!(january.due_on(), date("2027-01-07"));
    assert_eq!(january.version(), 1);
    let requests = events(&pool, "EmployeeSalaryLaunchRequested").await;
    assert_eq!(requests.len(), 3);
    let audits = actions(&pool, "staff.employee.salary_launch_settled").await;
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0]["after"]["settled_due_month"], "2026-11");
    assert_eq!(audits[0]["actor"]["kind"], "system");
}

/// The cap: December settled in November launches January only.
#[sqlx::test(migrations = false)]
async fn a_settlement_never_goes_past_the_current_month_plus_two(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    let december = pg.launch(&cassio, "2026-12").await;

    pg.settled(
        &pg.settlement("2026-11-10", pg.world.companies()),
        &december,
        entry(),
    )
    .await;

    assert_eq!(pg.statuses(&cassio).await.len(), 3);
    assert_eq!(pg.count("salary_launches").await, 3);
}

/// A removed company gets no scheduled work: no row, no event, and no inbox entry.
#[sqlx::test(migrations = false)]
async fn a_settlement_of_a_removed_company_writes_nothing(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    let november = pg.launch(&cassio, "2026-11").await;
    let requests = events(&pool, "EmployeeSalaryLaunchRequested").await.len();

    let applied = pg
        .settled(
            &pg.settlement("2026-11-07", FakeCompanyDirectory::default()),
            &november,
            entry(),
        )
        .await;

    assert!(!applied);
    assert_eq!(pg.count("salary_launches").await, 2);
    assert_eq!(
        events(&pool, "EmployeeSalaryLaunchRequested").await.len(),
        requests
    );
}

/// The subscriber decodes the event and acknowledges one of an unknown launch.
#[sqlx::test(migrations = false)]
async fn the_settled_event_of_an_unknown_launch_is_acknowledged(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.cassio().await;

    pg.deliver(&ScheduledSalarySettled {
        company_id: pg.world.company_id,
        launch_id: Uuid::now_v7(),
        employee_payment_id: Uuid::now_v7(),
        title_id: Uuid::now_v7(),
        settled_on: date("2026-11-07"),
    })
    .await;

    assert_eq!(pg.count("salary_launches").await, 2);
}

/// QA Security I-2: the consumer acts as `System` in the payload's company and does not
/// trust the envelope's actor. An envelope that claims a user, with another company in the
/// payload, finds no launch there and writes nothing; with the launch's company it still
/// runs as `System`.
#[sqlx::test(migrations = false)]
async fn the_settled_consumer_ignores_the_actor_of_the_envelope(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    let november = pg.launch(&cassio, "2026-11").await;
    let subscriber = subscribers_at(
        pool.clone(),
        Arc::new(pg.world.finance()),
        Arc::new(pg.world.companies()),
        Arc::new(FixedClock(moment("2026-11-07"))),
    )
    .into_iter()
    .find(|subscriber| subscriber.event_type() == "ScheduledSalarySettled")
    .unwrap();
    let claimed = |company_id: Uuid| {
        let mut envelope = EventEnvelope::new(
            &Caller::system(None),
            &ScheduledSalarySettled {
                company_id,
                launch_id: november.id(),
                employee_payment_id: Uuid::now_v7(),
                title_id: Uuid::now_v7(),
                settled_on: date("2026-11-07"),
            },
        );
        envelope.actor = shared_kernel::CallerKind::User(Uuid::now_v7());
        envelope
    };

    subscriber.handle(&claimed(Uuid::now_v7())).await.unwrap();
    assert_eq!(
        pg.count("salary_launches").await,
        2,
        "another company: nothing"
    );
    assert!(
        actions(&pool, "staff.employee.salary_launch_settled")
            .await
            .is_empty()
    );

    subscriber
        .handle(&claimed(pg.world.company_id))
        .await
        .unwrap();
    let audits = actions(&pool, "staff.employee.salary_launch_settled").await;
    assert_eq!(audits.len(), 1, "January is within the cap of 07/11");
    assert_eq!(audits[0]["actor"]["kind"], "system");
    assert_eq!(pg.count("salary_launches").await, 3);
}

/// R-L4: the daily job's ensure through PostgreSQL: `launched` (only rows from the current
/// month on), the settled month from finance, the new row, the run record.
#[sqlx::test(migrations = false)]
async fn the_job_ensures_the_months_after_a_settled_one_and_records_it(pool: PgPool) {
    use crate::application::ports::finance_directory::DirectorySalaryPayment;
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    let november = pg.launch(&cassio, "2026-11").await;
    let december = pg.launch(&cassio, "2026-12").await;
    pg.deliver(&pg.registered(&november)).await;
    pg.deliver(&pg.registered(&december)).await;
    let ledger = pg.ledger();
    let from_december = ledger
        .launched(
            pg.world.company_id,
            cassio.id(),
            crate::enterprise::value_objects::month::Month::parse("2026-12").unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        from_december
            .iter()
            .map(|launch| launch.due_month().label())
            .collect::<Vec<_>>(),
        ["2026-12"],
        "only launched rows from the month on"
    );
    let finance = pg.world.finance().payment(
        pg.world.company_id,
        november.id(),
        DirectorySalaryPayment {
            employee_payment_id: Uuid::now_v7(),
            payment_status: "registered".to_string(),
            title_id: Some(Uuid::now_v7()),
            title_status: Some("settled".to_string()),
            open_amount: Some(0),
            title_next_due_on: None,
            title_overdue: Some(false),
        },
    );
    let run = |finance: FakeFinanceDirectory, day: &str| {
        LaunchSalariesUseCase::new(
            Arc::new(pg.ledger()),
            pg.employees(),
            Arc::new(finance),
            Arc::new(pg.world.companies()),
            Arc::new(FixedClock(moment(day))),
        )
    };

    let first = run(finance.clone(), "2026-11-10")
        .handle(&Caller::system(None), LaunchSalariesRequest)
        .await
        .unwrap()
        .data;
    let again = run(finance, "2026-11-11")
        .handle(&Caller::system(None), LaunchSalariesRequest)
        .await
        .unwrap()
        .data;

    assert_eq!((first.ensured_on_settlement, first.launched), (1, 1));
    assert_eq!((again.ensured_on_settlement, again.launched), (0, 0));
    assert_eq!(
        pg.launch(&cassio, "2027-01").await.due_on(),
        date("2027-01-07")
    );
    let runs = actions(&pool, "staff.salary_launch_run").await;
    assert_eq!(runs[0]["after"]["ensured_on_settlement"], 1);
    assert_eq!(runs[1]["after"]["ensured_on_settlement"], 0);
}

/// #74 S1b through PostgreSQL: a launched month replaced by a manual Salário becomes
/// `withdrawn` once, with the audit reason, and the month is free again in the ledger.
#[sqlx::test(migrations = false)]
async fn a_manual_payment_replaces_a_launched_month_once(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    let november = pg.launch(&cassio, "2026-11").await;
    pg.deliver(&pg.registered(&november)).await;
    let launched = pg.launch(&cassio, "2026-11").await;

    pg.deliver(&ScheduledSalaryReplacedByManual {
        company_id: pg.world.company_id,
        launch_id: november.id(),
        employee_payment_id: launched.employee_payment_id().unwrap(),
        manual_payment_id: Uuid::now_v7(),
    })
    .await;

    let replaced = pg.launch(&cassio, "2026-11").await;
    assert_eq!(replaced.status(), SalaryLaunchStatus::Withdrawn);
    assert_eq!(replaced.cancel_reason(), Some("replaced_by_manual"));
    assert_eq!(replaced.version(), launched.version() + 1, "applied once");
    let audits = actions(&pool, "staff.employee.salary_launch_cancel").await;
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0]["after"]["reason"], "replaced_by_manual");
    assert_eq!(audits[0]["actor"]["kind"], "system");
}

/// Finance's `paid_by_hand` refusal withdraws a requested month; no request is repeated.
#[sqlx::test(migrations = false)]
async fn a_paid_by_hand_refusal_withdraws_the_requested_month(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    let november = pg.launch(&cassio, "2026-11").await;

    pg.deliver(&ScheduledSalaryRejected {
        company_id: pg.world.company_id,
        launch_id: november.id(),
        code: "paid_by_hand".to_string(),
    })
    .await;

    let withdrawn = pg.launch(&cassio, "2026-11").await;
    assert_eq!(withdrawn.status(), SalaryLaunchStatus::Withdrawn);
    assert_eq!(withdrawn.cancel_reason(), Some("replaced_by_manual"));
}

mod qa_s1b;

const STOPS_DOWN: &str =
    include_str!("../../../../migrations/20270123110000_add_salary_stops.down.sql");

async fn run_stops_down(pool: &PgPool) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(STOPS_DOWN).execute(&mut *tx).await?;
    tx.commit().await
}

/// The down of the stops refuses while one exists, and passes when nothing would be lost.
#[sqlx::test(migrations = false)]
async fn the_stops_down_refuses_with_a_stop(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    sqlx::query(
        "INSERT INTO staff.salary_stops (employee_id, company_id, first_month, reason)
         VALUES ($1, $2, '2026-11-01', 'Afastado')",
    )
    .bind(cassio.id())
    .bind(pg.world.company_id)
    .execute(&pool)
    .await
    .unwrap();

    let refused = run_stops_down(&pool).await.unwrap_err();
    sqlx::query("DELETE FROM staff.salary_stops")
        .execute(&pool)
        .await
        .unwrap();

    assert!(refused.to_string().contains("salary_stops has rows"));
    run_stops_down(&pool).await.unwrap();
}

const RAISE_DOWN: &str =
    include_str!("../../../../migrations/20261114140000_add_salary_raise.down.sql");

async fn run_down(pool: &PgPool) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(RAISE_DOWN).execute(&mut *tx).await?;
    tx.commit().await
}

/// Database Architect (a): right after up, the history is empty and no change is pending.
#[sqlx::test(migrations = false)]
async fn the_raise_migration_adds_nothing_to_existing_data(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.cassio().await;

    let history: i64 = sqlx::query_scalar("SELECT count(*) FROM staff.employee_salary_history")
        .fetch_one(&pool)
        .await
        .unwrap();
    let pending: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM staff.salary_launches WHERE pending_amount IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!((history, pending), (0, 0));
}

/// (b) the down refuses while a history row exists.
#[sqlx::test(migrations = false)]
async fn the_raise_down_refuses_with_a_history_row(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    sqlx::query(
        "INSERT INTO staff.employee_salary_history
           (employee_id, company_id, until_reference_month, amount, created_at)
         VALUES ($1, $2, '2026-11-01', 100, now())",
    )
    .bind(cassio.id())
    .bind(pg.world.company_id)
    .execute(&pool)
    .await
    .unwrap();

    let error = run_down(&pool).await.unwrap_err().to_string();

    assert!(
        error.contains("employee_salary_history has rows"),
        "{error}"
    );
}

/// (c) the down refuses while a change is pending.
#[sqlx::test(migrations = false)]
async fn the_raise_down_refuses_with_a_pending_change(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.cassio().await;
    sqlx::query(
        "UPDATE staff.salary_launches SET pending_amount = 300000, amount_change_id = $1
         WHERE id = (SELECT id FROM staff.salary_launches LIMIT 1)",
    )
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();

    let error = run_down(&pool).await.unwrap_err().to_string();

    assert!(error.contains("pending amount changes"), "{error}");
}

/// (d) the down passes on an empty schema and leaves the old shape, then up again works.
#[sqlx::test(migrations = false)]
async fn the_raise_down_passes_when_nothing_would_be_lost(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.cassio().await;

    run_down(&pool).await.unwrap();

    let table: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('staff.employee_salary_history')::text")
            .fetch_one(&pool)
            .await
            .unwrap();
    let column: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns
         WHERE table_schema = 'staff' AND table_name = 'salary_launches'
           AND column_name IN ('pending_amount', 'amount_change_id')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((table, column), (None, 0));
}

/// The constraints of the up: the pair, the amount, and the composite key that keeps a
/// history row inside its employee's company.
#[sqlx::test(migrations = false)]
async fn the_raise_tables_refuse_inconsistent_rows(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    let lonely_amount = sqlx::query(
        "UPDATE staff.salary_launches SET pending_amount = 300000 WHERE employee_id = $1",
    )
    .bind(cassio.id())
    .execute(&pool)
    .await;
    let zero = sqlx::query(
        "UPDATE staff.salary_launches SET pending_amount = 0, amount_change_id = $2
         WHERE employee_id = $1",
    )
    .bind(cassio.id())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await;
    let other_company = sqlx::query(
        "INSERT INTO staff.employee_salary_history
           (employee_id, company_id, until_reference_month, amount, created_at)
         VALUES ($1, $2, '2026-11-01', 100, now())",
    )
    .bind(cassio.id())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await;
    let not_a_month = sqlx::query(
        "INSERT INTO staff.employee_salary_history
           (employee_id, company_id, until_reference_month, amount, created_at)
         VALUES ($1, $2, '2026-11-15', 100, now())",
    )
    .bind(cassio.id())
    .bind(pg.world.company_id)
    .execute(&pool)
    .await;

    assert!(lonely_amount.is_err());
    assert!(zero.is_err());
    assert!(
        other_company.is_err(),
        "the history cannot name another company's employee"
    );
    assert!(not_a_month.is_err());
}

/// The raise through PostgreSQL: the history is stored under the employee lock, the launched
/// months get their pending change and event, and a second raise replaces the first.
#[sqlx::test(migrations = false)]
async fn a_raise_stores_the_history_and_asks_finance_for_each_launched_month(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let cassio = pg.cassio().await;
    pg.deliver(&pg.registered(&pg.launch(&cassio, "2026-11").await))
        .await;
    pg.deliver(&pg.registered(&pg.launch(&cassio, "2026-12").await))
        .await;
    let current = pg
        .employees()
        .find_by_id(pg.world.company_id, cassio.id())
        .await
        .unwrap()
        .unwrap();
    let mut raised = current.clone();
    raised.set_salary(Some(
        current.salary().copied().unwrap().with_amount(270_000),
    ));

    let effects = pg
        .ledger()
        .save(
            &raised,
            &[],
            &LedgerCommand::Reconcile {
                today: date("2026-11-08"),
                retry_rejected: true,
                paid: Default::default(),
                with_payment: Default::default(),
                raise: Some(crate::enterprise::services::salary_ledger::SalaryRaise {
                    start: crate::enterprise::value_objects::month::Month::parse("2026-11")
                        .unwrap(),
                    previous_amount: 250_000,
                }),
            },
            &shared_kernel::Actor::system(None, pg.world.company_id),
            moment("2026-11-08"),
        )
        .await
        .unwrap();

    assert_eq!(
        effects.amount_changed_months.len(),
        1,
        "only December's reference is November"
    );
    let mut conn = pool.acquire().await.unwrap();
    let history = super::load_history(&mut conn, pg.world.company_id, cassio.id())
        .await
        .unwrap();
    drop(conn);
    assert_eq!(history.rows().len(), 1);
    assert_eq!(history.rows()[0].1, 250_000);
    let december = pg.launch(&cassio, "2026-12").await;
    assert_eq!(december.pending_amount(), Some(270_000));
    assert_eq!(
        events(&pool, "EmployeeSalaryLaunchAmountChanged")
            .await
            .len(),
        1
    );
    let audits = actions(&pool, "staff.employee.salary_raise").await;
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0]["read_permission"], "employee_payment:read");
    assert!(
        audits[0]["personal_fields"]
            .to_string()
            .contains("/history")
    );

    pg.deliver(&shared_kernel::events::ScheduledSalaryAmountChanged {
        company_id: pg.world.company_id,
        launch_id: december.id(),
        change_id: december.amount_change_id().unwrap(),
        amount: 270_000,
    })
    .await;
    let applied = pg.launch(&cassio, "2026-12").await;
    assert_eq!(
        (applied.amount(), applied.pending_amount()),
        (270_000, None)
    );
}
