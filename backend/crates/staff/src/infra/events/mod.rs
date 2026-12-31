mod company_purged;
mod partner_purged;
mod scheduled_salary;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::application::ports::clock::Clock;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::usecases::company_data::purge::PurgeCompanyDataUseCase;
use crate::application::usecases::employee::clear_purged_partner::ClearPurgedPartnerUseCase;
use crate::application::usecases::salary::answer::RecordSalaryAnswerUseCase;
use crate::application::usecases::salary::replaced::ReplacedByManualUseCase;
use crate::application::usecases::salary::settled::LaunchOnSettlementUseCase;
use crate::infra::clock::SystemClock;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::employee_repository::PgEmployeeRepository;
use crate::infra::database::salary_ledger_repository::PgSalaryLedgerRepository;
use company_purged::CompanyPurgedSubscriber;
use partner_purged::PartnerPurgedSubscriber;
use scheduled_salary::{
    Answer, ScheduledSalaryReplacedSubscriber, ScheduledSalarySettledSubscriber,
    ScheduledSalarySubscriber,
};

pub fn subscribers(
    pool: PgPool,
    finance: Arc<dyn FinanceDirectory>,
    companies: Arc<dyn CompanyDirectory>,
) -> Vec<Arc<dyn EventSubscriber>> {
    subscribers_at(pool, finance, companies, Arc::new(SystemClock))
}

/// [`subscribers`] with the clock the `ScheduledSalarySettled` consumer reads "today" from
/// (the cap of the current month + 2), so a test does not depend on the wall clock.
pub(crate) fn subscribers_at(
    pool: PgPool,
    finance: Arc<dyn FinanceDirectory>,
    companies: Arc<dyn CompanyDirectory>,
    clock: Arc<dyn Clock>,
) -> Vec<Arc<dyn EventSubscriber>> {
    let company_data = Arc::new(PgCompanyDataRepository::new(pool.clone()));
    let employees = Arc::new(PgEmployeeRepository::new(pool.clone()));
    let ledger = Arc::new(PgSalaryLedgerRepository::new(pool));

    let mut subscribers: Vec<Arc<dyn EventSubscriber>> = vec![
        Arc::new(PartnerPurgedSubscriber::new(
            ClearPurgedPartnerUseCase::new(company_data.clone()),
        )),
        Arc::new(CompanyPurgedSubscriber::new(PurgeCompanyDataUseCase::new(
            company_data,
        ))),
    ];
    for answer in Answer::ALL {
        subscribers.push(Arc::new(ScheduledSalarySubscriber::new(
            answer,
            RecordSalaryAnswerUseCase::new(ledger.clone()),
        )));
    }
    subscribers.push(Arc::new(ScheduledSalaryReplacedSubscriber::new(
        ReplacedByManualUseCase::new(ledger.clone(), companies.clone(), clock.clone()),
    )));
    subscribers.push(Arc::new(ScheduledSalarySettledSubscriber::new(
        LaunchOnSettlementUseCase::new(ledger, employees, finance, companies, clock),
    )));
    subscribers
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;

    fn registered() -> Vec<Arc<dyn EventSubscriber>> {
        subscribers(
            PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap(),
            Arc::new(FakeFinanceDirectory::default()),
            Arc::new(FakeCompanyDirectory::default()),
        )
    }

    #[tokio::test]
    async fn registers_one_subscriber_per_event_staff_consumes() {
        let registered: Vec<(&str, &str)> = registered()
            .iter()
            .map(|subscriber| (subscriber.name(), subscriber.event_type()))
            .collect();

        assert_eq!(
            registered,
            [
                ("staff.PartnerPurged", "PartnerPurged"),
                ("staff.CompanyPurged", "CompanyPurged"),
                (
                    "staff.ScheduledSalaryRegistered",
                    "ScheduledSalaryRegistered"
                ),
                ("staff.ScheduledSalaryRejected", "ScheduledSalaryRejected"),
                ("staff.ScheduledSalaryCanceled", "ScheduledSalaryCanceled"),
                (
                    "staff.ScheduledSalaryCancelRefused",
                    "ScheduledSalaryCancelRefused"
                ),
                (
                    "staff.ScheduledSalaryAmountChanged",
                    "ScheduledSalaryAmountChanged"
                ),
                (
                    "staff.ScheduledSalaryAmountChangeRefused",
                    "ScheduledSalaryAmountChangeRefused"
                ),
                (
                    "staff.ScheduledSalaryReplacedByManual",
                    "ScheduledSalaryReplacedByManual"
                ),
                ("staff.ScheduledSalarySettled", "ScheduledSalarySettled"),
            ]
        );
    }

    #[tokio::test]
    async fn a_payload_that_does_not_decode_fails_with_a_fixed_text() {
        use shared_kernel::events::{EventEnvelope, UserPurged};

        for subscriber in registered() {
            let envelope = EventEnvelope {
                event_type: subscriber.event_type().to_string(),
                ..EventEnvelope::new(
                    &shared_kernel::Caller::system(None),
                    &UserPurged {
                        user_id: uuid::Uuid::now_v7(),
                    },
                )
            };

            let error = subscriber.handle(&envelope).await.unwrap_err().to_string();

            assert_eq!(
                error,
                format!("could not decode the {} payload", subscriber.event_type())
            );
        }
    }

    mod delivered {
        use shared_kernel::Caller;
        use shared_kernel::events::{CompanyPurged, Event, EventEnvelope, PartnerPurged};
        use uuid::Uuid;

        use super::*;
        use crate::application::repositories::traits::employee_repository::EmployeeRepository;
        use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
        use crate::application::usecases::fixtures::{World, at, date};
        use crate::enterprise::entities::time_punch::TimePunch;
        use crate::enterprise::value_objects::punch_origin::PunchOrigin;
        use crate::infra::database::employee_repository::PgEmployeeRepository;
        use crate::infra::database::testing::{action, actions, migrate};
        use crate::infra::database::time_punch_repository::PgTimePunchRepository;

        async fn seeded(pool: &PgPool, world: &World) {
            let employees = PgEmployeeRepository::new(pool.clone());
            for employee in [&world.jose, &world.maria] {
                employees
                    .register(employee, &action(employee.id()))
                    .await
                    .unwrap();
            }
            let punch = TimePunch::new(
                &world.jose,
                PunchOrigin::Manager,
                Some(at(date("2026-10-16"), "07:58")),
                at(date("2026-10-17"), "08:00"),
            )
            .unwrap();
            PgTimePunchRepository::new(pool.clone())
                .register(&punch, None, None, None, &action(punch.id()))
                .await
                .unwrap();
        }

        async fn deliver<E: Event>(pool: &PgPool, event: &E) {
            let envelope = EventEnvelope::new(&Caller::system(None), event);
            let subscribers = subscribers(
                pool.clone(),
                Arc::new(FakeFinanceDirectory::default()),
                Arc::new(FakeCompanyDirectory::default()),
            );
            for _ in 0..2 {
                subscribers
                    .iter()
                    .find(|subscriber| subscriber.event_type() == envelope.event_type)
                    .unwrap()
                    .handle(&envelope)
                    .await
                    .unwrap();
            }
        }

        async fn count(pool: &PgPool, table: &str, company_id: Uuid) -> i64 {
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "SELECT count(*) FROM staff.{table} WHERE company_id = $1"
            )))
            .bind(company_id)
            .fetch_one(pool)
            .await
            .unwrap()
        }

        #[sqlx::test(migrations = false)]
        async fn a_partner_purge_delivered_twice_clears_the_texts_once_and_keeps_the_records(
            pool: PgPool,
        ) {
            migrate(&pool).await;
            let world = World::new();
            seeded(&pool, &world).await;

            deliver(
                &pool,
                &PartnerPurged {
                    partner_id: world.jose.partner_id(),
                    company_id: world.company_id,
                },
            )
            .await;

            let (job_title, notes, admitted_on): (String, Option<String>, chrono::NaiveDate) =
                sqlx::query_as(
                    "SELECT job_title, notes, admitted_on FROM staff.employees WHERE id = $1",
                )
                .bind(world.jose.id())
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(job_title, "");
            assert_eq!(notes, None);
            assert_eq!(admitted_on, world.jose.admitted_on());
            assert_eq!(count(&pool, "time_punches", world.company_id).await, 1);
            let records = actions(&pool, "staff.partner_purged").await;
            assert_eq!(records.len(), 1);
            assert_eq!(records[0]["after"]["employees"], 1);
        }

        async fn a_schedule_and_an_absence(
            pool: &PgPool,
            employee_id: Uuid,
            day: &str,
            removed: bool,
        ) {
            for statement in [
                "INSERT INTO staff.work_schedules
                   (employee_id, company_id, starts_on, minutes, saved_by, saved_at, removed_by,
                    removed_at)
                 SELECT id, company_id, $2::date, '{480,480,480,480,480,240,0}'::int[], id, now(),
                        CASE WHEN $3 THEN id END, CASE WHEN $3 THEN now() END
                 FROM staff.employees WHERE id = $1",
                "INSERT INTO staff.absences
                   (id, company_id, employee_id, kind, starts_on, ends_on, created_by, created_at,
                    removed_by, removed_at)
                 SELECT gen_random_uuid(), company_id, id, 'day_off', $2::date, $2::date, id, now(),
                        CASE WHEN $3 THEN id END, CASE WHEN $3 THEN now() END
                 FROM staff.employees WHERE id = $1",
            ] {
                sqlx::query(statement)
                    .bind(employee_id)
                    .bind(date(day))
                    .bind(removed)
                    .execute(pool)
                    .await
                    .unwrap();
            }
        }

        #[sqlx::test(migrations = false)]
        async fn a_partner_purge_takes_his_removed_schedules_and_absences_and_no_other(
            pool: PgPool,
        ) {
            migrate(&pool).await;
            let world = World::new();
            seeded(&pool, &world).await;
            for id in [world.jose.id(), world.maria.id()] {
                a_schedule_and_an_absence(&pool, id, "2026-10-01", false).await;
                a_schedule_and_an_absence(&pool, id, "2026-11-01", true).await;
            }

            deliver(
                &pool,
                &PartnerPurged {
                    partner_id: world.jose.partner_id(),
                    company_id: world.company_id,
                },
            )
            .await;

            for table in ["work_schedules", "absences"] {
                let left: Vec<(Uuid, bool)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
                    "SELECT employee_id, removed_at IS NOT NULL FROM staff.{table}"
                )))
                .fetch_all(&pool)
                .await
                .unwrap();
                assert_eq!(left.len(), 3, "{table}");
                assert!(!left.contains(&(world.jose.id(), true)), "{table}");
            }
        }

        #[sqlx::test(migrations = false)]
        async fn a_company_purge_delivered_twice_erases_the_company_once(pool: PgPool) {
            migrate(&pool).await;
            let world = World::new();
            let other = World::new();
            seeded(&pool, &world).await;
            seeded(&pool, &other).await;
            for id in [world.jose.id(), other.jose.id()] {
                a_schedule_and_an_absence(&pool, id, "2026-10-01", false).await;
            }

            deliver(
                &pool,
                &CompanyPurged {
                    company_id: world.company_id,
                },
            )
            .await;

            for table in ["employees", "time_punches", "work_schedules", "absences"] {
                assert_eq!(count(&pool, table, world.company_id).await, 0, "{table}");
                assert!(count(&pool, table, other.company_id).await > 0, "{table}");
            }
            let records = actions(&pool, "staff.company_purged").await;
            assert_eq!(records.len(), 1);
            assert_eq!(records[0]["after"]["employees"], 2);
            assert_eq!(records[0]["after"]["time_punches"], 1);
            assert_eq!(records[0]["after"]["work_schedules"], 1);
            assert_eq!(records[0]["after"]["absences"], 1);
        }
    }
}
