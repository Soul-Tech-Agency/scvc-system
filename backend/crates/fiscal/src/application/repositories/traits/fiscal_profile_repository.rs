use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use uuid::Uuid;

use crate::enterprise::entities::fiscal_profile::FiscalProfile;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertificateExpiry {
    pub company_id: Uuid,
    pub company_name: String,
    pub expires_at: DateTime<Utc>,
    pub last_warned_days: Option<i16>,
}

pub const COUNTER_LOCKED_CONFLICT: &str = "next_number_locked";
pub const NUMBER_BELOW_HIGHEST_CONFLICT: &str = "number_below_highest";
pub const VOIDING_PENDING_CONFLICT: &str = "voiding_pending";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CounterChanges {
    pub homologation: bool,
    pub production: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CounterLocks {
    pub homologation: bool,
    pub production: bool,
}

#[async_trait]
pub trait FiscalProfileRepository: Send + Sync {
    async fn find(&self, company_id: Uuid) -> Result<Option<FiscalProfile>, RepositoryError>;

    async fn counter_locks(&self, company_id: Uuid) -> Result<CounterLocks, RepositoryError>;

    async fn certificate_expiries(&self) -> Result<Vec<CertificateExpiry>, RepositoryError>;

    /// Refused with `Conflict(VOIDING_PENDING_CONFLICT)`, as [`Self::save_update`] is, when it
    /// would change the address's state while a voiding of the company is sending, checked in
    /// the save's own transaction: the voiding is sent again with the profile's state.
    async fn save(
        &self,
        profile: &FiscalProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    /// Saves an owner's update; a counter it changes is refused with
    /// `Conflict(COUNTER_LOCKED_CONFLICT)` when a note of that environment exists
    /// at save time, and with `Conflict(NUMBER_BELOW_HIGHEST_CONFLICT)` when it is not
    /// above every note of that environment and series, both checked in the save's own
    /// transaction.
    async fn save_update(
        &self,
        profile: &FiscalProfile,
        changes: CounterChanges,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let _ = changes;
        self.save(profile, action).await
    }

    async fn warn(
        &self,
        warned: &CertificateExpiry,
        previous: Option<i16>,
        event: &EventEnvelope,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError>;
}
