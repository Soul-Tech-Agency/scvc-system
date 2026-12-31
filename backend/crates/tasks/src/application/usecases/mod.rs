pub mod area;
pub mod attachment;
pub mod company_data;
pub mod daily_report;
#[cfg(test)]
mod employee_responsibles_tests;
#[cfg(test)]
pub mod fixtures;
pub mod labels;
pub mod observation;
pub mod people;
pub mod responsibles;
pub mod routine;
pub mod routine_run;
pub mod sector;
#[cfg(test)]
mod sector_caretakers_tests;
pub mod task;
pub mod task_comment;
pub mod task_file;
pub mod task_step;

use shared_kernel::{Caller, CallerKind, DomainError, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::member_directory::MemberDirectory;
use crate::application::repositories::traits::area_repository::AreaRepository;
use crate::enterprise::value_objects::people::not_a_member;

fn not_an_active_area() -> UseCaseError {
    DomainError::Invalid {
        field: "area_id",
        message: "Escolha uma área ativa.".to_string(),
    }
    .into()
}

async fn require_active_area(
    areas: &dyn AreaRepository,
    company_id: Uuid,
    area_id: Uuid,
) -> Result<(), UseCaseError> {
    let active = areas
        .find(company_id, area_id)
        .await?
        .is_some_and(|area| !area.is_removed());
    if active {
        Ok(())
    } else {
        Err(not_an_active_area())
    }
}

fn require_system(caller: &Caller) -> Result<(), UseCaseError> {
    match caller.kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

fn page_request(page: Option<u32>, per_page: Option<u32>) -> Result<PageRequest, UseCaseError> {
    Ok(PageRequest::new(page, per_page)?)
}

async fn require_members(
    members: &dyn MemberDirectory,
    company_id: Uuid,
    user_ids: &[Uuid],
    field: &'static str,
) -> Result<(), UseCaseError> {
    if user_ids.is_empty() {
        return Ok(());
    }
    let found = members.members(company_id, user_ids).await?;
    if user_ids.iter().all(|id| found.contains(id)) {
        Ok(())
    } else {
        Err(not_a_member(field).into())
    }
}
