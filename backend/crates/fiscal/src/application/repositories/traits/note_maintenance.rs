use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::value_objects::invoice::FileKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetainedNote {
    pub company_id: Uuid,
    pub invoice_id: Uuid,
    pub issued_on: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineFile {
    pub company_id: Uuid,
    pub invoice_id: Uuid,
    pub kind: FileKind,
    pub size: i64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSnapshot {
    pub invoice_id: Uuid,
    pub access_key: Option<String>,
    pub signed_digest: Option<String>,
    pub direction: String,
    pub active: bool,
}

#[async_trait]
pub trait NoteMaintenance: Send + Sync {
    async fn removed_through(
        &self,
        through: NaiveDate,
        after: Option<(NaiveDate, Uuid)>,
        limit: i64,
    ) -> Result<Vec<RetainedNote>, RepositoryError>;

    async fn purge_retained(
        &self,
        note: &RetainedNote,
        through: NaiveDate,
        action: &ActionPerformed,
    ) -> Result<Vec<String>, RepositoryError>;

    async fn inline_received(
        &self,
        after: Option<(Uuid, FileKind)>,
        limit: i64,
    ) -> Result<Vec<InlineFile>, RepositoryError>;

    async fn inline_content(&self, file: &InlineFile) -> Result<Option<Vec<u8>>, RepositoryError>;

    async fn point_to_bucket(&self, file: &InlineFile, key: &str) -> Result<bool, RepositoryError>;

    async fn publish_snapshots(
        &self,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Option<Uuid>, RepositoryError>;

    async fn by_access_keys(
        &self,
        company_id: Uuid,
        keys: &[String],
    ) -> Result<Vec<NoteSnapshot>, RepositoryError>;
}
