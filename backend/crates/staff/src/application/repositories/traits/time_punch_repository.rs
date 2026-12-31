use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Stored};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::time_punch::TimePunch;
use crate::enterprise::entities::time_punch_adjustment::TimePunchAdjustment;
use crate::enterprise::value_objects::month::Month;

pub const PUNCHES_CHANGED: &str = "staff.time_punches.last";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PunchFilter {
    pub employee_id: Option<Uuid>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub adjusted: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidSpan {
    pub first: DateTime<Utc>,
    pub last: DateTime<Utc>,
}

/// An adjustment someone made to a punch of his own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnAdjustment {
    pub adjustment: TimePunchAdjustment,
    pub punched_at: DateTime<Utc>,
}

/// The most own adjustments or closings one read answers.
pub const OWN_CHANGES_MAX: usize = 100;

#[async_trait]
pub trait TimePunchRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TimePunch>, RepositoryError>;

    async fn has_punches(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<bool, RepositoryError>;

    async fn valid_span(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Option<ValidSpan>, RepositoryError>;

    async fn last_valid(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Option<Uuid>, RepositoryError>;

    /// When the oldest punch whose picked role the office hasn't checked was made, removed
    /// employees left out.
    async fn oldest_role_to_check(
        &self,
        company_id: Uuid,
    ) -> Result<Option<DateTime<Utc>>, RepositoryError>;

    async fn for_pairing(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
        from: DateTime<Utc>,
        to: Option<DateTime<Utc>>,
    ) -> Result<Vec<TimePunch>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PunchFilter,
        page: &PageRequest,
    ) -> Result<Page<TimePunch>, RepositoryError>;

    async fn adjustments(
        &self,
        company_id: Uuid,
        punch_ids: &[Uuid],
    ) -> Result<Vec<TimePunchAdjustment>, RepositoryError>;

    /// Those since `since` made by the user linked to the punch's employee, newest first.
    async fn own_adjustments(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<OwnAdjustment>, RepositoryError>;

    async fn register(
        &self,
        punch: &TimePunch,
        adjustment: Option<&TimePunchAdjustment>,
        closed_months: Option<&[Month]>,
        last_punch: Option<Option<Uuid>>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    /// `register`, claiming the attempt first.
    async fn register_attempt(
        &self,
        punch: &TimePunch,
        adjustment: Option<&TimePunchAdjustment>,
        closed_months: Option<&[Month]>,
        last_punch: Option<Option<Uuid>>,
        action: &ActionPerformed,
        attempt: &Attempt,
    ) -> Result<(), RepositoryError>;

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError>;

    async fn save(
        &self,
        punch: &TimePunch,
        adjustment: Option<&TimePunchAdjustment>,
        closed_months: &[Month],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
