use std::sync::Arc;
use std::time::Duration;

use shared_kernel::Caller;

use super::*;
use crate::application::ports::fakes::clock::FixedClock;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::usecases::employee::publish_terminations::{
    PublishTerminationsRequest, PublishTerminationsUseCase, TerminationRunCounts,
};
use crate::application::usecases::fixtures::{World, at, date, system};
use crate::enterprise::entities::employee::{Employee, NewEmployee};
use crate::enterprise::services::salary_ledger::LedgerCommand;
use crate::infra::database::employee_repository::PgEmployeeRepository;
use crate::infra::database::salary_ledger_repository::save_in;
use crate::infra::database::testing::{action, actions, events, migrate};

const PREVIOUS_MIGRATION: i64 = 20261114140000;

struct Pg {
    pool: PgPool,
    world: World,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let pg = Self {
            pool: pool.clone(),
            world: World::new(),
        };
        for employee in [&pg.world.jose, &pg.world.maria, &pg.world.antonio] {
            pg.register(employee).await;
        }
        pg
    }

    fn employees(&self) -> PgEmployeeRepository {
        PgEmployeeRepository::new(self.pool.clone())
    }

    fn terminations(&self) -> PgTerminationRepository {
        PgTerminationRepository::new(self.pool.clone())
    }

    async fn register(&self, employee: &Employee) {
        self.employees()
            .register(employee, &action(employee.id()))
            .await
            .unwrap();
    }

    async fn stored(&self, employee: &Employee) -> Employee {
        self.employees()
            .find_any(employee.company_id(), employee.id())
            .await
            .unwrap()
            .unwrap()
    }

    /// Writes the last day as it is in the database before the release: no publication.
    async fn terminated(&self, employee: &Employee, last_day: &str) {
        sqlx::query("UPDATE staff.employees SET terminated_on = $2 WHERE id = $1")
            .bind(employee.id())
            .bind(date(last_day))
            .execute(&self.pool)
            .await
            .unwrap();
    }

    async fn save_on(&self, conn: &mut PgConnection, employee: &Employee, now: DateTime<Utc>) {
        save_in(
            conn,
            employee,
            &[action(employee.id())],
            &LedgerCommand::Reconcile {
                today: date_of(now),
                retry_rejected: false,
                paid: Default::default(),
                with_payment: Default::default(),
                raise: None,
            },
            &system(employee.company_id()),
            now,
        )
        .await
        .unwrap();
    }

    async fn save(&self, employee: &Employee, now: DateTime<Utc>) {
        let mut tx = self.pool.begin().await.unwrap();
        self.save_on(&mut tx, employee, now).await;
        tx.commit().await.unwrap();
    }

    async fn publish(&self, employee: &Employee, now: DateTime<Utc>) -> bool {
        self.terminations()
            .publish(
                employee.company_id(),
                employee.id(),
                &system(employee.company_id()),
                now,
            )
            .await
            .unwrap()
    }

    async fn run(&self, now: DateTime<Utc>) -> TerminationRunCounts {
        PublishTerminationsUseCase::new(
            Arc::new(self.terminations()),
            Arc::new(self.world.companies()),
            Arc::new(FixedClock(now)),
        )
        .handle(&Caller::system(None), PublishTerminationsRequest)
        .await
        .unwrap()
        .data
    }

    async fn mark(&self, employee: &Employee) -> Option<DateTime<Utc>> {
        sqlx::query_scalar("SELECT termination_published_at FROM staff.employees WHERE id = $1")
            .bind(employee.id())
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn published(&self) -> Vec<serde_json::Value> {
        events(&self.pool, "EmployeeTerminated").await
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
}

fn rehire(world: &World, partner_id: Uuid, user_id: Option<Uuid>, admitted_on: &str) -> Employee {
    Employee::new(NewEmployee {
        company_id: world.company_id,
        partner_id,
        kind: Some("registered"),
        user_id,
        job_title: Some("Encarregado"),
        admitted_on: Some(date(admitted_on)),
        notes: None,
    })
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_saved_termination_in_effect_marks_the_row_and_publishes_in_its_transaction(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let now = at(date("2026-10-10"), "10:00");
    let mut jose = pg.stored(&pg.world.jose).await;
    jose.change_termination(Some(date("2026-09-30")));

    let mut undone = pool.begin().await.unwrap();
    pg.save_on(&mut undone, &jose, now).await;
    undone.rollback().await.unwrap();
    assert!(pg.published().await.is_empty());
    pg.save(&jose, now).await;

    assert_eq!(
        pg.published().await,
        [serde_json::json!({
            "company_id": pg.world.company_id,
            "employee_id": jose.id(),
            "user_id": pg.world.jose_user,
            "terminated_on": "2026-09-30",
        })]
    );
    assert_eq!(pg.mark(&jose).await, Some(now));
    let same_transaction: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM outbox.events o
                        JOIN staff.employees e ON e.xmin = o.xmin
                        WHERE o.event_type = 'EmployeeTerminated' AND e.id = $1)",
    )
    .bind(jose.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(same_transaction);
    assert_eq!(pg.run(now).await.published, 0);
}

#[sqlx::test(migrations = false)]
async fn the_job_publishes_on_the_day_after_the_last_day_in_brasilia_and_keeps_the_version(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    pg.terminated(&pg.world.jose, "2026-11-30").await;

    let late_evening = pg.run("2026-12-01T01:00:00Z".parse().unwrap()).await;
    let not_yet = pg
        .publish(&pg.world.jose, "2026-12-01T02:59:59Z".parse().unwrap())
        .await;
    let midnight = pg.run("2026-12-01T03:00:00Z".parse().unwrap()).await;

    assert_eq!(late_evening.published, 0);
    assert!(!not_yet);
    assert_eq!(midnight.published, 1);
    assert_eq!(pg.published().await.len(), 1);
    assert_eq!(pg.stored(&pg.world.jose).await.version(), 1);
    let runs = actions(&pool, "staff.termination_run").await;
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1]["after"]["published"], 1);
}

#[sqlx::test(migrations = false)]
async fn two_runs_at_the_same_time_publish_each_termination_once(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    for employee in [&pg.world.jose, &pg.world.maria, &pg.world.antonio] {
        pg.terminated(employee, "2026-09-30").await;
    }
    let now = at(date("2026-10-10"), "00:05");

    let (a, b) = tokio::join!(pg.run(now), pg.run(now));

    assert_eq!(a.published + b.published, 3);
    assert_eq!(a.failed + b.failed, 0);
    assert_eq!(pg.published().await.len(), 3);
}

#[sqlx::test(migrations = false)]
async fn a_run_that_waits_for_another_ones_row_publishes_nothing_more(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.terminated(&pg.world.jose, "2026-09-30").await;
    let now = at(date("2026-10-10"), "00:05");
    let jose = &pg.world.jose;
    let mut first = pool.begin().await.unwrap();
    assert!(
        publish_in(
            &mut first,
            jose.company_id(),
            jose.id(),
            &system(jose.company_id()),
            now
        )
        .await
        .unwrap()
    );

    let (second, ()) = tokio::join!(pg.publish(jose, now), async {
        pg.waiting_on_a_lock().await;
        first.commit().await.unwrap();
    });

    assert!(!second);
    assert_eq!(pg.published().await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_run_that_waits_for_an_undo_publishes_nothing(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.terminated(&pg.world.jose, "2026-09-30").await;
    let now = at(date("2026-10-10"), "00:05");
    let mut jose = pg.stored(&pg.world.jose).await;
    jose.change_termination(None);
    let mut undo = pool.begin().await.unwrap();
    pg.save_on(&mut undo, &jose, now).await;

    let (published, ()) = tokio::join!(pg.publish(&jose, now), async {
        pg.waiting_on_a_lock().await;
        undo.commit().await.unwrap();
    });

    assert!(!published);
    assert!(pg.published().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_termination_saved_while_the_job_publishes_it_is_published_once(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.terminated(&pg.world.jose, "2026-09-30").await;
    let now = at(date("2026-10-10"), "00:05");
    let mut jose = pg.stored(&pg.world.jose).await;
    jose.change_job_title(Some("Encarregado")).unwrap();
    let mut job = pool.begin().await.unwrap();
    publish_in(
        &mut job,
        jose.company_id(),
        jose.id(),
        &system(jose.company_id()),
        now,
    )
    .await
    .unwrap();

    tokio::join!(pg.save(&jose, now), async {
        pg.waiting_on_a_lock().await;
        job.commit().await.unwrap();
    });

    assert_eq!(pg.published().await.len(), 1);
    assert!(pg.mark(&jose).await.is_some());
    assert_eq!(pg.stored(&jose).await.job_title(), "Encarregado");
}

#[sqlx::test(migrations = false)]
async fn changing_or_undoing_the_date_clears_the_mark_and_the_same_date_keeps_it(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let now = at(date("2026-10-10"), "10:00");
    let save = async |last_day: Option<&str>| {
        let mut jose = pg.stored(&pg.world.jose).await;
        jose.change_termination(last_day.map(date));
        pg.save(&jose, now).await;
        (
            pg.mark(&pg.world.jose).await.is_some(),
            pg.published().await.len(),
        )
    };

    assert_eq!(save(Some("2026-09-30")).await, (true, 1));
    assert_eq!(save(Some("2026-09-30")).await, (true, 1));
    assert_eq!(save(None).await, (false, 1));
    assert_eq!(save(Some("2026-09-30")).await, (true, 2));
    assert_eq!(save(Some("2026-10-01")).await, (true, 3));
    assert_eq!(save(Some("2026-10-31")).await, (false, 3));
    assert_eq!(pg.run(at(date("2026-10-31"), "00:05")).await.published, 0);
    assert_eq!(pg.run(at(date("2026-11-01"), "00:05")).await.published, 1);
}

#[sqlx::test(migrations = false)]
async fn only_another_record_with_the_account_not_ended_keeps_the_access(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let world = &pg.world;
    let account = Some(world.jose_user);
    let partner = world.jose.partner_id();
    let mut removed = rehire(world, partner, account, "2026-10-15");
    removed.remove();
    let mut ended = rehire(world, partner, account, "2026-10-01");
    ended.change_termination(Some(date("2026-10-31")));
    let contractor = |admitted_on: &str, last_day: Option<&str>| {
        let mut record = rehire(world, Uuid::now_v7(), account, admitted_on);
        record.change_termination(last_day.map(date));
        record
    };
    let elsewhere = Employee::new(NewEmployee {
        company_id: Uuid::now_v7(),
        partner_id: partner,
        kind: Some("registered"),
        user_id: account,
        job_title: Some("Encarregado"),
        admitted_on: Some(date("2026-10-15")),
        notes: None,
    })
    .unwrap();
    let cases = [
        (contractor("2026-10-15", None), true),
        (contractor("2026-10-15", Some("2026-10-20")), false),
        (contractor("2026-12-01", Some("2026-12-20")), true),
        (contractor("2026-09-30", None), true),
        (contractor("2026-09-01", Some("2026-11-01")), true),
        (contractor("2026-09-01", Some("2026-10-31")), false),
        (elsewhere, false),
        (rehire(world, partner, account, "2026-10-15"), true),
        (rehire(world, partner, account, "2026-12-01"), true),
        (removed, false),
        (ended, false),
        (rehire(world, partner, None, "2026-10-15"), false),
    ];
    for (later, kept) in cases {
        sqlx::query("UPDATE staff.employees SET terminated_on = NULL")
            .execute(&pool)
            .await
            .unwrap();
        pg.terminated(&world.jose, "2026-09-30").await;
        pg.register(&later).await;
        sqlx::query("DELETE FROM outbox.events")
            .execute(&pool)
            .await
            .unwrap();

        let now = at(date("2026-11-01"), "00:05");
        let today = date_of(now);
        let due = pg
            .terminations()
            .unpublished(world.company_id, today)
            .await
            .unwrap();
        let companies = pg.terminations().companies(today).await.unwrap();
        let keeping = pg
            .employees()
            .keeping_access(
                world.company_id,
                &[world.jose.id(), world.maria.id()],
                today,
            )
            .await
            .unwrap();

        assert_eq!(pg.publish(&world.jose, now).await, !kept, "{later:?}");

        assert_eq!(keeping.contains(&world.jose.id()), kept);
        assert_eq!(keeping.len(), usize::from(kept));

        assert_eq!(due.contains(&world.jose.id()), !kept);
        assert_eq!(
            companies.contains(&world.company_id),
            !kept || due.contains(&later.id())
        );
        assert_eq!(pg.mark(&world.jose).await.is_none(), kept);
        let published = pg.published().await;
        assert_eq!(published.len(), usize::from(!kept));
        for event in published {
            assert_eq!(event["employee_id"], world.jose.id().to_string());
            assert_eq!(event["user_id"], world.jose_user.to_string());
        }
        sqlx::query("DELETE FROM staff.employees WHERE id = $1")
            .bind(later.id())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE staff.employees SET termination_published_at = NULL")
            .execute(&pool)
            .await
            .unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn a_later_record_removed_or_unlinked_after_the_old_date_lets_the_termination_out(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let world = &pg.world;
    for (change, runs) in [("deleted_at = now()", 1), ("user_id = NULL", 2)] {
        let mut jose = pg.stored(&world.jose).await;
        jose.change_termination(None);
        pg.save(&jose, at(date("2026-10-01"), "10:00")).await;
        let later = rehire(
            world,
            world.jose.partner_id(),
            Some(world.jose_user),
            "2026-10-15",
        );
        let mut jose = pg.stored(&world.jose).await;
        jose.change_termination(Some(date("2026-09-30")));
        sqlx::query("UPDATE staff.employees SET terminated_on = '2026-09-30' WHERE id = $1")
            .bind(jose.id())
            .execute(&pool)
            .await
            .unwrap();
        pg.register(&later).await;
        pg.save(&jose, at(date("2026-10-16"), "10:00")).await;
        let waiting = pg.run(at(date("2026-10-17"), "00:05")).await;
        assert_eq!((waiting.published, waiting.failed), (0, 0));
        assert_eq!(pg.mark(&jose).await, None);

        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE staff.employees SET {change} WHERE id = $1"
        )))
        .bind(later.id())
        .execute(&pool)
        .await
        .unwrap();
        let counts = pg.run(at(date("2026-11-01"), "00:05")).await;
        let again = pg.run(at(date("2026-11-02"), "00:05")).await;

        assert_eq!((counts.published, again.published), (1, 0));
        let published = pg.published().await;
        assert_eq!(published.len(), runs);
        for event in published {
            assert_eq!(event["employee_id"], jose.id().to_string());
            assert_eq!(event["user_id"], world.jose_user.to_string());
            assert_eq!(event["terminated_on"], "2026-09-30");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_old_termination_waits_until_the_later_record_ends_and_then_both_are_published(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let world = &pg.world;
    pg.terminated(&world.jose, "2026-09-30").await;
    let later = rehire(
        world,
        world.jose.partner_id(),
        Some(world.jose_user),
        "2026-10-05",
    );
    pg.register(&later).await;
    pg.terminated(&later, "2026-10-20").await;

    let last_day = pg.run(at(date("2026-10-20"), "00:05")).await;
    assert_eq!(last_day.published, 0);
    assert_eq!(pg.mark(&world.jose).await, None);
    let ended = pg.run(at(date("2026-10-21"), "00:05")).await;

    assert_eq!(ended.published, 2);
    let mut published: Vec<(String, String)> = pg
        .published()
        .await
        .iter()
        .map(|event| {
            assert_eq!(event["user_id"], world.jose_user.to_string());
            (
                event["employee_id"].as_str().unwrap().to_string(),
                event["terminated_on"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    published.sort_by(|a, b| a.1.cmp(&b.1));
    assert_eq!(
        published,
        [
            (world.jose.id().to_string(), "2026-09-30".to_string()),
            (later.id().to_string(), "2026-10-20".to_string()),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn an_account_linked_to_an_ended_record_does_not_hold_another_termination(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let world = &pg.world;
    let ended = rehire(world, Uuid::now_v7(), None, "2026-10-05");
    pg.register(&ended).await;
    pg.terminated(&ended, "2026-10-20").await;
    pg.run(at(date("2026-10-21"), "00:05")).await;
    pg.terminated(&world.jose, "2026-09-30").await;
    sqlx::query("UPDATE staff.employees SET user_id = $2 WHERE id = $1")
        .bind(ended.id())
        .bind(world.jose_user)
        .execute(&pool)
        .await
        .unwrap();

    let counts = pg.run(at(date("2026-10-22"), "00:05")).await;

    assert_eq!(counts.published, 1);
    let published = pg.published().await;
    let last = published
        .iter()
        .find(|event| event["employee_id"] == world.jose.id().to_string())
        .unwrap();
    assert_eq!(last["user_id"], world.jose_user.to_string());
}

#[sqlx::test(migrations = false)]
async fn a_removed_record_or_another_companys_id_publishes_nothing(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let now = at(date("2026-10-10"), "00:05");
    let mut maria = pg.stored(&pg.world.maria).await;
    maria.change_termination(Some(date("2026-09-30")));
    maria.remove();
    pg.save(&maria, now).await;
    pg.terminated(&pg.world.jose, "2026-09-30").await;
    let elsewhere = Uuid::now_v7();

    let other_company = pg
        .terminations()
        .publish(elsewhere, pg.world.jose.id(), &system(elsewhere), now)
        .await
        .unwrap();
    let removed = pg.publish(&maria, now).await;
    let due = pg
        .terminations()
        .unpublished(pg.world.company_id, date_of(now))
        .await
        .unwrap();

    assert!(!other_company && !removed);
    assert!(pg.published().await.is_empty());
    assert_eq!(due, [pg.world.jose.id()]);
    assert!(
        pg.terminations()
            .unpublished(elsewhere, date_of(now))
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn the_migration_only_adds_an_empty_mark_to_the_rows_that_exist(pool: PgPool) {
    let migrator = sqlx::migrate!();
    migrator.run(&pool).await.unwrap();
    migrator.undo(&pool, PREVIOUS_MIGRATION).await.unwrap();
    for (last_day, removed, user_id) in [
        (None, false, Some(Uuid::now_v7())),
        (Some("2026-03-15"), false, Some(Uuid::now_v7())),
        (Some("2026-03-15"), true, None),
        (Some("2999-12-31"), false, None),
    ] {
        sqlx::query(
            "INSERT INTO staff.employees
               (id, company_id, partner_id, kind, user_id, job_title, admitted_on, terminated_on,
                version, created_at, deleted_at)
             VALUES ($1, $2, $3, 'registered', $4, 'Operador', '2026-01-01', $5::date, 7, now(),
                     CASE WHEN $6 THEN now() END)",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::nil())
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(last_day)
        .bind(removed)
        .execute(&pool)
        .await
        .unwrap();
    }
    let rows = async || -> Vec<serde_json::Value> {
        sqlx::query_scalar(
            "SELECT to_jsonb(e) - 'termination_published_at' - 'expected_to_punch' - 'cost_center_id' FROM staff.employees e ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let before = rows().await;

    migrator.run(&pool).await.unwrap();

    assert_eq!(rows().await, before);
    let marked: i64 =
        sqlx::query_scalar("SELECT count(termination_published_at) FROM staff.employees")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(marked, 0);
    migrator.undo(&pool, PREVIOUS_MIGRATION).await.unwrap();
    assert_eq!(rows().await, before);
}
