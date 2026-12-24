use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::member_added;
use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::application::repositories::traits::user_repository::UserRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::member::Member;
use crate::enterprise::value_objects::member::role::Role;

pub struct AddEmployeeAccessRequest {
    pub employee_id: Uuid,
    pub user_id: Uuid,
    pub released_at: DateTime<Utc>,
    pub inbox: InboxEntry,
}

pub struct AddEmployeeAccessResponse {
    pub data: Option<Member>,
}

/// Adds the account a manager released to punch the clock as a member without permissions, as the
/// member `register` does. Someone who is already a member keeps the role and the permissions.
/// Nobody is added when the employee is no longer linked to the account, nor when a membership of
/// the account in the company ended after the release.
pub struct AddEmployeeAccessUseCase {
    user_repository: Arc<dyn UserRepository>,
    company_repository: Arc<dyn CompanyRepository>,
    employees: Arc<dyn EmployeeDirectory>,
}

impl AddEmployeeAccessUseCase {
    pub fn new(
        user_repository: Arc<dyn UserRepository>,
        company_repository: Arc<dyn CompanyRepository>,
        employees: Arc<dyn EmployeeDirectory>,
    ) -> Self {
        Self {
            user_repository,
            company_repository,
            employees,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AddEmployeeAccessRequest,
    ) -> Result<AddEmployeeAccessResponse, UseCaseError> {
        require_system(actor.caller())?;

        let user = self
            .user_repository
            .find_by_id(request.user_id)
            .await?
            .filter(|user| user.is_confirmed());
        let company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .filter(|company| {
                company.active_member_of(request.user_id).is_none()
                    && !company.membership_ended_after(request.user_id, request.released_at)
            });
        let linked = self
            .employees
            .is_linked(actor.company_id(), request.employee_id, request.user_id)
            .await?;
        let (Some(user), Some(mut company), true) = (user, company, linked) else {
            self.company_repository.record_inbox(&request.inbox).await?;
            return Ok(AddEmployeeAccessResponse { data: None });
        };

        let member = company
            .add_member(user.id(), Role::Restricted, BTreeSet::new())?
            .clone();
        let (action, event) = member_added(actor, &company, &member);
        let saved = self
            .company_repository
            .save_with_inbox(&company, &action, &[event], &request.inbox)
            .await?;

        Ok(AddEmployeeAccessResponse {
            data: saved.then_some(member),
        })
    }
}
