use chrono::{DateTime, Duration, Utc};
use shared_kernel::value_objects::Phone;
use uuid::Uuid;

use crate::enterprise::entities::employee::Employee;

const VALID_FOR: Duration = Duration::days(30);

/// The last invitation sent to an employee to punch the clock on his phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeClockInvitation {
    employee_id: Uuid,
    company_id: Uuid,
    phone: Phone,
    invited_by: Uuid,
    invited_at: DateTime<Utc>,
}

impl TimeClockInvitation {
    pub fn new(employee: &Employee, phone: Phone, invited_by: Uuid, now: DateTime<Utc>) -> Self {
        Self::restore(employee.id(), employee.company_id(), phone, invited_by, now)
    }

    pub fn restore(
        employee_id: Uuid,
        company_id: Uuid,
        phone: Phone,
        invited_by: Uuid,
        invited_at: DateTime<Utc>,
    ) -> Self {
        Self {
            employee_id,
            company_id,
            phone,
            invited_by,
            invited_at,
        }
    }

    pub fn employee_id(&self) -> Uuid {
        self.employee_id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn phone(&self) -> &Phone {
        &self.phone
    }

    pub fn invited_by(&self) -> Uuid {
        self.invited_by
    }

    pub fn invited_at(&self) -> DateTime<Utc> {
        self.invited_at
    }

    pub fn is_valid_at(&self, now: DateTime<Utc>) -> bool {
        self.invited_at > Self::valid_since(now)
    }

    /// Invitations made up to this moment are no longer valid at `now`.
    pub fn valid_since(now: DateTime<Utc>) -> DateTime<Utc> {
        now - VALID_FOR
    }
}
