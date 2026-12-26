use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, CallerKind, UseCaseError};
use uuid::Uuid;

use crate::application::ports::clock::Clock;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::repositories::traits::termination_repository::TerminationRepository;
use crate::enterprise::value_objects::calendar::date_of;

pub struct PublishTerminationsRequest;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TerminationRunCounts {
    pub companies: usize,
    pub published: usize,
    pub failed: usize,
}

pub struct PublishTerminationsResponse {
    pub data: TerminationRunCounts,
    /// The failures the run went on after.
    pub failures: Vec<UseCaseError>,
}

/// The daily job of #88: publishes `EmployeeTerminated` for each termination whose effect day
/// (the day after `terminated_on`, Brasília) came and was not published yet, one transaction
/// each. One failure doesn't stop the run. A removed company gets no scheduled work.
pub struct PublishTerminationsUseCase {
    terminations: Arc<dyn TerminationRepository>,
    companies: Arc<dyn CompanyDirectory>,
    clock: Arc<dyn Clock>,
}

impl PublishTerminationsUseCase {
    pub fn new(
        terminations: Arc<dyn TerminationRepository>,
        companies: Arc<dyn CompanyDirectory>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            terminations,
            companies,
            clock,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: PublishTerminationsRequest,
    ) -> Result<PublishTerminationsResponse, UseCaseError> {
        if *caller.kind() != CallerKind::System {
            return Err(UseCaseError::Forbidden("system"));
        }
        let now = self.clock.now();
        let today = date_of(now);
        let mut counts = TerminationRunCounts::default();
        let mut failures = Vec::new();
        for company_id in self.terminations.companies(today).await? {
            match self.companies.find(company_id).await {
                Ok(Some(_)) => {}
                Ok(None) => continue,
                Err(error) => {
                    counts.failed += 1;
                    tracing::error!(
                        %company_id,
                        error = %error,
                        "termination run could not read one company"
                    );
                    failures.push(error);
                    continue;
                }
            }
            let employees = match self.terminations.unpublished(company_id, today).await {
                Ok(employees) => employees,
                Err(error) => {
                    counts.failed += 1;
                    tracing::error!(
                        %company_id,
                        error = %error,
                        "termination run could not list one company's employees"
                    );
                    failures.push(error.into());
                    continue;
                }
            };
            counts.companies += 1;
            let actor = Actor::system(caller.request_id(), company_id);
            for employee_id in employees {
                match self
                    .terminations
                    .publish(company_id, employee_id, &actor, now)
                    .await
                {
                    Ok(true) => counts.published += 1,
                    Ok(false) => {}
                    Err(error) => {
                        counts.failed += 1;
                        tracing::error!(
                            %company_id,
                            %employee_id,
                            error = %error,
                            "termination could not be published for one employee"
                        );
                        failures.push(error.into());
                    }
                }
            }
        }
        let action = ActionPerformed::new(
            caller,
            "staff.termination_run",
            "termination_run",
            Uuid::now_v7(),
        )
        .after(json!({
            "companies": counts.companies,
            "published": counts.published,
            "failed": counts.failed,
        }));
        self.terminations.record_run(&action).await?;
        Ok(PublishTerminationsResponse {
            data: counts,
            failures,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use async_trait::async_trait;
    use chrono::{DateTime, NaiveDate, Utc};
    use shared_kernel::RepositoryError;
    use shared_kernel::events::EmployeeTerminated;

    use super::*;
    use crate::application::ports::company_directory::DirectoryCompany;
    use crate::application::ports::fakes::clock::FixedClock;
    use crate::application::repositories::fakes::store::FakeStore;
    use crate::application::usecases::employee::terminate::{
        TerminateEmployeeRequest, TerminateEmployeeUseCase,
    };
    use crate::application::usecases::employee::update::{
        UpdateEmployeeRequest, UpdateEmployeeUseCase,
    };
    use crate::application::usecases::fixtures::{World, at, date, owner};
    use crate::enterprise::entities::employee::{Employee, NewEmployee};

    fn instant(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    async fn terminate(world: &World, now: DateTime<Utc>, terminated_on: &str) {
        TerminateEmployeeUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
            world.salary_ports_at(Arc::new(FixedClock(now))),
        )
        .handle(
            &owner(world.company_id),
            TerminateEmployeeRequest {
                id: world.jose.id(),
                terminated_on: Some(date(terminated_on)),
            },
        )
        .await
        .unwrap();
    }

    async fn update(world: &World, now: DateTime<Utc>, terminated_on: Option<NaiveDate>) {
        UpdateEmployeeUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
            world.salary_ports_at(Arc::new(FixedClock(now))),
        )
        .handle(
            &owner(world.company_id),
            UpdateEmployeeRequest {
                terminated_on: Some(terminated_on),
                ..UpdateEmployeeRequest::new(world.jose.id())
            },
        )
        .await
        .unwrap();
    }

    async fn run(world: &World, now: DateTime<Utc>) -> TerminationRunCounts {
        PublishTerminationsUseCase::new(
            world.store.clone(),
            Arc::new(world.companies()),
            Arc::new(FixedClock(now)),
        )
        .handle(&Caller::system(None), PublishTerminationsRequest)
        .await
        .unwrap()
        .data
    }

    fn published(world: &World) -> Vec<EmployeeTerminated> {
        world
            .store
            .events_of("EmployeeTerminated")
            .iter()
            .map(|event| event.decode().unwrap())
            .collect()
    }

    fn of_jose(world: &World, terminated_on: &str) -> EmployeeTerminated {
        EmployeeTerminated {
            company_id: world.company_id,
            employee_id: world.jose.id(),
            user_id: Some(world.jose_user),
            terminated_on: date(terminated_on),
        }
    }

    #[tokio::test]
    async fn a_termination_already_in_effect_is_published_at_once_and_not_again() {
        let world = World::new();
        let now = at(date("2026-10-10"), "10:00");

        terminate(&world, now, "2026-09-30").await;
        assert_eq!(published(&world), [of_jose(&world, "2026-09-30")]);
        terminate(&world, now, "2026-09-30").await;
        let counts = run(&world, now).await;

        assert_eq!(published(&world).len(), 1);
        assert_eq!(counts, TerminationRunCounts::default());
    }

    #[tokio::test]
    async fn a_last_day_today_or_later_waits_for_the_job_of_the_day_after_in_brasilia() {
        let world = World::new();
        terminate(&world, at(date("2026-11-26"), "10:00"), "2026-11-30").await;
        assert!(published(&world).is_empty());
        for too_early in [
            "2026-11-30T03:05:00Z",
            "2026-12-01T01:00:00Z",
            "2026-12-01T02:59:59Z",
        ] {
            assert_eq!(run(&world, instant(too_early)).await.published, 0);
        }

        let counts = run(&world, instant("2026-12-01T03:00:00Z")).await;
        let again = run(&world, instant("2026-12-01T03:00:00Z")).await;
        let next_day = run(&world, instant("2026-12-02T03:05:00Z")).await;

        assert_eq!(
            counts,
            TerminationRunCounts {
                companies: 1,
                published: 1,
                failed: 0
            }
        );
        assert_eq!(again.published + next_day.published, 0);
        assert_eq!(published(&world), [of_jose(&world, "2026-11-30")]);
    }

    #[tokio::test]
    async fn terminating_on_the_same_day_at_night_in_brasilia_publishes_nothing() {
        let world = World::new();

        terminate(&world, instant("2026-11-27T01:00:00Z"), "2026-11-26").await;
        assert!(published(&world).is_empty());
        terminate(&world, instant("2026-11-27T03:00:00Z"), "2026-11-26").await;

        assert_eq!(published(&world), [of_jose(&world, "2026-11-26")]);
    }

    #[tokio::test]
    async fn a_termination_undone_before_its_effect_is_never_published() {
        let world = World::new();
        terminate(&world, at(date("2026-11-26"), "10:00"), "2026-11-30").await;
        update(&world, at(date("2026-11-28"), "10:00"), None).await;

        run(&world, at(date("2026-12-01"), "00:05")).await;

        assert!(published(&world).is_empty());
    }

    #[tokio::test]
    async fn undone_after_the_publication_a_new_termination_publishes_again() {
        let world = World::new();
        terminate(&world, at(date("2026-10-01"), "10:00"), "2026-09-30").await;
        update(&world, at(date("2026-10-02"), "10:00"), None).await;
        run(&world, at(date("2026-10-03"), "00:05")).await;
        assert_eq!(published(&world).len(), 1);

        terminate(&world, at(date("2026-10-20"), "10:00"), "2026-10-31").await;
        run(&world, at(date("2026-10-31"), "00:05")).await;
        assert_eq!(published(&world).len(), 1);
        run(&world, at(date("2026-11-01"), "00:05")).await;

        assert_eq!(
            published(&world),
            [of_jose(&world, "2026-09-30"), of_jose(&world, "2026-10-31")]
        );
    }

    #[tokio::test]
    async fn a_new_date_without_undoing_publishes_again_at_once_or_on_its_day() {
        let world = World::new();
        let now = at(date("2026-10-10"), "10:00");
        terminate(&world, now, "2026-09-30").await;

        terminate(&world, now, "2026-10-01").await;
        update(&world, now, Some(date("2026-10-02"))).await;
        terminate(&world, now, "2026-10-10").await;
        assert_eq!(published(&world).len(), 3);
        run(&world, at(date("2026-10-11"), "00:05")).await;

        let dates: Vec<NaiveDate> = published(&world)
            .iter()
            .map(|event| event.terminated_on)
            .collect();
        assert_eq!(
            dates,
            [
                date("2026-09-30"),
                date("2026-10-01"),
                date("2026-10-02"),
                date("2026-10-10")
            ]
        );
    }

    fn rehire(world: &World, user_id: Option<Uuid>, admitted_on: &str) -> Employee {
        Employee::new(NewEmployee {
            company_id: world.company_id,
            partner_id: world.jose.partner_id(),
            kind: Some("registered"),
            user_id,
            job_title: Some("Encarregado"),
            admitted_on: Some(date(admitted_on)),
            notes: None,
        })
        .unwrap()
    }

    #[tokio::test]
    async fn a_person_hired_again_with_the_same_account_waits_until_that_record_is_removed() {
        let world = World::new();
        let later = rehire(&world, Some(world.jose_user), "2026-12-01");
        world.store.add_employee(later.clone());

        terminate(&world, at(date("2026-10-10"), "10:00"), "2026-09-30").await;
        let waiting = run(&world, at(date("2026-11-01"), "00:05")).await;
        assert_eq!(waiting, TerminationRunCounts::default());
        assert!(published(&world).is_empty());

        world.store.update_employee(later.id(), Employee::remove);
        let counts = run(&world, at(date("2026-12-10"), "00:05")).await;
        let again = run(&world, at(date("2026-12-11"), "00:05")).await;

        assert_eq!((counts.published, again.published), (1, 0));
        assert_eq!(published(&world), [of_jose(&world, "2026-09-30")]);
    }

    #[tokio::test]
    async fn who_came_back_as_a_contractor_keeps_the_access_until_that_record_ends_too() {
        for admitted_on in ["2026-09-30", "2026-10-01"] {
            let world = World::new();
            let contractor = Employee::new(NewEmployee {
                company_id: world.company_id,
                partner_id: Uuid::now_v7(),
                kind: Some("contractor"),
                user_id: Some(world.jose_user),
                job_title: Some("Consultor"),
                admitted_on: Some(date(admitted_on)),
                notes: None,
            })
            .unwrap();
            world.store.add_employee(contractor.clone());

            terminate(&world, at(date("2026-10-10"), "10:00"), "2026-09-30").await;
            run(&world, at(date("2026-11-01"), "00:05")).await;
            assert!(published(&world).is_empty());

            world.store.update_employee(contractor.id(), |record| {
                record.change_termination(Some(date("2026-11-30")))
            });
            run(&world, at(date("2026-11-30"), "00:05")).await;
            assert!(published(&world).is_empty());
            run(&world, at(date("2026-12-01"), "00:05")).await;

            assert!(published(&world).contains(&EmployeeTerminated {
                company_id: world.company_id,
                employee_id: contractor.id(),
                user_id: Some(world.jose_user),
                terminated_on: date("2026-11-30"),
            }));
        }
    }

    #[tokio::test]
    async fn a_later_record_removed_or_with_another_account_keeps_nothing() {
        for (removed, same_account) in [(true, true), (false, false)] {
            let world = World::new();
            world.store.update_employee(world.jose.id(), |jose| {
                jose.change_termination(Some(date("2026-09-30")))
            });
            let account = same_account.then_some(world.jose_user);
            let mut later = rehire(&world, account, "2026-10-15");
            if removed {
                later.remove();
            }
            world.store.add_employee(later);

            run(&world, at(date("2026-11-01"), "00:05")).await;

            assert_eq!(published(&world), [of_jose(&world, "2026-09-30")]);
        }
    }

    #[tokio::test]
    async fn the_first_run_publishes_every_termination_in_effect_but_the_removed_records() {
        let world = World::new();
        for (id, day) in [
            (world.jose.id(), "2026-03-15"),
            (world.maria.id(), "2026-04-20"),
            (world.antonio.id(), "2026-05-31"),
        ] {
            world
                .store
                .update_employee(id, |employee| employee.change_termination(Some(date(day))));
        }
        world
            .store
            .update_employee(world.antonio.id(), Employee::remove);

        let counts = run(&world, at(date("2026-12-24"), "10:00")).await;

        assert_eq!(counts.published, 2);
        let accounts: BTreeSet<(Uuid, Option<Uuid>)> = published(&world)
            .iter()
            .map(|event| (event.employee_id, event.user_id))
            .collect();
        assert_eq!(
            accounts,
            BTreeSet::from([
                (world.jose.id(), Some(world.jose_user)),
                (world.maria.id(), None)
            ])
        );
    }

    struct Directory {
        failing: Uuid,
        found: Uuid,
    }

    #[async_trait]
    impl CompanyDirectory for Directory {
        async fn find(&self, company_id: Uuid) -> Result<Option<DirectoryCompany>, UseCaseError> {
            if company_id == self.failing {
                return Err(UseCaseError::Forbidden("test"));
            }
            Ok((company_id == self.found).then(|| DirectoryCompany {
                name: "Cerealista Boa Safra".to_string(),
                document: "11222333000181".to_string(),
            }))
        }
    }

    #[tokio::test]
    async fn a_removed_company_is_skipped_and_a_failing_one_does_not_stop_the_run() {
        let world = World::new();
        let (failing, removed) = (World::new(), World::new());
        for employee in [&world.jose, &failing.jose, &removed.jose] {
            let mut employee = employee.clone();
            employee.change_termination(Some(date("2026-09-30")));
            if employee.company_id() == world.company_id {
                world
                    .store
                    .update_employee(employee.id(), |stored| *stored = employee.clone());
            } else {
                world.store.add_employee(employee);
            }
        }

        let counts = PublishTerminationsUseCase::new(
            world.store.clone(),
            Arc::new(Directory {
                failing: failing.company_id,
                found: world.company_id,
            }),
            Arc::new(FixedClock(at(date("2026-10-10"), "00:05"))),
        )
        .handle(&Caller::system(None), PublishTerminationsRequest)
        .await
        .unwrap()
        .data;

        assert_eq!(
            counts,
            TerminationRunCounts {
                companies: 1,
                published: 1,
                failed: 1
            }
        );
        assert_eq!(published(&world), [of_jose(&world, "2026-09-30")]);
    }

    struct UnreadableCompany {
        store: Arc<FakeStore>,
        company_id: Uuid,
    }

    #[async_trait]
    impl TerminationRepository for UnreadableCompany {
        async fn companies(&self, _today: NaiveDate) -> Result<Vec<Uuid>, RepositoryError> {
            let readable = self.store.employees()[0].company_id();
            Ok(vec![self.company_id, readable])
        }

        async fn unpublished(
            &self,
            company_id: Uuid,
            today: NaiveDate,
        ) -> Result<Vec<Uuid>, RepositoryError> {
            if company_id == self.company_id {
                return Err(RepositoryError::Unexpected("test".into()));
            }
            self.store.unpublished(company_id, today).await
        }

        async fn publish(
            &self,
            company_id: Uuid,
            employee_id: Uuid,
            origin: &Actor,
            now: DateTime<Utc>,
        ) -> Result<bool, RepositoryError> {
            self.store
                .publish(company_id, employee_id, origin, now)
                .await
        }

        async fn record_run(&self, action: &ActionPerformed) -> Result<(), RepositoryError> {
            self.store.record_run(action).await
        }
    }

    struct EveryCompany;

    #[async_trait]
    impl CompanyDirectory for EveryCompany {
        async fn find(&self, _company_id: Uuid) -> Result<Option<DirectoryCompany>, UseCaseError> {
            Ok(Some(DirectoryCompany {
                name: "Cerealista Boa Safra".to_string(),
                document: "11222333000181".to_string(),
            }))
        }
    }

    #[tokio::test]
    async fn a_company_whose_employees_cannot_be_read_does_not_stop_the_run() {
        let world = World::new();
        world.store.update_employee(world.jose.id(), |jose| {
            jose.change_termination(Some(date("2026-09-30")))
        });

        let counts = PublishTerminationsUseCase::new(
            Arc::new(UnreadableCompany {
                store: world.store.clone(),
                company_id: Uuid::now_v7(),
            }),
            Arc::new(EveryCompany),
            Arc::new(FixedClock(at(date("2026-10-10"), "00:05"))),
        )
        .handle(&Caller::system(None), PublishTerminationsRequest)
        .await
        .unwrap()
        .data;

        assert_eq!(
            counts,
            TerminationRunCounts {
                companies: 1,
                published: 1,
                failed: 1
            }
        );
        assert_eq!(published(&world), [of_jose(&world, "2026-09-30")]);
        assert_eq!(
            world.store.actions().last().unwrap().after,
            Some(json!({ "companies": 1, "published": 1, "failed": 1 }))
        );
    }

    #[tokio::test]
    async fn each_run_records_one_action_with_its_counts() {
        let world = World::new();

        run(&world, at(date("2026-10-10"), "00:05")).await;

        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "staff.termination_run");
        assert_eq!(
            actions[0].after,
            Some(json!({ "companies": 0, "published": 0, "failed": 0 }))
        );
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let world = World::new();

        let result = PublishTerminationsUseCase::new(
            world.store.clone(),
            Arc::new(world.companies()),
            Arc::new(FixedClock(Utc::now())),
        )
        .handle(owner(world.company_id).caller(), PublishTerminationsRequest)
        .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
    }
}
