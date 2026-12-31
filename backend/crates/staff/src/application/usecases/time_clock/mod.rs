pub mod clear_invitations;
pub mod get;
pub mod invite;
pub mod release;
pub mod show_name;
mod shown_accounts;

use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::value_objects::Phone;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

pub use shown_accounts::ShownAccounts;

use crate::application::ports::clock::Clock;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::time_clock_limits::TimeClockLimits;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_clock_invitation_repository::TimeClockInvitationRepository;
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::time_clock_invitation::TimeClockInvitation;

const PERMISSIONS: [&str; 4] = [
    "employee:read",
    "employee:update",
    "time_punch:update",
    "member:create",
];

#[derive(Clone)]
pub struct TimeClockPorts {
    pub employees: Arc<dyn EmployeeRepository>,
    pub invitations: Arc<dyn TimeClockInvitationRepository>,
    pub partners: Arc<dyn PartnerDirectory>,
    pub memberships: Arc<dyn MembershipDirectory>,
    pub limits: Arc<dyn TimeClockLimits>,
    pub shown: Arc<ShownAccounts>,
    pub clock: Arc<dyn Clock>,
}

/// How far an employee is from punching the clock on his phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeClockAccess {
    NotInvited,
    Invited {
        phone: Phone,
        invited_at: DateTime<Utc>,
        differs_from_register: Option<bool>,
    },
    /// The invited phone has a confirmed account, not released yet.
    Registered {
        phone: Phone,
        invited_at: DateTime<Utc>,
        differs_from_register: Option<bool>,
    },
    /// `from`: the admission, while it is in the future.
    Ready {
        phone: String,
        from: Option<NaiveDate>,
    },
    /// Linked to an account that isn't a member of the company.
    NotAMember,
}

fn ready(employee: &Employee, phone: &str, today: NaiveDate) -> TimeClockAccess {
    TimeClockAccess::Ready {
        phone: phone.to_string(),
        from: Some(employee.admitted_on()).filter(|admitted_on| *admitted_on > today),
    }
}

/// The member who may invite and release; never a key, nor the assistant.
fn require_manager(actor: &Actor) -> Result<Uuid, UseCaseError> {
    let member_id = actor.caller().require_user()?;
    if actor.caller().assistant_connection_id().is_some() {
        return Err(UseCaseError::Forbidden("user"));
    }
    for permission in PERMISSIONS {
        actor.require(permission)?;
    }
    Ok(member_id)
}

fn too_many() -> UseCaseError {
    UseCaseError::RateLimited {
        code: "too_many_requests",
        message: "Muitas tentativas. Tente novamente mais tarde.".to_string(),
    }
}

fn stale() -> UseCaseError {
    RepositoryError::Conflict("staff.time_clock_invitations".to_string()).into()
}

impl TimeClockPorts {
    async fn employee(&self, company_id: Uuid, id: Uuid) -> Result<Employee, UseCaseError> {
        self.employees
            .find_by_id(company_id, id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))
    }

    async fn valid_invitation(
        &self,
        employee: &Employee,
        now: DateTime<Utc>,
    ) -> Result<Option<TimeClockInvitation>, UseCaseError> {
        Ok(self
            .invitations
            .find(employee.company_id(), employee.id())
            .await?
            .filter(|invitation| invitation.is_valid_at(now)))
    }

    /// `None`: the employee's register has no phone to compare with.
    async fn differs_from_register(
        &self,
        employee: &Employee,
        invited: &Phone,
    ) -> Result<Option<bool>, UseCaseError> {
        let registered = self
            .partners
            .phone(employee.company_id(), employee.partner_id())
            .await?;
        Ok(registered.map(|registered| registered != *invited))
    }
}
