use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use shared_kernel::events::{
    ActionPerformed, CompanyPurged, Event, EventEnvelope, EventSubscriber, PartnerPurged,
    ScheduledSalaryCanceled, ScheduledSalaryRegistered,
};
use shared_kernel::{Caller, UseCaseError};
use sqlx::PgPool;

use super::*;
use crate::application::ports::fakes::clock::FixedClock;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::usecases::employee::SalaryPorts;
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
use crate::application::usecases::salary::run::{LaunchSalariesRequest, LaunchSalariesUseCase};
use crate::enterprise::entities::salary_launch::SalaryLaunchStatus;
use crate::infra::database::employee_repository::PgEmployeeRepository;
use crate::infra::database::testing::{action, actions, events, migrate};
use crate::infra::database::time_punch_repository::PgTimePunchRepository;
use crate::infra::events::subscribers;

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

    /// Carlos, Registrado since 2024, R$ 2.500,00 set on 04/11/2026: November and
    /// December requested.
    async fn carlos(&self) -> Employee {
        RegisterEmployeeUseCase::new(
            self.employees(),
            Arc::new(self.world.partners()),
            Arc::new(self.world.memberships()),
            self.ports("2026-11-04"),
        )
        .handle(
            &owner(self.world.company_id),
            RegisterEmployeeRequest {
                partner_id: self.world.carlos_partner,
                kind: Some("registered".to_string()),
                user_id: None,
                job_title: Some("Operador".to_string()),
                admitted_on: Some(date("2024-03-01")),
                notes: None,
                salary: Some(250_000),
                pay_day: None,
                salary_category_id: Some(self.world.salary_category),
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
        subscribers(self.pool.clone())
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

    let carlos = pg.carlos().await;

    let stored = pg
        .employees()
        .find_by_id(pg.world.company_id, carlos.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.salary(), carlos.salary());
    assert_eq!(
        pg.statuses(&carlos).await,
        [
            ("2026-11".to_string(), SalaryLaunchStatus::Requested),
            ("2026-12".to_string(), SalaryLaunchStatus::Requested),
        ]
    );
    let november = pg.launch(&carlos, "2026-11").await;
    assert_eq!(november.due_on(), date("2026-11-07"));
    assert_eq!(november.reference_month().label(), "2026-10");
    assert_eq!(november.version(), 1);
    let requests = events(&pool, "EmployeeSalaryLaunchRequested").await;
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0]["launch_id"], json!(november.id()));
    assert_eq!(requests[0]["reference_month"], "2026-10-01");
    assert_eq!(requests[0]["due_on"], "2026-11-07");
    assert_eq!(requests[0]["partner_id"], json!(pg.world.carlos_partner));
    let set = actions(&pool, "staff.employee.salary_set").await;
    assert_eq!(set.len(), 1);
    assert_eq!(set[0]["read_permission"], "employee_payment:read");
    assert_eq!(set[0]["after"]["amount"], 250_000);
    let register = actions(&pool, "staff.employee.register").await;
    assert!(register[0]["after"].get("salary").is_none());
}

#[sqlx::test(migrations = false)]
async fn finance_answers_are_applied_once_and_bump_the_version(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let carlos = pg.carlos().await;
    let november = pg.launch(&carlos, "2026-11").await;

    pg.deliver(&pg.registered(&november)).await;

    let launched = pg.launch(&carlos, "2026-11").await;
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
    let carlos = pg.carlos().await;
    let november = pg.launch(&carlos, "2026-11").await;

    pg.deliver(&ScheduledSalaryRegistered {
        company_id: Uuid::now_v7(),
        ..pg.registered(&november)
    })
    .await;

    assert_eq!(pg.launch(&carlos, "2026-11").await, november);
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
    let carlos = pg.carlos().await;
    let december = pg.launch(&carlos, "2026-12").await;

    // A: terminate holds the employee row.
    let mut tx_a = pool.begin().await.unwrap();
    let mut terminated = carlos.clone();
    terminated
        .terminate(Some(date("2026-10-31")), None)
        .unwrap();
    let actor = owner(pg.world.company_id);
    let terminate_action =
        ActionPerformed::new(&actor, "staff.employee.terminate", "employee", carlos.id());
    let effects = save_in(
        &mut tx_a,
        &terminated,
        &[terminate_action],
        &LedgerCommand::Reconcile {
            today: date("2026-11-10"),
            retry_rejected: false,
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

    let stored = pg.launch(&carlos, "2026-12").await;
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
    let carlos = pg.carlos().await;
    let december = pg.launch(&carlos, "2026-12").await;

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
    let carlos_id = carlos.id();
    let a = tokio::spawn(async move {
        usecase
            .handle(
                &owner(company_id),
                TerminateEmployeeRequest {
                    id: carlos_id,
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

    let stored = pg.launch(&carlos, "2026-12").await;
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
    let carlos = pg.carlos().await;
    for month in ["2026-11", "2026-12"] {
        let launch = pg.launch(&carlos, month).await;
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
        .handle(&boss, PurgeEmployeeRequest { id: carlos.id() })
        .await;
    RemoveEmployeeUseCase::new(
        pg.employees(),
        pg.punches(),
        Arc::new(pg.world.partners()),
        Arc::new(pg.world.memberships()),
        pg.ports("2026-11-10"),
    )
    .handle(&boss, RemoveEmployeeRequest { id: carlos.id() })
    .await
    .unwrap();
    let withdrawn = events(&pool, "EmployeeSalaryLaunchWithdrawn").await;
    assert_eq!(withdrawn.len(), 2);
    assert!(withdrawn.iter().all(|event| event["reason"] == "removed"));
    for month in ["2026-11", "2026-12"] {
        let launch = pg.launch(&carlos, month).await;
        pg.deliver(&ScheduledSalaryCanceled {
            company_id: pg.world.company_id,
            launch_id: launch.id(),
        })
        .await;
    }
    assert_eq!(
        pg.statuses(&carlos).await,
        [
            ("2026-11".to_string(), SalaryLaunchStatus::Withdrawn),
            ("2026-12".to_string(), SalaryLaunchStatus::Withdrawn),
        ]
    );
    purge
        .handle(&boss, PurgeEmployeeRequest { id: carlos.id() })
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
    let carlos = pg.carlos().await;

    let result = pg.employees().purge(&carlos, &action(carlos.id())).await;

    assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    assert_eq!(pg.count("salary_launches").await, 2);
}

#[sqlx::test(migrations = false)]
async fn the_job_launches_the_new_month_once_and_records_its_run(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let carlos = pg.carlos().await;
    let run = |day: &str| {
        LaunchSalariesUseCase::new(Arc::new(pg.ledger()), Arc::new(FixedClock(moment(day))))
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
        pg.launch(&carlos, "2027-01").await.due_on(),
        date("2027-01-07")
    );
    let runs = actions(&pool, "staff.salary_launch_run").await;
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0]["after"]["launched"], 1);
}

#[sqlx::test(migrations = false)]
async fn the_job_asks_again_a_request_stuck_for_a_day(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let carlos = pg.carlos().await;
    let november = pg.launch(&carlos, "2026-11").await;

    LaunchSalariesUseCase::new(
        Arc::new(pg.ledger()),
        Arc::new(FixedClock(
            moment("2026-11-05") + chrono::Duration::hours(1),
        )),
    )
    .handle(&Caller::system(None), LaunchSalariesRequest)
    .await
    .unwrap();

    let after = pg.launch(&carlos, "2026-11").await;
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
    let carlos = pg.carlos().await;

    pg.deliver(&PartnerPurged {
        partner_id: pg.world.carlos_partner,
        company_id: pg.world.company_id,
    })
    .await;

    assert_eq!(pg.count("employee_salaries").await, 0);
    assert_eq!(pg.count("salary_launches").await, 2);
    let stored = pg
        .employees()
        .find_by_id(pg.world.company_id, carlos.id())
        .await
        .unwrap()
        .unwrap();
    assert!(stored.salary().is_none());
}

#[sqlx::test(migrations = false)]
async fn a_company_purge_deletes_the_terms_and_the_ledger(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.carlos().await;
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
    other.carlos().await;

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
