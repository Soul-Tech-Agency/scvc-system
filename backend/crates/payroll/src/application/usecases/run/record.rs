use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError, now};
use uuid::Uuid;

use super::{
    ReportedTotalsInput, RunDetail, RunEmployeeInput, build_employees, personal_fields, snapshots,
    subjects, version_json,
};
use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::repositories::traits::run_repository::{RUN_EXISTS, RunRepository};
use crate::application::usecases::{
    AUDIT_READ_PERMISSION, PAYROLL_CREATE, PAYROLL_READ, actor_id, conflict, map_conflict,
    require_write,
};
use crate::enterprise::entities::run::{RecordedInput, Run, RunVersion};
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::{RunSource, RunType};

pub struct RecordRunRequest {
    pub competence: NaiveDate,
    pub run_type: String,
    pub label: Option<String>,
    pub reported: ReportedTotalsInput,
    pub employees: Vec<RunEmployeeInput>,
}

pub struct RecordRunResponse {
    pub data: RunDetail,
}

pub struct RecordRunUseCase {
    run_repository: Arc<dyn RunRepository>,
    rubric_repository: Arc<dyn RubricRepository>,
    employee_directory: Arc<dyn EmployeeDirectory>,
    snapshot_sources: Option<super::SnapshotSources>,
}

fn run_exists() -> UseCaseError {
    conflict(
        "run_exists",
        "Já existe uma folha deste tipo nesta competência. Registre uma nova versão dela.",
    )
}

impl RecordRunUseCase {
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

    pub async fn existing_run(
        &self,
        actor: &Actor,
        request: &RecordRunRequest,
    ) -> Result<Option<Uuid>, UseCaseError> {
        actor.require(PAYROLL_READ)?;
        let run_type: RunType = request.run_type.parse()?;
        let label = request
            .label
            .as_deref()
            .map(str::trim)
            .filter(|label| !label.is_empty());
        Ok(self
            .run_repository
            .find_by_key(
                actor.company_id(),
                Competence::new("competence", request.competence)?,
                run_type,
                label,
            )
            .await?
            .map(|run| run.id()))
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RecordRunRequest,
    ) -> Result<RecordRunResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;

        let company_id = actor.company_id();
        let at = now();
        let run_type: RunType = request.run_type.parse()?;
        let run = Run::new(
            company_id,
            Competence::new("competence", request.competence)?,
            run_type,
            request.label.as_deref(),
            actor_id(actor),
            at,
        )?;
        if self
            .run_repository
            .find_by_key(company_id, run.competence(), run.run_type(), run.label())
            .await?
            .is_some()
        {
            return Err(run_exists());
        }
        let employees = build_employees(
            company_id,
            &request.employees,
            None,
            self.employee_directory.as_ref(),
            self.rubric_repository.as_ref(),
        )
        .await?;
        let version = RunVersion::recorded(
            &run,
            RecordedInput {
                number: 1,
                source: RunSource::Manual,
                import_id: None,
                reported: request.reported.parse()?,
                reason: None,
                employees,
            },
            actor_id(actor),
            at,
        )?;

        let snapshots = snapshots(
            company_id,
            run.competence(),
            version.employees(),
            self.snapshot_sources.as_ref(),
            self.employee_directory.as_ref(),
            at,
        )
        .await?;
        let action = ActionPerformed::new(actor, "payroll.run.record", "payroll_run", run.id())
            .after(version_json(&run, &version))
            .personal_fields(personal_fields(&version))
            .subject_ids(subjects(&[&version]))
            .read_permission(AUDIT_READ_PERMISSION);
        self.run_repository
            .record(&run, &version, &snapshots, &action)
            .await
            .map_err(|error| map_conflict(error, RUN_EXISTS, run_exists))?;
        Ok(RecordRunResponse {
            data: RunDetail::of(run, version, 1),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::october::{
        record_request as october_request, seed,
    };
    use crate::application::usecases::fixtures::{
        World, conflict_code, folha, forbidden, invalid_field, member,
    };
    use crate::enterprise::entities::run::{RunWarning, TotalField, Totals};
    use crate::farm_2026_10::REPORTED_NET;

    fn usecase(world: &World) -> RecordRunUseCase {
        RecordRunUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.directories(),
        )
    }

    #[tokio::test]
    async fn records_the_october_run_with_derived_totals_that_match_the_accountant() {
        let mut world = World::farm();
        let october = seed(&mut world);

        let response = usecase(&world)
            .handle(
                &folha(world.company_id),
                october_request(&october, REPORTED_NET),
            )
            .await
            .unwrap();

        assert_eq!(
            response.data.totals,
            Totals {
                earnings: 1_358_970,
                deductions: 172_449,
                net: 1_186_521
            }
        );
        assert_eq!(response.data.warnings, []);
        assert_eq!(response.data.version.number(), 1);
        assert_eq!(response.data.version.employees().len(), 5);
        let partners: Vec<Uuid> = response
            .data
            .version
            .employees()
            .iter()
            .map(|employee| employee.partner_id())
            .collect();
        assert_eq!(partners, october.partners);
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "payroll.run.record");
        assert_eq!(action.read_permission.as_deref(), Some("payroll:read"));
        assert_eq!(action.subject_ids.len(), 5);
        assert!(
            action
                .personal_fields
                .contains(&"/employees/4/lines/1/amount".to_string())
        );
        assert!(
            action
                .personal_fields
                .contains(&"/employees/0/base_salary".to_string())
        );
    }

    #[tokio::test]
    async fn a_null_job_title_is_invalid_without_a_base_version() {
        let mut world = World::farm();
        let october = seed(&mut world);
        let mut request = october_request(&october, REPORTED_NET);
        request.employees[1].job_title = None;

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(&folha(world.company_id), request)
                    .await
                    .map(|response| response.data)
            ),
            "job_title"
        );
    }

    #[tokio::test]
    async fn an_altered_reported_net_warns_and_still_saves() {
        let mut world = World::farm();
        let october = seed(&mut world);

        let response = usecase(&world)
            .handle(
                &folha(world.company_id),
                october_request(&october, REPORTED_NET + 1),
            )
            .await
            .unwrap();

        assert_eq!(
            response.data.warnings,
            [RunWarning::TotalsDiffer {
                field: TotalField::Net,
                derived: REPORTED_NET,
                reported: REPORTED_NET + 1
            }]
        );
        assert_eq!(world.store.versions.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn an_existing_run_is_found_by_its_key_for_the_409_body() {
        let mut world = World::farm();
        let october = seed(&mut world);
        let usecase = usecase(&world);
        let recorded = usecase
            .handle(
                &folha(world.company_id),
                october_request(&october, REPORTED_NET),
            )
            .await
            .unwrap();

        assert_eq!(
            usecase
                .existing_run(
                    &folha(world.company_id),
                    &october_request(&october, REPORTED_NET)
                )
                .await
                .unwrap(),
            Some(recorded.data.run.id())
        );
        assert_eq!(
            usecase
                .existing_run(
                    &folha(Uuid::now_v7()),
                    &october_request(&october, REPORTED_NET)
                )
                .await
                .unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn the_same_type_and_competence_is_recorded_once() {
        let mut world = World::farm();
        let october = seed(&mut world);
        let usecase = usecase(&world);

        usecase
            .handle(
                &folha(world.company_id),
                october_request(&october, REPORTED_NET),
            )
            .await
            .unwrap();

        assert_eq!(
            conflict_code(
                usecase
                    .handle(
                        &folha(world.company_id),
                        october_request(&october, REPORTED_NET)
                    )
                    .await
                    .map(|response| response.data)
            ),
            "run_exists"
        );
    }

    #[tokio::test]
    async fn refuses_an_employee_or_rubric_of_another_company_and_inactive_rubrics() {
        let mut world = World::farm();
        let october = seed(&mut world);

        let mut stranger = october_request(&october, REPORTED_NET);
        stranger.employees[2].employee_id = Uuid::now_v7();
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(&folha(world.company_id), stranger)
                    .await
                    .map(|response| response.data)
            ),
            "employees"
        );

        let mut foreign_rubric = october_request(&october, REPORTED_NET);
        foreign_rubric.employees[0].lines[0].rubric_id = Uuid::now_v7();
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(&folha(world.company_id), foreign_rubric)
                    .await
                    .map(|response| response.data)
            ),
            "employees"
        );

        world.store.rubrics.lock().unwrap()[0]
            .set_active(false)
            .unwrap();
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &folha(world.company_id),
                        october_request(&october, REPORTED_NET)
                    )
                    .await
                    .map(|response| response.data)
            ),
            "employees"
        );
        assert!(world.store.runs.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_nature_is_copied_from_the_rubric() {
        let mut world = World::farm();
        let october = seed(&mut world);

        let response = usecase(&world)
            .handle(
                &folha(world.company_id),
                october_request(&october, REPORTED_NET),
            )
            .await
            .unwrap();

        let inss = october
            .rubrics
            .iter()
            .find(|rubric| rubric.code() == "998")
            .unwrap();
        assert!(
            response
                .data
                .version
                .employees()
                .iter()
                .flat_map(|employee| employee.lines())
                .filter(|line| line.rubric_id() == inss.id())
                .all(|line| line.nature() == inss.nature())
        );
    }

    #[tokio::test]
    async fn without_folha_nobody_records_a_run() {
        let mut world = World::farm();
        let october = seed(&mut world);

        assert_eq!(
            forbidden(
                usecase(&world)
                    .handle(
                        &member(
                            world.company_id,
                            &["payroll_summary:read", "payroll:create"]
                        ),
                        october_request(&october, REPORTED_NET)
                    )
                    .await
                    .map(|response| response.data)
            ),
            "payroll:read"
        );
    }
}
