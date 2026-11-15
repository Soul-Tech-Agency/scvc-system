use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError, now};
use uuid::Uuid;

use super::{
    ReportedTotalsInput, RunDetail, RunEmployeeInput, build_employees, personal_fields,
    run_changed, snapshots, subjects, version_json,
};
use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::repositories::traits::run_repository::{RUN_CHANGED, RunRepository};
use crate::application::usecases::{
    AUDIT_READ_PERMISSION, PAYROLL_CREATE, actor_id, map_conflict, require_write,
};
use crate::enterprise::entities::run::{RecordedInput, RunVersion, current};
use crate::enterprise::value_objects::kinds::RunSource;

pub struct CorrectRunRequest {
    pub run_id: Uuid,
    pub base_number: i32,
    pub reason: String,
    pub reported: ReportedTotalsInput,
    pub employees: Vec<RunEmployeeInput>,
}

pub struct CorrectRunResponse {
    pub data: RunDetail,
}

pub struct CorrectRunUseCase {
    run_repository: Arc<dyn RunRepository>,
    rubric_repository: Arc<dyn RubricRepository>,
    employee_directory: Arc<dyn EmployeeDirectory>,
    snapshot_sources: Option<super::SnapshotSources>,
}

impl CorrectRunUseCase {
    pub fn new(
        run_repository: Arc<dyn RunRepository>,
        rubric_repository: Arc<dyn RubricRepository>,
        employee_directory: Arc<dyn EmployeeDirectory>,
    ) -> Self {
        Self {
            run_repository,
            rubric_repository,
            employee_directory,
            snapshot_sources: None,
        }
    }

    pub fn with_allocations(mut self, sources: super::SnapshotSources) -> Self {
        self.snapshot_sources = Some(sources);
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CorrectRunRequest,
    ) -> Result<CorrectRunResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;

        let company_id = actor.company_id();
        let run = self
            .run_repository
            .find(company_id, request.run_id)
            .await?
            .ok_or(UseCaseError::NotFound("payroll_run"))?;
        let versions = self.run_repository.versions(company_id, run.id()).await?;
        let previous = current(&versions).ok_or(UseCaseError::NotFound("payroll_run"))?;
        if previous.number() != request.base_number {
            return Err(run_changed());
        }
        let employees = build_employees(
            company_id,
            &request.employees,
            Some(previous),
            self.employee_directory.as_ref(),
            self.rubric_repository.as_ref(),
        )
        .await?;
        let number = previous.number() + 1;
        let version = RunVersion::recorded(
            &run,
            RecordedInput {
                number,
                source: RunSource::Manual,
                import_id: None,
                reported: request.reported.parse()?,
                reason: Some(request.reason.clone()),
                employees,
            },
            actor_id(actor),
            now(),
        )?;

        let snapshots = snapshots(
            company_id,
            run.competence(),
            version.employees(),
            self.snapshot_sources.as_ref(),
            self.employee_directory.as_ref(),
            version.created_at(),
        )
        .await?;
        let action = ActionPerformed::new(actor, "payroll.run.correct", "payroll_run", run.id())
            .before(version_json(&run, previous))
            .after(version_json(&run, &version))
            .personal_fields(
                personal_fields(previous)
                    .into_iter()
                    .chain(personal_fields(&version))
                    .collect::<BTreeSet<_>>(),
            )
            .subject_ids(subjects(&[previous, &version]))
            .read_permission(AUDIT_READ_PERMISSION);
        self.run_repository
            .add_version(&version, &snapshots, &action)
            .await
            .map_err(|error| map_conflict(error, RUN_CHANGED, run_changed))?;
        Ok(CorrectRunResponse {
            data: RunDetail::of(run, version, number),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::october::{record_request, seed};
    use crate::application::usecases::fixtures::{World, conflict_code, folha, invalid_field};
    use crate::application::usecases::run::record::RecordRunUseCase;
    use crate::farm_2026_10::{REPORTED_DEDUCTIONS, REPORTED_EARNINGS, REPORTED_NET};

    async fn recorded(world: &mut World) -> (Uuid, Vec<RunEmployeeInput>) {
        let october = seed(world);
        let response = RecordRunUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.directories(),
        )
        .handle(
            &folha(world.company_id),
            record_request(&october, REPORTED_NET),
        )
        .await
        .unwrap();
        (response.data.run.id(), october.inputs)
    }

    fn usecase(world: &World) -> CorrectRunUseCase {
        CorrectRunUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.directories(),
        )
    }

    fn correction(run_id: Uuid, base: i32, employees: Vec<RunEmployeeInput>) -> CorrectRunRequest {
        CorrectRunRequest {
            run_id,
            base_number: base,
            reason: "Faltou a gratificação".to_string(),
            reported: ReportedTotalsInput {
                earnings: REPORTED_EARNINGS + 5_000,
                deductions: REPORTED_DEDUCTIONS,
                net: REPORTED_NET + 5_000,
            },
            employees,
        }
    }

    #[tokio::test]
    async fn a_correction_is_version_two_and_both_versions_stay_readable() {
        let mut world = World::farm();
        let (run_id, mut employees) = recorded(&mut world).await;
        employees[0].lines[1].amount += 5_000;

        let response = usecase(&world)
            .handle(&folha(world.company_id), correction(run_id, 1, employees))
            .await
            .unwrap();

        assert_eq!(response.data.version.number(), 2);
        assert_eq!(
            response.data.version.reason(),
            Some("Faltou a gratificação")
        );
        assert_eq!(response.data.totals.earnings, REPORTED_EARNINGS + 5_000);
        assert_eq!(response.data.warnings, []);
        let numbers: Vec<i32> = world
            .store
            .versions
            .lock()
            .unwrap()
            .iter()
            .map(RunVersion::number)
            .collect();
        assert_eq!(numbers, [1, 2]);
        let action = world.store.actions().pop().unwrap();
        assert_eq!(action.action, "payroll.run.correct");
        assert_eq!(action.before.as_ref().unwrap()["number"], 1);
        assert_eq!(action.after.as_ref().unwrap()["number"], 2);
        assert!(action.personal_fields.contains(&"/reason".to_string()));
    }

    #[tokio::test]
    async fn a_stale_base_number_is_run_changed() {
        let mut world = World::farm();
        let (run_id, employees) = recorded(&mut world).await;
        let usecase = usecase(&world);

        usecase
            .handle(
                &folha(world.company_id),
                correction(run_id, 1, employees.clone()),
            )
            .await
            .unwrap();

        assert_eq!(
            conflict_code(
                usecase
                    .handle(&folha(world.company_id), correction(run_id, 1, employees))
                    .await
                    .map(|response| response.data)
            ),
            "run_changed"
        );
    }

    #[tokio::test]
    async fn a_null_job_title_keeps_the_base_version_s_and_the_totals() {
        let mut world = World::farm();
        let (run_id, mut employees) = recorded(&mut world).await;
        let stored = employees[0].job_title.clone();
        employees[0].job_title = None;
        let mut request = correction(run_id, 1, employees);
        request.reported = ReportedTotalsInput {
            earnings: REPORTED_EARNINGS,
            deductions: REPORTED_DEDUCTIONS,
            net: REPORTED_NET,
        };

        let response = usecase(&world)
            .handle(&folha(world.company_id), request)
            .await
            .unwrap();

        assert_eq!(
            Some(response.data.version.employees()[0].job_title().to_string()),
            stored
        );
        assert_eq!(response.data.totals.earnings, REPORTED_EARNINGS);
        assert_eq!(response.data.totals.net, REPORTED_NET);
        assert_eq!(response.data.warnings, []);
    }

    #[tokio::test]
    async fn a_null_job_title_of_an_employee_not_in_the_base_version_is_invalid() {
        let mut world = World::farm();
        let (run_id, mut employees) = recorded(&mut world).await;
        let base_employee = employees[0].employee_id;
        let newcomer = Uuid::now_v7();
        world.directories =
            world
                .directories
                .clone()
                .employee(world.company_id, newcomer, Uuid::now_v7());
        employees[0].employee_id = newcomer;
        employees[0].job_title = None;

        assert_ne!(base_employee, newcomer);
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(&folha(world.company_id), correction(run_id, 1, employees))
                    .await
                    .map(|response| response.data)
            ),
            "job_title"
        );
    }

    #[tokio::test]
    async fn an_empty_job_title_is_invalid_never_kept() {
        let mut world = World::farm();
        let (run_id, mut employees) = recorded(&mut world).await;
        employees[0].job_title = Some("  ".to_string());

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(&folha(world.company_id), correction(run_id, 1, employees))
                    .await
                    .map(|response| response.data)
            ),
            "job_title"
        );
    }

    #[tokio::test]
    async fn a_correction_needs_a_reason() {
        let mut world = World::farm();
        let (run_id, employees) = recorded(&mut world).await;
        let mut request = correction(run_id, 1, employees);
        request.reason = "  ".to_string();

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(&folha(world.company_id), request)
                    .await
                    .map(|response| response.data)
            ),
            "reason"
        );
    }

    #[tokio::test]
    async fn another_company_s_run_is_not_found() {
        let mut world = World::farm();
        let (run_id, employees) = recorded(&mut world).await;

        assert!(matches!(
            usecase(&world)
                .handle(&folha(Uuid::now_v7()), correction(run_id, 1, employees))
                .await,
            Err(UseCaseError::NotFound("payroll_run"))
        ));
    }
}
