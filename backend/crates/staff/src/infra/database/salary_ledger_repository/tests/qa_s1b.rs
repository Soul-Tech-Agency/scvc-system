//! Independent QA (Calibre) of #74 S1b staff on c0794527, PostgreSQL: the gaps of Code
//! Review L4 (a forged envelope, a removed company, S2's ensure over a replaced month) and
//! the consumer's idempotency, its order against the launch's own answer, `paid_by_hand`
//! never retried by the job, and `cancel_reason` in the read.

use super::*;
use crate::application::ports::finance_directory::DirectorySalaryPayment;
use crate::application::usecases::employee::update::{
    UpdateEmployeeRequest, UpdateEmployeeUseCase,
};

fn replaced(pg: &Pg, launch: &SalaryLaunch) -> ScheduledSalaryReplacedByManual {
    ScheduledSalaryReplacedByManual {
        company_id: pg.world.company_id,
        launch_id: launch.id(),
        employee_payment_id: launch.employee_payment_id().unwrap_or_else(Uuid::now_v7),
        manual_payment_id: Uuid::now_v7(),
    }
}

fn replaced_subscriber(pg: &Pg, companies: FakeCompanyDirectory) -> Arc<dyn EventSubscriber> {
    subscribers(
        pg.pool.clone(),
        Arc::new(pg.world.finance()),
        Arc::new(companies),
    )
    .into_iter()
    .find(|subscriber| subscriber.event_type() == ScheduledSalaryReplacedByManual::TYPE)
    .unwrap()
}

async fn inbox_entries(pg: &Pg, event_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM staff.inbox WHERE event_id = $1")
        .bind(event_id)
        .fetch_one(&pg.pool)
        .await
        .unwrap()
}

/// Carlos with November and December registered by finance.
async fn carlos_registered(pg: &Pg) -> (Employee, SalaryLaunch, SalaryLaunch) {
    let carlos = pg.carlos().await;
    for month in ["2026-11", "2026-12"] {
        let launch = pg.launch(&carlos, month).await;
        pg.deliver(&pg.registered(&launch)).await;
    }
    let november = pg.launch(&carlos, "2026-11").await;
    let december = pg.launch(&carlos, "2026-12").await;
    (carlos, november, december)
}

fn paid(pg: &Pg, reference: &str) -> FakeFinanceDirectory {
    pg.world.finance().salary_paid(
        pg.world.company_id,
        pg.world.carlos_partner,
        date(reference),
    )
}

fn job(pg: &Pg, finance: FakeFinanceDirectory, day: &str) -> LaunchSalariesUseCase {
    LaunchSalariesUseCase::new(
        Arc::new(pg.ledger()),
        pg.employees(),
        Arc::new(finance),
        Arc::new(pg.world.companies()),
        Arc::new(FixedClock(moment(day))),
    )
}

/// CR L4: the consumer trusts neither the envelope's actor nor another company. A user actor
/// with another company in the payload writes nothing; with the launch's company it acts as
/// `System` there.
#[sqlx::test(migrations = false)]
async fn qa_s1b_the_replaced_consumer_ignores_a_forged_actor_and_another_company(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (carlos, november, _) = carlos_registered(&pg).await;
    let subscriber = replaced_subscriber(&pg, pg.world.companies());
    let claimed = |company_id: Uuid| {
        let mut event = replaced(&pg, &november);
        event.company_id = company_id;
        let mut envelope = EventEnvelope::new(&Caller::system(None), &event);
        envelope.actor = shared_kernel::CallerKind::User(Uuid::now_v7());
        envelope
    };

    subscriber.handle(&claimed(Uuid::now_v7())).await.unwrap();
    assert_eq!(
        pg.launch(&carlos, "2026-11").await.status(),
        SalaryLaunchStatus::Launched,
        "another company: nothing"
    );
    assert!(
        actions(&pool, "staff.employee.salary_launch_cancel")
            .await
            .is_empty()
    );

    subscriber
        .handle(&claimed(pg.world.company_id))
        .await
        .unwrap();
    assert_eq!(
        pg.launch(&carlos, "2026-11").await.status(),
        SalaryLaunchStatus::Withdrawn
    );
    let audits = actions(&pool, "staff.employee.salary_launch_cancel").await;
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0]["actor"]["kind"], "system");
    assert_eq!(audits[0]["company_id"], json!(pg.world.company_id));
}

/// CR L4: a removed company in PostgreSQL: no write, no event, and no inbox entry.
#[sqlx::test(migrations = false)]
async fn qa_s1b_the_replaced_event_of_a_removed_company_writes_nothing(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (carlos, november, _) = carlos_registered(&pg).await;
    let envelope = EventEnvelope::new(&Caller::system(None), &replaced(&pg, &november));

    replaced_subscriber(&pg, FakeCompanyDirectory::default())
        .handle(&envelope)
        .await
        .unwrap();

    let row = pg.launch(&carlos, "2026-11").await;
    assert_eq!(row.status(), SalaryLaunchStatus::Launched);
    assert_eq!(row.version(), november.version());
    assert_eq!(inbox_entries(&pg, envelope.id).await, 0);
    assert!(
        actions(&pool, "staff.employee.salary_launch_cancel")
            .await
            .is_empty()
    );
}

/// Idempotency: the same event redelivered, then a second event for the same launch: applied
/// once (one version bump, one audit, one inbox entry per event).
#[sqlx::test(migrations = false)]
async fn qa_s1b_the_replaced_event_is_applied_once(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (carlos, november, _) = carlos_registered(&pg).await;
    let subscriber = replaced_subscriber(&pg, pg.world.companies());
    let first = EventEnvelope::new(&Caller::system(None), &replaced(&pg, &november));
    let second = EventEnvelope::new(&Caller::system(None), &replaced(&pg, &november));

    for envelope in [&first, &first, &second, &first] {
        subscriber.handle(envelope).await.unwrap();
    }

    let row = pg.launch(&carlos, "2026-11").await;
    assert_eq!(row.status(), SalaryLaunchStatus::Withdrawn);
    assert_eq!(row.version(), november.version() + 1);
    assert_eq!(
        actions(&pool, "staff.employee.salary_launch_cancel")
            .await
            .len(),
        1
    );
    assert_eq!(inbox_entries(&pg, first.id).await, 1);
}

/// Order against the launch's own answer: the replacement arrives while the row is still
/// `requested`; finance's late `Registered` for it changes nothing afterwards.
#[sqlx::test(migrations = false)]
async fn qa_s1b_a_replacement_before_the_registered_answer_stays_withdrawn(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let carlos = pg.carlos().await;
    let november = pg.launch(&carlos, "2026-11").await;
    assert_eq!(november.status(), SalaryLaunchStatus::Requested);

    pg.deliver(&replaced(&pg, &november)).await;
    let withdrawn = pg.launch(&carlos, "2026-11").await;
    pg.deliver(&pg.registered(&november)).await;

    let after = pg.launch(&carlos, "2026-11").await;
    assert_eq!(after.status(), SalaryLaunchStatus::Withdrawn);
    assert_eq!(after.cancel_reason(), Some("replaced_by_manual"));
    assert_eq!(
        after.version(),
        withdrawn.version(),
        "the late answer writes nothing"
    );
    assert_eq!(after.employee_payment_id(), withdrawn.employee_payment_id());
}

/// CR L4: S2's ensure over a replaced month. November settled; December was replaced by a
/// manual Salário of its reference month (11/2026), still registered: December is not
/// launched again and January (the cap) still is.
#[sqlx::test(migrations = false)]
async fn qa_s1b_the_ensure_skips_a_replaced_month_and_launches_the_next(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (carlos, november, december) = carlos_registered(&pg).await;
    pg.deliver(&replaced(&pg, &december)).await;
    let settlement = LaunchOnSettlementUseCase::new(
        Arc::new(pg.ledger()),
        pg.employees(),
        Arc::new(paid(&pg, "2026-11-01")),
        Arc::new(pg.world.companies()),
        Arc::new(FixedClock(moment("2026-11-07"))),
    );

    pg.settled(&settlement, &november, entry()).await;

    assert_eq!(
        pg.statuses(&carlos).await,
        [
            ("2026-11".to_string(), SalaryLaunchStatus::Launched),
            ("2026-12".to_string(), SalaryLaunchStatus::Withdrawn),
            ("2027-01".to_string(), SalaryLaunchStatus::Requested),
        ]
    );
}

/// The same through the daily job (AC-42), and the control: once the manual payment is
/// canceled (finance no longer reports it), the replaced month is launched again (AC-34).
#[sqlx::test(migrations = false)]
async fn qa_s1b_the_job_skips_a_replaced_month_while_paid_by_hand(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (carlos, november, december) = carlos_registered(&pg).await;
    pg.deliver(&replaced(&pg, &december)).await;
    let settled = |finance: FakeFinanceDirectory| {
        finance.payment(
            pg.world.company_id,
            november.id(),
            DirectorySalaryPayment {
                employee_payment_id: november.employee_payment_id().unwrap(),
                payment_status: "registered".to_string(),
                title_id: november.title_id(),
                title_status: Some("settled".to_string()),
                open_amount: Some(0),
                title_next_due_on: None,
                title_overdue: Some(false),
            },
        )
    };

    let still_paid = job(&pg, settled(paid(&pg, "2026-11-01")), "2026-11-08")
        .handle(&Caller::system(None), LaunchSalariesRequest)
        .await
        .unwrap()
        .data;

    assert_eq!(
        (
            still_paid.launched,
            still_paid.retried,
            still_paid.ensured_on_settlement
        ),
        (1, 0, 1),
        "{still_paid:?}"
    );
    assert_eq!(
        pg.statuses(&carlos).await,
        [
            ("2026-11".to_string(), SalaryLaunchStatus::Launched),
            ("2026-12".to_string(), SalaryLaunchStatus::Withdrawn),
            ("2027-01".to_string(), SalaryLaunchStatus::Requested),
        ]
    );

    let canceled = job(&pg, settled(pg.world.finance()), "2026-11-09")
        .handle(&Caller::system(None), LaunchSalariesRequest)
        .await
        .unwrap()
        .data;

    assert_eq!(canceled.launched, 1, "{canceled:?}");
    let decembers: Vec<SalaryLaunchStatus> = pg
        .statuses(&carlos)
        .await
        .into_iter()
        .filter(|(month, _)| month == "2026-12")
        .map(|(_, status)| status)
        .collect();
    assert_eq!(
        decembers.len(),
        2,
        "the withdrawn row stays and a new one is asked"
    );
    assert!(decembers.contains(&SalaryLaunchStatus::Withdrawn));
    assert!(decembers.contains(&SalaryLaunchStatus::Requested));
}

/// `paid_by_hand` is never retried: the job a day later (past the 12 h retry) asks nothing
/// for that month while the manual payment is registered; the row stays `withdrawn`.
#[sqlx::test(migrations = false)]
async fn qa_s1b_a_paid_by_hand_refusal_is_never_retried_by_the_job(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let carlos = pg.carlos().await;
    let november = pg.launch(&carlos, "2026-11").await;
    let december = pg.launch(&carlos, "2026-12").await;
    pg.deliver(&pg.registered(&december)).await;
    pg.deliver(&ScheduledSalaryRejected {
        company_id: pg.world.company_id,
        launch_id: november.id(),
        code: "paid_by_hand".to_string(),
    })
    .await;
    let requests = events(&pool, "EmployeeSalaryLaunchRequested").await.len();

    let counts = job(&pg, paid(&pg, "2026-10-01"), "2026-11-06")
        .handle(&Caller::system(None), LaunchSalariesRequest)
        .await
        .unwrap()
        .data;

    assert_eq!((counts.retried, counts.launched), (0, 0), "{counts:?}");
    let row = pg.launch(&carlos, "2026-11").await;
    assert_eq!(row.status(), SalaryLaunchStatus::Withdrawn);
    assert_eq!(row.attempts(), november.attempts());
    assert!(row.withdrawal_requested_at().is_none());
    assert_eq!(
        events(&pool, "EmployeeSalaryLaunchRequested").await.len(),
        requests
    );
}

/// `cancel_reason` in the read: the launched-months list says `terminated` for a month
/// withdrawn by a termination and `replaced_by_manual` for one replaced by a manual Salário.
#[sqlx::test(migrations = false)]
async fn qa_s1b_the_list_reads_the_cancel_reason_of_each_month(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (carlos, november, _) = carlos_registered(&pg).await;
    pg.deliver(&replaced(&pg, &november)).await;
    pg.terminate_usecase("2026-11-05")
        .handle(
            &owner(pg.world.company_id),
            TerminateEmployeeRequest {
                id: carlos.id(),
                terminated_on: Some(date("2026-10-31")),
            },
        )
        .await
        .unwrap();

    let reasons: Vec<(String, SalaryLaunchStatus, Option<&'static str>)> = pg
        .ledger()
        .launches(
            pg.world.company_id,
            carlos.id(),
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap()
        .items
        .iter()
        .map(|launch| {
            (
                launch.due_month().label(),
                launch.status(),
                launch.cancel_reason(),
            )
        })
        .collect();

    assert_eq!(
        reasons,
        [
            (
                "2026-12".to_string(),
                SalaryLaunchStatus::Withdrawing,
                Some("terminated")
            ),
            ("2026-11".to_string(), SalaryLaunchStatus::Requested, None),
            (
                "2026-11".to_string(),
                SalaryLaunchStatus::Withdrawn,
                Some("replaced_by_manual")
            ),
        ],
        "the termination's reconcile reads no manual payment here, so November is owed and \
         asked again (AC-34); the replaced row keeps its reason"
    );
}

/// b61d6103, Delta A.8 L3: a `kept` row (a termination's withdrawal refused because the
/// payable had a settlement, later reversed) joins `ReplacedByManual`: it becomes `withdrawn`,
/// the pending termination is superseded and the list reads `replaced_by_manual`.
#[sqlx::test(migrations = false)]
async fn qa_s1b_a_kept_row_is_replaced_by_a_manual_payment(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (carlos, _, december) = carlos_registered(&pg).await;
    pg.terminate_usecase("2026-11-05")
        .handle(
            &owner(pg.world.company_id),
            TerminateEmployeeRequest {
                id: carlos.id(),
                terminated_on: Some(date("2026-10-31")),
            },
        )
        .await
        .unwrap();
    pg.deliver(&shared_kernel::events::ScheduledSalaryCancelRefused {
        company_id: pg.world.company_id,
        launch_id: december.id(),
        code: "title_has_settlements".to_string(),
    })
    .await;
    let kept = pg.launch(&carlos, "2026-12").await;
    assert_eq!(kept.status(), SalaryLaunchStatus::Kept);

    pg.deliver(&replaced(&pg, &kept)).await;

    let row = pg.launch(&carlos, "2026-12").await;
    assert_eq!(row.status(), SalaryLaunchStatus::Withdrawn);
    assert!(row.withdrawal_requested_at().is_none());
    assert_eq!(row.cancel_reason(), Some("replaced_by_manual"));
    assert_eq!(row.version(), kept.version() + 1);
    let audits = actions(&pool, "staff.employee.salary_launch_cancel").await;
    assert_eq!(
        audits.last().unwrap()["after"]["reason"],
        "replaced_by_manual"
    );
}

/// Maestro's case on ab36d191 (AC-34 after Delta A.8): a `kept` row (its settlement reversed)
/// receives `ReplacedByManual` and becomes `withdrawn`. The termination is undone, so the
/// month is back inside the window: while the manual Salário is registered nothing is asked;
/// once it is canceled, the next job launches the month again (a new row; the withdrawn one
/// stays as history).
#[sqlx::test(migrations = false)]
async fn qa_s1b_a_replaced_kept_month_is_relaunched_after_the_manual_payment_is_canceled(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let (carlos, _, december) = carlos_registered(&pg).await;
    pg.terminate_usecase("2026-11-05")
        .handle(
            &owner(pg.world.company_id),
            TerminateEmployeeRequest {
                id: carlos.id(),
                terminated_on: Some(date("2026-10-31")),
            },
        )
        .await
        .unwrap();
    pg.deliver(&shared_kernel::events::ScheduledSalaryCancelRefused {
        company_id: pg.world.company_id,
        launch_id: december.id(),
        code: "title_has_settlements".to_string(),
    })
    .await;
    let kept = pg.launch(&carlos, "2026-12").await;
    assert_eq!(kept.status(), SalaryLaunchStatus::Kept);
    pg.deliver(&replaced(&pg, &kept)).await;
    assert_eq!(
        pg.launch(&carlos, "2026-12").await.status(),
        SalaryLaunchStatus::Withdrawn
    );

    UpdateEmployeeUseCase::new(
        pg.employees(),
        pg.punches(),
        Arc::new(pg.world.partners()),
        Arc::new(pg.world.memberships()),
        SalaryPorts {
            ledger: Arc::new(pg.ledger()),
            finance: Arc::new(paid(&pg, "2026-11-01")),
            clock: Arc::new(FixedClock(moment("2026-11-06"))),
        },
    )
    .handle(
        &owner(pg.world.company_id),
        UpdateEmployeeRequest {
            terminated_on: Some(None),
            ..UpdateEmployeeRequest::new(carlos.id())
        },
    )
    .await
    .unwrap();

    assert_eq!(
        pg.statuses(&carlos).await,
        [
            ("2026-11".to_string(), SalaryLaunchStatus::Launched),
            ("2026-12".to_string(), SalaryLaunchStatus::Withdrawn),
        ],
        "undone, but December's reference month is still paid by hand"
    );

    let canceled = job(&pg, pg.world.finance(), "2026-11-07")
        .handle(&Caller::system(None), LaunchSalariesRequest)
        .await
        .unwrap()
        .data;

    assert_eq!(canceled.launched, 1, "{canceled:?}");
    let decembers: Vec<SalaryLaunchStatus> = pg
        .statuses(&carlos)
        .await
        .into_iter()
        .filter(|(month, _)| month == "2026-12")
        .map(|(_, status)| status)
        .collect();
    assert_eq!(decembers.len(), 2, "{decembers:?}");
    assert!(decembers.contains(&SalaryLaunchStatus::Withdrawn));
    assert!(decembers.contains(&SalaryLaunchStatus::Requested));
}
