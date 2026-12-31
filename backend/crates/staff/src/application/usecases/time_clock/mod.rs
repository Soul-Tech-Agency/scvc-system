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
use crate::application::ports::membership_directory::{DirectoryAccount, MembershipDirectory};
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

/// A Brazilian mobile number with the ninth digit, then as it was written before it; any other
/// number, twice the same. A landline never had one, so `3333-4444` and `93333-4444` stay two
/// numbers.
fn both_writings(phone: &Phone) -> [String; 2] {
    let phone = phone.as_str();
    let before = match phone.as_bytes() {
        [b'+', b'5', b'5', _, _, b'6'..=b'9', ..] if phone.len() == 13 => &phone[5..],
        [b'+', b'5', b'5', _, _, b'9', b'6'..=b'9', ..] if phone.len() == 14 => &phone[6..],
        _ => return [phone.to_string(), phone.to_string()],
    };
    let area = &phone[..5];
    [[area, "9", before].concat(), [area, before].concat()]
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

    /// The confirmed account that proved the invited phone, whichever way either was written.
    async fn account(&self, invited: &Phone) -> Result<Option<DirectoryAccount>, UseCaseError> {
        for phone in both_writings(invited) {
            let account = self.memberships.account_with_phone(&phone).await?;
            if account.is_some() {
                return Ok(account);
            }
        }
        Ok(None)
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
        Ok(registered.map(|registered| both_writings(&registered) != both_writings(invited)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mobile_number_with_or_without_the_ninth_digit_is_the_same() {
        for (register, invited, same) in [
            ("(14) 8888-7777", "(14) 98888-7777", true),
            ("(14) 98888-7777", "(14) 98888-7777", true),
            ("(14) 9888-7777", "(14) 99888-7777", true),
            ("(14) 3333-4444", "(14) 93333-4444", false),
            ("(14) 5555-4444", "(14) 95555-4444", false),
            ("(14) 8888-7777", "(15) 98888-7777", false),
            ("(14) 98888-7777", "(14) 99888-7777", false),
            ("+1 415 966 5555", "+1 415 966 5556", false),
        ] {
            let [one, other] =
                [register, invited].map(|phone| both_writings(&Phone::new(phone).unwrap()));

            assert_eq!(one == other, same, "{register} {invited}");
        }
    }
}
