pub mod database;
pub mod events;
pub mod http;

use std::sync::Arc;

use shared_kernel::storage::UploadPrecheck;
use sqlx::PgPool;

use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::usecases::labels::Lookups;
use crate::application::usecases::task_file::precheck::TaskFilePrecheck;
use crate::infra::database::area_repository::PgAreaRepository;
use crate::infra::database::attachment_repository::PgAttachmentRepository;
use crate::infra::database::sector_repository::PgSectorRepository;
use crate::infra::database::task_file_repository::PgTaskFileRepository;
use crate::infra::database::task_repository::PgTaskRepository;
use crate::infra::database::task_step_repository::PgTaskStepRepository;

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
        members,
        employees,
    }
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
