pub mod database;
pub mod events;
pub mod http;

use std::sync::Arc;

use sqlx::PgPool;

use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::usecases::labels::Lookups;
use crate::infra::database::area_repository::PgAreaRepository;
use crate::infra::database::attachment_repository::PgAttachmentRepository;
use crate::infra::database::sector_repository::PgSectorRepository;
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
