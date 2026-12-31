use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::Phone;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TimeClockAccess, TimeClockPorts, both_writings, require_manager, stale, too_many};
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
        let [phone, _] = both_writings(&Phone::new(&request.phone)?);
        let phone = Phone::new(&phone)?;
        let now = self.ports.clock.now();
        let today = date_of(now);
        let employee = self.ports.employee(company_id, request.employee_id).await?;
        if employee.user_id().is_some() || employee.status(today) == EmploymentStatus::Terminated {
            return Err(stale());
        }
        let partners = self
            .ports
            .partners
            .find(company_id, &[employee.partner_id()])
            .await?;
        if partners.is_empty() {
            return Err(stale());
        }

        let differs_from_register = self.ports.differs_from_register(&employee, &phone).await?;
        let invitation = TimeClockInvitation::new(&employee, phone, member_id, now);
        let action =
            ActionPerformed::new(actor, "staff.employee.invite", "employee", employee.id())
                .after(json!({
                    "phone_ending": phone_ending(invitation.phone()),
                    "invited_at": invitation.invited_at(),
                    "differs_from_register": differs_from_register,
                }))
                .personal_fields(["/phone_ending"])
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
                differs_from_register,
            },
        })
    }
}

/// The audit keeps only the last 4 digits of the invited phone.
fn phone_ending(phone: &Phone) -> &str {
    let phone = phone.as_str();
    phone
        .get(phone.len().saturating_sub(4)..)
        .unwrap_or_default()
}
