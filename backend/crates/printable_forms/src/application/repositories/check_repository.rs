use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;
use shared_kernel::RepositoryError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionKey {
    pub company_id: Uuid,
    pub template_id: Uuid,
    pub number: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedKey {
    pub company_id: Uuid,
    pub id: Uuid,
    pub file_sha256: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listed {
    pub versions: Vec<VersionKey>,
    pub issued: Vec<IssuedKey>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredVersion {
    pub layout_revision: i32,
    pub definition: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredIssued {
    pub version: StoredVersion,
    pub field_values: Value,
    pub number: i64,
    pub issued_at: DateTime<Utc>,
    pub file_id: Uuid,
    pub logo_sha256: Option<Vec<u8>>,
}

#[async_trait]
pub trait CheckRepository: Send + Sync {
    async fn list(&self, until: DateTime<Utc>) -> Result<Listed, RepositoryError>;

    async fn version(&self, key: VersionKey) -> Result<Option<StoredVersion>, RepositoryError>;

    async fn issued(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<StoredIssued>, RepositoryError>;
}
