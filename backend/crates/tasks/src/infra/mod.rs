pub mod database;
pub mod events;
pub mod http;

use std::sync::Arc;

use shared_kernel::storage::UploadPrecheck;
use shared_kernel::{Caller, RunFailures, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::usecases::attachment::precheck::ObservationAttachmentPrecheck;
use crate::application::usecases::labels::Lookups;
use crate::application::usecases::routine_run::create_due::{
    CreateRoutineRunsRequest, CreateRoutineRunsUseCase,
};
use crate::application::usecases::task_file::precheck::TaskFilePrecheck;
use crate::infra::database::area_repository::PgAreaRepository;
use crate::infra::database::attachment_repository::PgAttachmentRepository;
use crate::infra::database::observation_repository::PgObservationRepository;
use crate::infra::database::routine_repository::PgRoutineRepository;
use crate::infra::database::routine_run_repository::PgRoutineRunRepository;
use crate::infra::database::sector_repository::PgSectorRepository;
use crate::infra::database::task_file_repository::PgTaskFileRepository;
use crate::infra::database::task_repository::PgTaskRepository;
use crate::infra::database::task_step_repository::PgTaskStepRepository;
use crate::infra::database::unit_of_work::PgUnitOfWork;

fn lookups(
    pool: &PgPool,
    members: Arc<dyn MemberDirectory>,
    employees: Arc<dyn EmployeeDirectory>,
) -> Lookups {
    Lookups {
        areas: Arc::new(PgAreaRepository::new(pool.clone())),
        sectors: Arc::new(PgSectorRepository::new(pool.clone())),
        tasks: Arc::new(PgTaskRepository::new(pool.clone())),
        attachments: Arc::new(PgAttachmentRepository::new(pool.clone())),
        steps: Arc::new(PgTaskStepRepository::new(pool.clone())),
        routines: Arc::new(PgRoutineRepository::new(pool.clone())),
        runs: Arc::new(PgRoutineRunRepository::new(pool.clone())),
        members,
        employees,
    }
}

/// Makes the runs due and not made yet of every company's routines, and answers how many.
pub async fn create_routine_runs(
    pool: PgPool,
    companies: Arc<dyn CompanyDirectory>,
    request_id: Option<Uuid>,
) -> Result<usize, UseCaseError> {
    let usecase = CreateRoutineRunsUseCase::new(
        Arc::new(PgRoutineRepository::new(pool.clone())),
        Arc::new(PgRoutineRunRepository::new(pool.clone())),
        companies,
        Arc::new(PgUnitOfWork::new(pool)),
    );
    let response = usecase
        .handle(&Caller::system(request_id), CreateRoutineRunsRequest)
        .await?;
    RunFailures::check(response.failures)?;
    Ok(response.data)
}

/// The checks of `tasks_task_file`, for the uploads in parts.
pub fn task_file_precheck(
    pool: PgPool,
    members: Arc<dyn MemberDirectory>,
    employees: Arc<dyn EmployeeDirectory>,
) -> impl UploadPrecheck {
    let lookups = lookups(&pool, members, employees);
    TaskFilePrecheck::new(lookups, Arc::new(PgTaskFileRepository::new(pool)))
}

/// The checks of `tasks_observation_attachment`, for the uploads in parts.
pub fn observation_attachment_precheck(pool: PgPool) -> impl UploadPrecheck {
    ObservationAttachmentPrecheck::new(
        Arc::new(PgObservationRepository::new(pool.clone())),
        Arc::new(PgAttachmentRepository::new(pool)),
    )
}
