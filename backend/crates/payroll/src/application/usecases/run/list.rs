use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::ports::clock::Clock;
use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::repositories::traits::run_repository::{
    RunCounts, RunFilter, RunRepository, RunSummary,
};
use crate::application::usecases::PAYROLL_READ;
use crate::enterprise::services::missing::{EmploymentSpan, missing_competences};
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::RunType;

pub struct ListRunsRequest {
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub run_type: Option<String>,
    pub page: PageRequest,
}

pub struct ListRunsResponse {
    pub data: Vec<RunSummary>,
    pub meta: PageMeta,
    pub missing_competences: Vec<Competence>,
    pub counts: RunCounts,
}

pub struct ListRunsUseCase {
    run_repository: Arc<dyn RunRepository>,
    employee_directory: Arc<dyn EmployeeDirectory>,
    clock: Arc<dyn Clock>,
}

impl ListRunsUseCase {
    pub fn new(
        run_repository: Arc<dyn RunRepository>,
        employee_directory: Arc<dyn EmployeeDirectory>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            run_repository,
            employee_directory,
            clock,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRunsRequest,
    ) -> Result<ListRunsResponse, UseCaseError> {
        actor.require(PAYROLL_READ)?;

        let company_id = actor.company_id();
        let filter = RunFilter {
            from: request
                .from
                .map(|date| Competence::new("from", date))
                .transpose()?,
            to: request
                .to
                .map(|date| Competence::new("to", date))
                .transpose()?,
            run_type: request
                .run_type
                .as_deref()
                .map(str::parse::<RunType>)
                .transpose()?,
        };
        let page = self
            .run_repository
            .list(company_id, &filter, &request.page)
            .await?;
        let counts = self.run_repository.counts(company_id, &filter).await?;
        let history = self.run_repository.monthly_history(company_id).await?;
        let employments: Vec<EmploymentSpan> = self
            .employee_directory
            .all(company_id)
            .await?
            .into_iter()
            .map(|employee| EmploymentSpan {
                registered: employee.registered,
                admitted_on: employee.admitted_on,
                terminated_on: employee.terminated_on,
            })
            .collect();
        let missing = missing_competences(
            self.clock.today(),
            history.first_run,
            &history.recorded_monthly,
            &employments,
        );
        Ok(ListRunsResponse {
            meta: PageMeta::new(&request.page, page.total),
            data: page.items,
            missing_competences: missing,
            counts,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::clock::FixedClock;
    use crate::application::usecases::fixtures::october::{record_request, seed};
    use crate::application::usecases::fixtures::{World, folha, forbidden, member};
    use crate::application::usecases::run::record::RecordRunUseCase;
    use crate::farm_2026_10::REPORTED_NET;

    fn usecase(world: &World, now: &str) -> ListRunsUseCase {
        ListRunsUseCase::new(
            world.store.clone(),
            world.directories(),
            Arc::new(FixedClock(now.parse().unwrap())),
        )
    }

    fn request() -> ListRunsRequest {
        ListRunsRequest {
            from: None,
            to: None,
            run_type: None,
            page: PageRequest::new(None, None).unwrap(),
        }
    }

    #[tokio::test]
    async fn lists_runs_with_totals_status_and_the_missing_months() {
        let mut world = World::farm();
        let october = seed(&mut world);
        RecordRunUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.directories(),
        )
        .handle(
            &folha(world.company_id),
            record_request(&october, REPORTED_NET + 1),
        )
        .await
        .unwrap();

        let before_due = usecase(&world, "2026-12-09T12:00:00Z")
            .handle(&folha(world.company_id), request())
            .await
            .unwrap();
        let after_due = usecase(&world, "2026-12-10T12:00:00Z")
            .handle(&folha(world.company_id), request())
            .await
            .unwrap();

        assert_eq!(before_due.data.len(), 1);
        assert!(!before_due.data[0].totals_match());
        assert_eq!(
            before_due.counts,
            RunCounts {
                total: 1,
                void: 0,
                differs: 1
            }
        );
        assert_eq!(before_due.missing_competences, []);
        assert_eq!(
            after_due.missing_competences,
            [Competence::of(2026, 11).unwrap()]
        );
        assert_eq!(after_due.meta, PageMeta::new(&request().page, 1));
    }

    #[tokio::test]
    async fn filters_and_permission() {
        let world = World::farm();
        let mut filtered = request();
        filtered.run_type = Some("weekly".to_string());

        assert!(
            usecase(&world, "2026-12-10T12:00:00Z")
                .handle(&folha(world.company_id), filtered)
                .await
                .is_err()
        );
        assert_eq!(
            forbidden(
                usecase(&world, "2026-12-10T12:00:00Z")
                    .handle(
                        &member(world.company_id, &["payroll_summary:read"]),
                        request()
                    )
                    .await
                    .map(|response| response.data)
            ),
            "payroll:read"
        );
    }
}
