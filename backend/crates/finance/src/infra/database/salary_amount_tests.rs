//! ADR 0015 C1-S3 against PostgreSQL: the amount change of a launched month, its version race
//! with a settlement, and the query `staff` reads for the months paid at the old amount.

use std::time::Duration;

use chrono::NaiveDate;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, Caller, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::queries::find_salary_payments_since;
use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::SalaryPayment;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::employee_payment::cancel::{
    CancelEmployeePaymentRequest, CancelEmployeePaymentUseCase,
};
use crate::application::usecases::employee_payment::list::{
    ListEmployeePaymentsRequest, ListEmployeePaymentsResponse, ListEmployeePaymentsUseCase,
};
use crate::application::usecases::employee_payment::register::{
    RegisterEmployeePaymentRequest, RegisterEmployeePaymentUseCase,
};
use crate::application::usecases::employee_payment::repeating_lines::{
    RepeatingLineRequest, SetRepeatingLinesRequest, SetRepeatingLinesUseCase,
};
use crate::application::usecases::employee_payment::scheduled_salary::{
    ChangeScheduledSalaryAmountOutcome, ChangeScheduledSalaryAmountRequest,
    ChangeScheduledSalaryAmountUseCase, RegisterScheduledSalaryOutcome,
    RegisterScheduledSalaryRequest, RegisterScheduledSalaryUseCase,
};
use crate::application::usecases::employee_payment::set_salary_lines::{
    SalaryLineRequest, SetSalaryLinesRequest, SetSalaryLinesUseCase,
};
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::salary_line::{SalaryLine, SalaryLineKind};

const WAIT: Duration = Duration::from_secs(30);

#[derive(Clone)]
struct Pg {
    pool: PgPool,
    company_id: Uuid,
    employee: Uuid,
    repositories: Repositories,
    ports: Ports,
    system: Actor,
    owner: Actor,
    clerk: Actor,
    salaries: Uuid,
    account: Uuid,
}

struct Launched {
    launch_id: Uuid,
    title_id: Uuid,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        Self::in_company(pool, None).await
    }

    /// A new company on the same database; with `employee`, that partner id is also this
    /// company's employee, so two companies share the employee's shape.
    async fn in_company(pool: &PgPool, employee: Option<Uuid>) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        let employee = match employee {
            Some(id) => {
                kit.partners.set(kit.company_id, id, "José");
                kit.partners.set_types(
                    kit.company_id,
                    id,
                    &[shared_kernel::value_objects::PartnerType::Employee],
                );
                id
            }
            None => kit.employee("José"),
        };
        let repositories = pg_repositories(pool);
        let defaults = Category::defaults(kit.company_id).unwrap();
        let system = Caller::system(None);
        repositories
            .categories
            .ensure_defaults(
                kit.company_id,
                &defaults,
                &ActionPerformed::new(&system, "finance.test", "company", kit.company_id),
            )
            .await
            .unwrap();
        let salaries = defaults
            .iter()
            .find(|category| category.name() == "Salários")
            .unwrap()
            .id();
        let account = Account::new(
            kit.company_id,
            "Caixa",
            AccountKind::Cash,
            None,
            0,
            date("2026-01-01"),
        )
        .unwrap();
        let mut changes = Changes::audited(ActionPerformed::new(
            &system,
            "finance.test",
            "account",
            account.id(),
        ));
        changes.accounts.push(Stored::New(account.clone()));
        assert!(repositories.unit_of_work.commit(changes).await.unwrap());
        Self {
            pool: pool.clone(),
            company_id: kit.company_id,
            employee,
            repositories,
            ports: kit.ports.clone(),
            system: kit.system(),
            owner: kit.owner(),
            clerk: kit.member(&["employee_payment:create", "employee_payment:read"]),
            salaries,
            account: account.id(),
        }
    }

    async fn launched(&self, month: &str) -> Launched {
        let launch_id = Uuid::now_v7();
        let outcome =
            RegisterScheduledSalaryUseCase::new(self.repositories.clone(), self.ports.clone())
                .handle(
                    &self.system,
                    RegisterScheduledSalaryRequest {
                        launch_id,
                        partner_id: self.employee,
                        reference_month: date(month),
                        amount: 250_000,
                        due_on: date("2026-11-07"),
                        category_id: self.salaries,
                        inbox: InboxEntry {
                            event_id: Uuid::now_v7(),
                            subscriber: "finance.EmployeeSalaryLaunchRequested",
                        },
                    },
                )
                .await
                .unwrap();
        let RegisterScheduledSalaryOutcome::Registered { title_id, .. } = outcome else {
            panic!("{outcome:?}");
        };
        Launched {
            launch_id,
            title_id,
        }
    }

    async fn change(
        &self,
        launch_id: Uuid,
        amount: i64,
    ) -> Result<ChangeScheduledSalaryAmountOutcome, UseCaseError> {
        ChangeScheduledSalaryAmountUseCase::new(self.repositories.clone())
            .handle(
                &self.system,
                ChangeScheduledSalaryAmountRequest {
                    launch_id,
                    change_id: Uuid::now_v7(),
                    amount,
                    inbox: InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "finance.EmployeeSalaryLaunchAmountChanged",
                    },
                },
            )
            .await
    }

    async fn settle(
        &self,
        title_id: Uuid,
        version: Option<i64>,
        amount: i64,
    ) -> Result<(), UseCaseError> {
        RegisterSettlementUseCase::new(self.repositories.clone(), self.ports.clone())
            .handle(
                &self.owner,
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id,
                    version,
                    installment_number: 1,
                    account_id: self.account,
                    amount,
                    interest: 0,
                    discount: 0,
                    settled_on: date("2026-11-05"),
                },
            )
            .await
            .map(|_| ())
    }

    async fn amounts(&self, launch_id: Uuid) -> (i64, i64) {
        sqlx::query_as(
            "SELECT p.amount, (SELECT sum(i.amount)::bigint FROM finance.installments i
                               JOIN finance.titles t ON t.id = i.title_id
                               WHERE t.origin = 'employee_payment' AND t.origin_id = p.id)
             FROM finance.employee_payments p WHERE p.company_id = $1 AND p.origin_id = $2",
        )
        .bind(self.company_id)
        .bind(launch_id)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn title_version(&self, title_id: Uuid) -> i64 {
        sqlx::query_scalar("SELECT version FROM finance.titles WHERE id = $1")
            .bind(title_id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn the_change_writes_the_payment_the_installment_and_the_answer_together(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let launch = pg.launched("2026-11-01").await;

    let outcome = pg.change(launch.launch_id, 380_000).await.unwrap();

    assert_eq!(outcome, ChangeScheduledSalaryAmountOutcome::Changed);
    assert_eq!(pg.amounts(launch.launch_id).await, (380_000, 380_000));
    let xmins: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT xmin::text FROM (
            SELECT xmin FROM finance.employee_payments WHERE origin_id = $1
            UNION ALL SELECT xmin FROM finance.titles WHERE id = $2
            UNION ALL SELECT xmin FROM finance.installments WHERE title_id = $2
            UNION ALL SELECT xmin FROM outbox.events WHERE event_type = 'ScheduledSalaryAmountChanged'
         ) rows",
    )
    .bind(launch.launch_id)
    .bind(launch.title_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(xmins.len(), 1, "{xmins:?}");
    let audit: serde_json::Value = sqlx::query_scalar(
        "SELECT payload FROM outbox.events WHERE event_type = 'ActionPerformed'
           AND payload->'payload'->>'action' = 'finance.employee_payment.salary_amount_change'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        audit["payload"]["personal_fields"],
        serde_json::json!(["/amount"])
    );
}

/// The settlement commits while the amount change waits on the payable's row: the change hits
/// the version check and fails, and its redelivery sees the settlement.
#[sqlx::test(migrations = false)]
async fn a_settlement_that_commits_first_turns_the_change_into_a_conflict_then_a_refusal(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let launch = pg.launched("2026-11-01").await;
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.titles WHERE id = $1 FOR UPDATE")
        .bind(launch.title_id)
        .execute(&mut *held)
        .await
        .unwrap();
    let racer = pg.clone();
    let launch_id = launch.launch_id;
    let change = tokio::spawn(async move { racer.change(launch_id, 380_000).await });
    tokio::time::timeout(WAIT, async {
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if waiting > 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the amount change never waited on the payable");
    sqlx::query("UPDATE finance.titles SET version = version + 1 WHERE id = $1")
        .bind(launch.title_id)
        .execute(&mut *held)
        .await
        .unwrap();
    held.commit().await.unwrap();

    let first = tokio::time::timeout(WAIT, change).await.unwrap().unwrap();
    assert!(
        matches!(
            first,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ),
        "{first:?}"
    );
    assert_eq!(pg.amounts(launch.launch_id).await, (250_000, 250_000));

    pg.settle(launch.title_id, None, 1_000).await.unwrap();
    assert_eq!(
        pg.change(launch.launch_id, 380_000).await.unwrap(),
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "title_has_settlements".to_string()
        }
    );
    assert_eq!(pg.amounts(launch.launch_id).await, (250_000, 250_000));
}

/// The amount change commits first: a settlement that read the old version gets a conflict.
#[sqlx::test(migrations = false)]
async fn a_change_that_commits_first_makes_a_stale_settlement_a_conflict(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let launch = pg.launched("2026-11-01").await;
    let read_version = pg.title_version(launch.title_id).await;

    pg.change(launch.launch_id, 380_000).await.unwrap();
    let stale = pg
        .settle(launch.title_id, Some(read_version), 250_000)
        .await;

    assert!(stale.is_err(), "{stale:?}");
    assert_eq!(pg.amounts(launch.launch_id).await, (380_000, 380_000));
    let settlements: i64 =
        sqlx::query_scalar("SELECT count(*) FROM finance.settlements WHERE title_id = $1")
            .bind(launch.title_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(settlements, 0);
}

#[sqlx::test(migrations = false)]
async fn the_salary_payments_since_a_month_are_the_registered_salaries_of_the_employee(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let settled = pg.launched("2026-10-01").await;
    pg.settle(settled.title_id, None, 1_000).await.unwrap();
    pg.launched("2026-11-01").await;
    pg.launched("2026-08-01").await;
    let register = |kind: &str, month: &str| RegisterEmployeePaymentRequest {
        retry: None,
        employee_id: pg.employee,
        kind: Some(kind.to_string()),
        reference_month: Some(month.to_string()),
        amount: 200_000,
        days: None,
        category_id: pg.salaries,
        notes: None,
        due_on: Some(date("2026-11-05")),
        paid_from: None,
    };
    let usecase = RegisterEmployeePaymentUseCase::new(pg.repositories.clone(), pg.ports.clone());
    usecase
        .handle(&pg.clerk, register("salary", "2026-12"))
        .await
        .unwrap();
    usecase
        .handle(&pg.clerk, register("advance", "2026-12"))
        .await
        .unwrap();
    let canceled = usecase
        .handle(&pg.clerk, register("salary", "2027-01"))
        .await
        .unwrap()
        .data;
    sqlx::query("UPDATE finance.employee_payments SET status = 'canceled' WHERE id = $1")
        .bind(canceled.id())
        .execute(&pool)
        .await
        .unwrap();
    let month = |text: &str| -> NaiveDate { date(text) };

    let found = find_salary_payments_since(&pool, pg.company_id, pg.employee, month("2026-09-01"))
        .await
        .unwrap();

    assert_eq!(
        found,
        vec![
            SalaryPayment {
                reference_month: month("2026-10-01"),
                origin: "scheduled_salary".to_string(),
                amount: 250_000,
                has_settlement: true,
            },
            SalaryPayment {
                reference_month: month("2026-11-01"),
                origin: "scheduled_salary".to_string(),
                amount: 250_000,
                has_settlement: false,
            },
            SalaryPayment {
                reference_month: month("2026-12-01"),
                origin: "manual".to_string(),
                amount: 200_000,
                has_settlement: false,
            },
        ]
    );
    assert!(
        find_salary_payments_since(&pool, Uuid::now_v7(), pg.employee, month("2026-01-01"))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        find_salary_payments_since(&pool, pg.company_id, Uuid::now_v7(), month("2026-01-01"))
            .await
            .unwrap()
            .is_empty()
    );
}

/// CR L1: company B with the same employee and its own launch of the same month. B's event
/// naming A's launch finds nothing, A's payment and payable keep their amount, and the query
/// from B never returns A's months.
#[sqlx::test(migrations = false)]
async fn another_company_never_changes_or_reads_this_company_s_launch(pool: PgPool) {
    let a = Pg::new(&pool).await;
    let b = Pg::in_company(&pool, Some(a.employee)).await;
    let a_launch = a.launched("2026-11-01").await;
    let b_launch = b.launched("2026-11-01").await;
    a.settle(a.launched("2026-10-01").await.title_id, None, 1_000)
        .await
        .unwrap();

    let outcome = b.change(a_launch.launch_id, 380_000).await.unwrap();

    assert_eq!(
        outcome,
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "not_found".to_string()
        }
    );
    assert_eq!(a.amounts(a_launch.launch_id).await, (250_000, 250_000));
    assert_eq!(b.amounts(b_launch.launch_id).await, (250_000, 250_000));
    let changed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events WHERE event_type = 'ScheduledSalaryAmountChanged'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(changed, 0);

    let from_b = find_salary_payments_since(&pool, b.company_id, a.employee, date("2026-01-01"))
        .await
        .unwrap();
    assert_eq!(
        from_b,
        vec![SalaryPayment {
            reference_month: date("2026-11-01"),
            origin: "scheduled_salary".to_string(),
            amount: 250_000,
            has_settlement: false,
        }]
    );
    sqlx::query("UPDATE finance.employee_payments SET status = 'canceled' WHERE company_id = $1")
        .bind(b.company_id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        find_salary_payments_since(&pool, b.company_id, a.employee, date("2026-01-01"))
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        find_salary_payments_since(&pool, a.company_id, a.employee, date("2026-01-01"))
            .await
            .unwrap()
            .len(),
        2
    );
}

/// QA Security I-1: the launch lookup names its origin. Payroll reads a `payroll_adjustment`
/// origin that also carries an origin id; finance does not store one yet, so this test drops the
/// origin CHECK in its own database and turns a launched payment into that origin. Without the
/// `origin = 'scheduled_salary'` filter the lookup returns the row and fails to restore it.
#[sqlx::test(migrations = false)]
async fn another_origin_with_the_launch_id_is_never_found_or_changed(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let launch = pg.launched("2026-11-01").await;
    sqlx::query(
        "ALTER TABLE finance.employee_payments
         DROP CONSTRAINT employee_payments_origin_kind_check",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE finance.employee_payments SET origin = 'payroll_adjustment'
         WHERE company_id = $1 AND origin_id = $2",
    )
    .bind(pg.company_id)
    .bind(launch.launch_id)
    .execute(&pool)
    .await
    .unwrap();

    let found = pg
        .repositories
        .employee_payments
        .find_scheduled_salary_payments(pg.company_id, &[launch.launch_id])
        .await
        .unwrap();
    let outcome = pg.change(launch.launch_id, 380_000).await.unwrap();

    assert!(found.is_empty());
    assert_eq!(
        outcome,
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "not_found".to_string()
        }
    );
    assert_eq!(pg.amounts(launch.launch_id).await, (250_000, 250_000));
    let changed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events WHERE event_type = 'ScheduledSalaryAmountChanged'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(changed, 0);
}

/// FOL F1: the columns of the deduction, the month's guard with its advances, and the gross that
/// `staff` compares with the salary.
#[sqlx::test(migrations = false)]
async fn an_advance_comes_off_the_salary_and_staff_still_reads_the_gross(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let advance = || RegisterEmployeePaymentRequest {
        retry: None,
        employee_id: pg.employee,
        kind: Some("advance".to_string()),
        reference_month: Some("2026-11".to_string()),
        amount: 50_000,
        days: None,
        category_id: pg.salaries,
        notes: None,
        due_on: Some(date("2026-11-20")),
        paid_from: None,
    };
    let usecase = RegisterEmployeePaymentUseCase::new(pg.repositories.clone(), pg.ports.clone());
    usecase.handle(&pg.clerk, advance()).await.unwrap();
    let launch = pg.launched("2026-11-01").await;
    let second = usecase.handle(&pg.clerk, advance()).await.unwrap().data;

    assert_eq!(pg.amounts(launch.launch_id).await, (150_000, 150_000));
    let stored = pg
        .repositories
        .employee_payments
        .find(pg.company_id, second.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.deduction(), second.deduction());
    let salary_id = second.deduction().unwrap().salary_id;
    let found = find_salary_payments_since(&pool, pg.company_id, pg.employee, date("2026-11-01"))
        .await
        .unwrap();
    assert_eq!(found[0].amount, 250_000);
    let undeducted = pg
        .repositories
        .employee_payments
        .undeducted_advances(pg.company_id, &[salary_id])
        .await
        .unwrap();
    assert!(undeducted.is_empty());

    let lines = vec![
        SalaryLine::new("INSS", SalaryLineKind::Deduct, 25_000, Some("guia")).unwrap(),
        SalaryLine::new("Hora extra", SalaryLineKind::Add, 10_000, None).unwrap(),
    ];
    let version = pg
        .repositories
        .employee_payments
        .find(pg.company_id, salary_id)
        .await
        .unwrap()
        .unwrap()
        .version();
    SetSalaryLinesUseCase::new(pg.repositories.clone(), pg.ports.clone())
        .handle(
            &pg.clerk,
            SetSalaryLinesRequest {
                id: salary_id,
                version,
                lines: lines
                    .iter()
                    .map(|line| SalaryLineRequest {
                        name: line.name().to_string(),
                        kind: line.kind().as_str().to_string(),
                        amount: line.amount(),
                        notes: line.notes().map(str::to_string),
                    })
                    .collect(),
            },
        )
        .await
        .unwrap();
    assert_eq!(pg.amounts(launch.launch_id).await, (135_000, 135_000));
    let salary = pg
        .repositories
        .employee_payments
        .find(pg.company_id, salary_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(salary.lines(), lines);

    for (version, rate) in [(0, "10"), (1, "7.5")] {
        SetRepeatingLinesUseCase::new(pg.repositories.clone(), pg.ports.clone())
            .handle(
                &pg.clerk,
                SetRepeatingLinesRequest {
                    employee_id: pg.employee,
                    version,
                    first_month: "2026-11".to_string(),
                    lines: vec![RepeatingLineRequest {
                        name: "Desconto".to_string(),
                        kind: "deduct".to_string(),
                        amount: None,
                        rate: Some(rate.to_string()),
                        notes: None,
                        last_month: Some("2026-12".to_string()),
                    }],
                },
            )
            .await
            .unwrap();
    }
    assert_eq!(pg.amounts(launch.launch_id).await, (116_250, 116_250));
    let set = pg
        .repositories
        .employee_payments
        .repeating_salary_lines(pg.company_id, pg.employee)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((set.version(), set.periods().len()), (2, 1));
    assert_eq!(
        set.lines_of(date("2026-12-01"), 250_000).unwrap()[0].amount(),
        18_750
    );

    sqlx::query(
        "UPDATE finance.employee_payments SET deducted_from = NULL, deducted_amount = NULL
         WHERE id = $1",
    )
    .bind(second.id())
    .execute(&pool)
    .await
    .unwrap();
    let undeducted = pg
        .repositories
        .employee_payments
        .undeducted_advances(pg.company_id, &[salary_id])
        .await
        .unwrap();
    assert_eq!(undeducted.get(&salary_id), Some(&50_000));
}

impl Pg {
    async fn going_on(&self, month: &str, amount: i64) -> Uuid {
        RegisterEmployeePaymentUseCase::new(self.repositories.clone(), self.ports.clone())
            .carrying_advances()
            .handle(
                &self.clerk,
                RegisterEmployeePaymentRequest {
                    retry: None,
                    employee_id: self.employee,
                    kind: Some("advance".to_string()),
                    reference_month: Some(month.to_string()),
                    amount,
                    days: None,
                    category_id: self.salaries,
                    notes: None,
                    due_on: Some(date("2026-11-20")),
                    paid_from: None,
                },
            )
            .await
            .unwrap()
            .data
            .id()
    }

    async fn listed(&self) -> ListEmployeePaymentsResponse {
        ListEmployeePaymentsUseCase::new(self.repositories.clone(), self.ports.clone())
            .handle(
                &self.clerk,
                ListEmployeePaymentsRequest {
                    page: None,
                    per_page: None,
                    employee_id: None,
                    kind: None,
                    status: None,
                    from_month: None,
                    to_month: None,
                    origin: None,
                },
            )
            .await
            .unwrap()
    }

    async fn taken(&self, advance: Uuid) -> i64 {
        self.repositories
            .employee_payments
            .find(self.company_id, advance)
            .await
            .unwrap()
            .unwrap()
            .takes()
            .map(|take| take.amount)
            .sum()
    }

    async fn paid(&self, launch: &Launched) -> i64 {
        let (amount, title) = self.amounts(launch.launch_id).await;
        assert_eq!(amount, title);
        amount
    }

    async fn cancel(&self, id: Uuid) -> Result<(), UseCaseError> {
        CancelEmployeePaymentUseCase::new(self.repositories.clone())
            .handle(&self.owner, CancelEmployeePaymentRequest { id })
            .await
            .map(|_| ())
    }
}

#[sqlx::test(migrations = false)]
async fn an_advance_goes_on_to_the_next_salary_and_gives_back_what_it_took(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let own = pg.launched("2026-11-01").await;
    let advance = pg.going_on("2026-11", 300_000).await;
    let next = pg.launched("2026-12-01").await;

    assert_eq!((pg.paid(&own).await, pg.paid(&next).await), (1, 199_999));
    assert_eq!(pg.taken(advance).await, 300_000);

    assert_eq!(
        pg.change(own.launch_id, 280_000).await.unwrap(),
        ChangeScheduledSalaryAmountOutcome::Changed
    );
    assert_eq!((pg.paid(&own).await, pg.paid(&next).await), (1, 229_999));
    let other = Pg::in_company(&pool, Some(pg.employee)).await;
    let theirs = other.launched("2026-12-01").await;
    assert_eq!(other.paid(&theirs).await, 250_000);

    let longer = pg.going_on("2026-12", 280_000).await;
    let listed = pg.listed().await;
    assert_eq!(listed.waiting_advances, 50_002);
    let carry = |id: Uuid| {
        let advance = listed.data.iter().find(|payment| payment.id() == id);
        listed.carries.of_advance(advance.unwrap()).unwrap()
    };
    assert_eq!(carry(advance).waiting_amount, 0);
    assert_eq!(carry(advance).deductions.len(), 2);
    assert_eq!(carry(longer).waiting_amount, 50_002);
    let theirs = other.listed().await;
    assert_eq!((theirs.data.len(), theirs.waiting_advances), (1, 0));
    pg.cancel(longer).await.unwrap();

    let down = include_str!("../../../migrations/20270315100000_add_salary_advance_parts.down.sql");
    let refused = sqlx::raw_sql(down).execute(&pool).await.unwrap_err();
    assert!(refused.to_string().contains("salaries of other months"));
    pg.cancel(advance).await.unwrap();
    assert_eq!(
        (pg.paid(&own).await, pg.paid(&next).await),
        (280_000, 250_000)
    );
    assert_eq!(pg.taken(advance).await, 0);
    sqlx::query("DELETE FROM finance.employee_payments")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(down).execute(&pool).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn two_salaries_launched_at_once_never_take_the_same_cent(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let own = pg.launched("2026-11-01").await;
    let advance = pg.going_on("2026-11", 380_000).await;

    let (december, january) = tokio::join!(pg.launched("2026-12-01"), pg.launched("2027-01-01"));

    assert_eq!(pg.paid(&own).await, 1);
    assert_eq!(pg.paid(&december).await, 119_999);
    assert_eq!(pg.paid(&january).await, 250_000);
    assert_eq!(pg.taken(advance).await, 380_000);
}

#[sqlx::test(migrations = false)]
async fn an_advance_canceled_while_a_salary_is_launched_leaves_no_part(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let own = pg.launched("2026-11-01").await;
    let advance = pg.going_on("2026-11", 380_000).await;

    let (canceled, next) = tokio::join!(pg.cancel(advance), pg.launched("2026-12-01"));

    canceled.unwrap();
    assert_eq!(
        (pg.paid(&own).await, pg.paid(&next).await),
        (250_000, 250_000)
    );
    assert_eq!(pg.taken(advance).await, 0);
}
