use shared_kernel::events::{ActionPerformed, EventEnvelope, TimeClockReleased};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TimeClockAccess, TimeClockPorts, ready, require_manager, stale};
use crate::application::usecases::employee::{
    PERSONAL_FIELDS, account_taken, check_account_free, employee_json,
};
use crate::application::usecases::{subjects, unique};
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::employment_kind::EmploymentStatus;

pub struct ReleaseTimeClockRequest {
    pub employee_id: Uuid,
    pub reference: Uuid,
}

pub struct ReleaseTimeClockResponse {
    pub data: TimeClockAccess,
}

/// Links the employee to the account whose name the manager was shown; `party` adds it as a
/// member without permissions on `TimeClockReleased`.
pub struct ReleaseTimeClockUseCase {
    ports: TimeClockPorts,
}

impl ReleaseTimeClockUseCase {
    pub fn new(ports: TimeClockPorts) -> Self {
        Self { ports }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReleaseTimeClockRequest,
    ) -> Result<ReleaseTimeClockResponse, UseCaseError> {
        let member_id = require_manager(actor)?;
        let company_id = actor.company_id();
        let now = self.ports.clock.now();
        let today = date_of(now);
        let mut employee = self.ports.employee(company_id, request.employee_id).await?;
        let shown = self
            .ports
            .shown
            .take(request.reference, member_id, company_id, employee.id(), now)
            .ok_or_else(stale)?;
        if employee.user_id().is_some() || employee.status(today) == EmploymentStatus::Terminated {
            return Err(stale());
        }
        let invitation = self
            .ports
            .valid_invitation(&employee, now)
            .await?
            .filter(|invitation| *invitation == shown.invitation)
            .ok_or_else(stale)?;
        self.ports
            .memberships
            .account_with_phone(invitation.phone().as_str())
            .await?
            .filter(|account| account.user_id == shown.user_id)
            .ok_or_else(stale)?;

        let before = employee.clone();
        employee.link(Some(shown.user_id));
        check_account_free(self.ports.employees.as_ref(), &employee).await?;

        let action =
            ActionPerformed::new(actor, "staff.employee.update", "employee", employee.id())
                .before(employee_json(&before))
                .after(employee_json(&employee))
                .personal_fields(PERSONAL_FIELDS)
                .subject_ids(unique(
                    subjects(&before).into_iter().chain(subjects(&employee)),
                ));
        let event = EventEnvelope::new(
            actor,
            &TimeClockReleased {
                company_id,
                employee_id: employee.id(),
                user_id: shown.user_id,
            },
        );
        self.ports
            .invitations
            .release(&employee, &invitation, &action, &event)
            .await
            .map_err(|error| account_taken(error.into()))?;
        self.ports
            .limits
            .released(shown.name, employee.id(), shown.user_id);

        Ok(ReleaseTimeClockResponse {
            data: ready(&employee, invitation.phone().as_str(), today),
        })
    }
}
