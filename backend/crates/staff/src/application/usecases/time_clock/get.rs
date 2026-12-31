use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TimeClockAccess, TimeClockPorts, ready, require_manager, too_many};
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::employment_kind::EmploymentStatus;

pub struct GetTimeClockAccessRequest {
    pub employee_id: Uuid,
}

pub struct GetTimeClockAccessResponse {
    pub data: TimeClockAccess,
}

pub struct GetTimeClockAccessUseCase {
    ports: TimeClockPorts,
}

impl GetTimeClockAccessUseCase {
    pub fn new(ports: TimeClockPorts) -> Self {
        Self { ports }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTimeClockAccessRequest,
    ) -> Result<GetTimeClockAccessResponse, UseCaseError> {
        let member_id = require_manager(actor)?;
        let company_id = actor.company_id();
        if !self.ports.limits.read_state(member_id, company_id) {
            return Err(too_many());
        }
        let now = self.ports.clock.now();
        let today = date_of(now);
        let employee = self.ports.employee(company_id, request.employee_id).await?;
        if employee.status(today) == EmploymentStatus::Terminated {
            return Ok(GetTimeClockAccessResponse {
                data: TimeClockAccess::NotInvited,
            });
        }
        if let Some(user_id) = employee.user_id() {
            let members = self
                .ports
                .memberships
                .members(company_id, &[user_id])
                .await?;
            return Ok(GetTimeClockAccessResponse {
                data: members
                    .get(&user_id)
                    .map_or(TimeClockAccess::NotAMember, |member| {
                        ready(&employee, &member.phone, today)
                    }),
            });
        }
        let Some(invitation) = self.ports.valid_invitation(&employee, now).await? else {
            return Ok(GetTimeClockAccessResponse {
                data: TimeClockAccess::NotInvited,
            });
        };
        let phone = invitation.phone().clone();
        let invited_at = invitation.invited_at();
        let differs_from_register = self.ports.differs_from_register(&employee, &phone).await?;
        let registered = self
            .ports
            .memberships
            .account_with_phone(phone.as_str())
            .await?
            .is_some();
        Ok(GetTimeClockAccessResponse {
            data: if registered {
                TimeClockAccess::Registered {
                    phone,
                    invited_at,
                    differs_from_register,
                }
            } else {
                TimeClockAccess::Invited {
                    phone,
                    invited_at,
                    differs_from_register,
                }
            },
        })
    }
}
