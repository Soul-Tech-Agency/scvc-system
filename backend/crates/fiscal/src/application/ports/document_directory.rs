use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::nfe::AccessKey;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachedTitle {
    pub id: Uuid,
    pub description: String,
    pub payroll: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachedDocument {
    pub access_key: AccessKey,
    pub titles: Vec<AttachedTitle>,
    pub xml_sha256: Option<String>,
    pub signed_digest: Option<String>,
}

#[async_trait]
pub trait DocumentDirectory: Send + Sync {
    async fn by_access_key(
        &self,
        company_id: Uuid,
        keys: &[AccessKey],
    ) -> Result<Vec<AttachedDocument>, UseCaseError>;
}
