use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::Phone;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TimeClockAccess, TimeClockPorts, require_manager, stale, too_many};
use crate::application::usecases::subjects;
use crate::enterprise::entities::time_clock_invitation::TimeClockInvitation;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::employment_kind::EmploymentStatus;

pub struct InviteToTimeClockRequest {
    pub employee_id: Uuid,
    pub phone: String,
}

pub struct InviteToTimeClockResponse {
    pub data: TimeClockAccess,
}

/// Records the invitation the manager sends from his own WhatsApp. It creates no account and no
/// membership, and the employee's register keeps its phone.
pub struct InviteToTimeClockUseCase {
    ports: TimeClockPorts,
}

impl InviteToTimeClockUseCase {
    pub fn new(ports: TimeClockPorts) -> Self {
        Self { ports }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: InviteToTimeClockRequest,
    ) -> Result<InviteToTimeClockResponse, UseCaseError> {
        let member_id = require_manager(actor)?;
        let company_id = actor.company_id();
        if !self.ports.limits.invite(member_id, company_id) {
            return Err(too_many());
        }
        let phone = Phone::new(&request.phone)?;
        let now = self.ports.clock.now();
        let today = date_of(now);
        let employee = self.ports.employee(company_id, request.employee_id).await?;
        if employee.user_id().is_some() || employee.status(today) == EmploymentStatus::Terminated {
            return Err(stale());
        }

        let invitation = TimeClockInvitation::new(&employee, phone, member_id, now);
        let action =
            ActionPerformed::new(actor, "staff.employee.invite", "employee", employee.id())
                .after(json!({
                    "phone": invitation.phone().as_str(),
                    "invited_at": invitation.invited_at(),
                }))
                .personal_fields(["/phone"])
                .subject_ids(subjects(&employee))
                .read_permission("employee:read");
        self.ports
            .invitations
            .save(&invitation, today, &action)
            .await?;

        Ok(InviteToTimeClockResponse {
            data: TimeClockAccess::Invited {
                phone: invitation.phone().clone(),
                invited_at: invitation.invited_at(),
            },
        })
    }
}
