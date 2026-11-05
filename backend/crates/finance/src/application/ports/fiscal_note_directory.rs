use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// Fiscal's note of an access key (ADR 0016 Decision 6, Amendment 5 M8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiscalNoteRef {
    pub invoice_id: Uuid,
    /// `issued` or `received`.
    pub direction: String,
    pub active: bool,
    /// The `DigestValue` of the note's signed `infNFe`, when fiscal kept its XML.
    pub signed_digest: Option<String>,
}

/// The read port finance calls on save of a nota fiscal with a key; `app` implements it over a
/// fiscal public query (ADR 0016 slice S3).
#[async_trait]
pub trait FiscalNoteDirectory: Send + Sync {
    async fn by_access_key(
        &self,
        company_id: Uuid,
        access_key: &str,
    ) -> Result<Option<FiscalNoteRef>, UseCaseError>;
}

/// No fiscal note is ever found: the default until `app` hands in the fiscal adapter.
pub struct NoFiscalNotes;

#[async_trait]
impl FiscalNoteDirectory for NoFiscalNotes {
    async fn by_access_key(
        &self,
        _company_id: Uuid,
        _access_key: &str,
    ) -> Result<Option<FiscalNoteRef>, UseCaseError> {
        Ok(None)
    }
}
