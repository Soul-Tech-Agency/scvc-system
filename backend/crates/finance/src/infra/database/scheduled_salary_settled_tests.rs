use shared_kernel::events::{
    ActionPerformed, Event, EventEnvelope, InboxEntry, ScheduledSalarySettled,
};
use shared_kernel::{Caller, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::employee_payment::register::{
    RegisterEmployeePaymentRequest, RegisterEmployeePaymentUseCase,
};
use crate::application::usecases::employee_payment::scheduled_salary::{
    RegisterScheduledSalaryOutcome, RegisterScheduledSalaryRequest, RegisterScheduledSalaryUseCase,
};
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::settlement::update::{
    UpdateSettlementRequest, UpdateSettlementUseCase,
};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::value_objects::account_kind::AccountKind;

struct Pg {
    pool: PgPool,
    kit: Kit,
    repositories: Repositories,
    salaries: Category,
    account: Account,
}

struct Launched {
    launch_id: Uuid,
    employee_payment_id: Uuid,
    title_id: Uuid,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        let repositories = pg_repositories(pool);
        let defaults = Category::defaults(kit.company_id).unwrap();
        let action = ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "company",
            kit.company_id,
        );
        repositories
            .categories
            .ensure_defaults(kit.company_id, &defaults, &action)
            .await
            .unwrap();
        let salaries = defaults
            .into_iter()
            .find(|category| category.name() == "Salários")
            .unwrap();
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
            &Caller::system(None),
            "finance.test",
            "account",
            account.id(),
        ));
        changes.accounts.push(Stored::New(account.clone()));
        assert!(repositories.unit_of_work.commit(changes).await.unwrap());
        Self {
            pool: pool.clone(),
            kit,
            repositories,
            salaries,
            account,
        }
    }

    async fn launch(&self, amount: i64) -> Launched {
        let launch_id = Uuid::now_v7();
        let outcome =
            RegisterScheduledSalaryUseCase::new(self.repositories.clone(), self.kit.ports.clone())
                .handle(
                    &self.kit.system(),
                    RegisterScheduledSalaryRequest {
                        launch_id,
                        partner_id: self.kit.employee("José"),
                        reference_month: date("2026-11-01"),
                        amount,
                        due_on: date("2026-11-07"),
                        category_id: self.salaries.id(),
                        inbox: InboxEntry {
                            event_id: Uuid::now_v7(),
                            subscriber: "finance.EmployeeSalaryLaunchRequested",
                        },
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
            employee_payment_id,
            title_id,
        }
    }

    async fn settle(
        &self,
        title_id: Uuid,
        version: Option<i64>,
        amount: i64,
        settled_on: &str,
    ) -> Result<Settlement, UseCaseError> {
        RegisterSettlementUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.owner(),
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id,
                    version,
                    installment_number: 1,
                    account_id: self.account.id(),
                    amount,
                    interest: 0,
                    discount: 0,
                    settled_on: date(settled_on),
                },
            )
            .await
            .map(|response| response.data)
    }

    async fn reverse(&self, settlement: &Settlement) {
        RemoveSettlementUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.owner(),
                RemoveSettlementRequest {
                    id: settlement.id(),
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await
            .unwrap();
    }

    async fn settled_events(&self) -> Vec<EventEnvelope> {
        let rows: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = $1 ORDER BY id",
        )
        .bind(ScheduledSalarySettled::TYPE)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        rows.into_iter()
            .map(|payload| serde_json::from_value(payload).unwrap())
            .collect()
    }

    async fn settled(&self) -> Vec<ScheduledSalarySettled> {
        self.settled_events()
            .await
            .iter()
            .map(|envelope| envelope.decode().unwrap())
            .collect()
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
async fn the_settlement_that_completes_a_scheduled_payable_enqueues_one_event_with_its_ids(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let launched = pg.launch(250_000).await;

    pg.settle(launched.title_id, None, 100_000, "2026-11-05")
        .await
        .unwrap();
    assert!(pg.settled().await.is_empty());

    pg.settle(launched.title_id, None, 150_000, "2026-11-07")
        .await
        .unwrap();
    assert_eq!(
        pg.settled().await,
        vec![ScheduledSalarySettled {
            company_id: pg.kit.company_id,
            launch_id: launched.launch_id,
            employee_payment_id: launched.employee_payment_id,
            title_id: launched.title_id,
            settled_on: date("2026-11-07"),
        }]
    );
    let events = pg.settled_events().await;
    assert!(matches!(
        events[0].actor,
        shared_kernel::CallerKind::User(_)
    ));
    assert!(!events[0].sensitive);
}

#[sqlx::test(migrations = false)]
async fn a_reversal_enqueues_nothing_and_a_settlement_after_it_enqueues_again(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let launched = pg.launch(250_000).await;
    let first = pg
        .settle(launched.title_id, None, 250_000, "2026-11-07")
        .await
        .unwrap();
    assert_eq!(pg.settled().await.len(), 1);

    pg.reverse(&first).await;
    assert_eq!(pg.settled().await.len(), 1);

    pg.settle(launched.title_id, None, 250_000, "2026-11-10")
        .await
        .unwrap();
    let settled = pg.settled().await;
    assert_eq!(settled.len(), 2);
    assert_eq!(settled[1].launch_id, launched.launch_id);
    assert_eq!(settled[1].settled_on, date("2026-11-10"));
    let ids: Vec<Uuid> = pg
        .settled_events()
        .await
        .iter()
        .map(|event| event.id)
        .collect();
    assert_ne!(ids[0], ids[1]);
}

#[sqlx::test(migrations = false)]
async fn a_correction_that_completes_the_payable_enqueues_it_with_the_settlement_date(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let launched = pg.launch(250_000).await;
    let partial = pg
        .settle(launched.title_id, None, 200_000, "2026-11-06")
        .await
        .unwrap();
    assert!(pg.settled().await.is_empty());

    UpdateSettlementUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.owner(),
            UpdateSettlementRequest {
                card_id: None,
                id: partial.id(),
                version: None,
                account_id: None,
                amount: Some(250_000),
                interest: None,
                discount: None,
                settled_on: None,
            },
        )
        .await
        .unwrap();

    let settled = pg.settled().await;
    assert_eq!(settled.len(), 1);
    assert_eq!(settled[0].launch_id, launched.launch_id);
    assert_eq!(settled[0].settled_on, date("2026-11-06"));
}

#[sqlx::test(migrations = false)]
async fn a_manual_payment_never_enqueues(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let payment =
        RegisterEmployeePaymentUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
            .handle(
                &pg.kit.owner(),
                RegisterEmployeePaymentRequest {
                    retry: None,
                    employee_id: pg.kit.employee("José"),
                    kind: Some("salary".to_string()),
                    reference_month: Some("2026-11".to_string()),
                    amount: 250_000,
                    days: None,
                    category_id: pg.salaries.id(),
                    notes: None,
                    due_on: Some(date("2026-11-07")),
                    paid_from: None,
                },
            )
            .await
            .unwrap()
            .data;
    let title_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.titles WHERE origin = 'employee_payment' AND origin_id = $1",
    )
    .bind(payment.id())
    .fetch_one(&pool)
    .await
    .unwrap();

    pg.settle(title_id, None, 250_000, "2026-11-07")
        .await
        .unwrap();

    assert!(pg.settled().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_settlement_refused_by_the_version_check_leaves_no_event(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let launched = pg.launch(250_000).await;
    let version = pg.title_version(launched.title_id).await;
    pg.settle(launched.title_id, Some(version), 100_000, "2026-11-05")
        .await
        .unwrap();

    let stale = pg
        .settle(launched.title_id, Some(version), 150_000, "2026-11-07")
        .await;

    assert!(stale.is_err(), "{stale:?}");
    assert!(pg.settled().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_event_is_rolled_back_with_a_settlement_commit_that_fails(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let launched = pg.launch(250_000).await;
    let title = pg
        .repositories
        .titles
        .find(pg.kit.company_id, launched.title_id)
        .await
        .unwrap()
        .unwrap();
    let mut settled = title.clone();
    settled.settle(1, 250_000).unwrap();
    let settlement = Settlement::new(crate::enterprise::entities::settlement::SettlementDraft {
        company_id: pg.kit.company_id,
        title_id: title.id(),
        installment_number: 1,
        account_id: pg.account.id(),
        amount: 250_000,
        interest: 0,
        discount: 0,
        settled_on: date("2026-11-07"),
    })
    .unwrap();
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "settlement",
        settlement.id(),
    ));
    changes.titles.push(Stored::Changed(settled));
    changes.settlements.push(Stored::New(settlement.clone()));
    changes.settlements.push(Stored::New(settlement));

    let result = pg.repositories.unit_of_work.commit(changes).await;

    assert!(result.is_err(), "{result:?}");
    assert!(pg.settled().await.is_empty());
    let settled: i64 =
        sqlx::query_scalar("SELECT settled FROM finance.installments WHERE title_id = $1")
            .bind(launched.title_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(settled, 0);
}

#[sqlx::test(migrations = false)]
async fn the_event_and_the_settlement_commit_together(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let launched = pg.launch(250_000).await;

    pg.settle(launched.title_id, None, 250_000, "2026-11-07")
        .await
        .unwrap();

    let (settlement_xmin, event_xmin): (String, String) = sqlx::query_as(
        "SELECT
            (SELECT xmin::text FROM finance.settlements WHERE title_id = $1),
            (SELECT xmin::text FROM outbox.events WHERE event_type = $2)",
    )
    .bind(launched.title_id)
    .bind(ScheduledSalarySettled::TYPE)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(settlement_xmin, event_xmin);
}
