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

#[async_trait]
pub trait FiscalProfileRepository: Send + Sync {
    async fn find(&self, company_id: Uuid) -> Result<Option<FiscalProfile>, RepositoryError>;

    async fn certificate_expiries(&self) -> Result<Vec<CertificateExpiry>, RepositoryError>;

    async fn save(
        &self,
        profile: &FiscalProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn warn(
        &self,
        warned: &CertificateExpiry,
        previous: Option<i16>,
        event: &EventEnvelope,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError>;
}
