use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::Phone;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::shown_accounts::ShownAccount;
use super::{TimeClockPorts, require_manager, stale, too_many};
use crate::application::usecases::subjects;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::employment_kind::EmploymentStatus;
use crate::enterprise::value_objects::short_name::short_name;

pub struct ShowAccountNameRequest {
    pub employee_id: Uuid,
}

pub struct ShowAccountNameResponse {
    pub name: String,
    pub phone: Phone,
    /// Stands for the invitation and the account shown; the release sends it back.
    pub reference: Uuid,
}

pub struct ShowAccountNameUseCase {
    ports: TimeClockPorts,
}

impl ShowAccountNameUseCase {
    pub fn new(ports: TimeClockPorts) -> Self {
        Self { ports }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ShowAccountNameRequest,
    ) -> Result<ShowAccountNameResponse, UseCaseError> {
        let member_id = require_manager(actor)?;
        let company_id = actor.company_id();
        let shown = self
            .ports
            .limits
            .show_name(member_id, company_id)
            .ok_or_else(too_many)?;
        let now = self.ports.clock.now();
        let employee = self.ports.employee(company_id, request.employee_id).await?;
        if employee.user_id().is_some()
            || employee.status(date_of(now)) == EmploymentStatus::Terminated
        {
            return Err(stale());
        }
        let invitation = self
            .ports
            .valid_invitation(&employee, now)
            .await?
            .ok_or_else(stale)?;
        let account = self
            .ports
            .memberships
            .account_with_phone(invitation.phone().as_str())
            .await?
            .ok_or_else(stale)?;

        let action = ActionPerformed::new(
            actor,
            "staff.employee.show_account_name",
            "employee",
            employee.id(),
        )
        .subject_ids(subjects(&employee).into_iter().chain([account.user_id]))
        .read_permission("employee:read");
        self.ports.invitations.record(&action).await?;

        let phone = invitation.phone().clone();
        let reference = self.ports.shown.keep(ShownAccount {
            invitation,
            user_id: account.user_id,
            name: shown,
            shown_at: now,
        });
        Ok(ShowAccountNameResponse {
            name: short_name(&account.name),
            phone,
            reference,
        })
    }
}
