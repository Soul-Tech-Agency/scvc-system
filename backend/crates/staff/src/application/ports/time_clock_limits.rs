use std::time::Instant;

use uuid::Uuid;

/// One name shown to a member, counted in the limits at `at`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameShown {
    pub member_id: Uuid,
    pub company_id: Uuid,
    pub at: Instant,
}

/// How often the invitation to the time clock may be used, per member (all the companies added
/// up) and per company. Asked only after the permission check.
pub trait TimeClockLimits: Send + Sync {
    fn invite(&self, member_id: Uuid, company_id: Uuid) -> bool;

    fn read_state(&self, member_id: Uuid, company_id: Uuid) -> bool;

    fn show_name(&self, member_id: Uuid, company_id: Uuid) -> Option<NameShown>;

    /// A release was completed: gives the name back to the daily limits.
    fn released(&self, shown: NameShown, employee_id: Uuid, user_id: Uuid);

    /// The employee is linked to `user_id` now: a release of another account was undone, and its
    /// name counts again.
    fn linked(&self, company_id: Uuid, employee_id: Uuid, user_id: Option<Uuid>);
}
