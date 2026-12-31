use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::nfe::ContentDigest;
use uuid::Uuid;

/// Fiscal's note of an access key (ADR 0016 Decision 6, Amendment 5 M8).
#[derive(Debug, Clone)]
pub struct FiscalNoteRef {
    pub invoice_id: Uuid,
    /// `issued` or `received`.
    pub direction: String,
    pub active: bool,
    /// The digest the verifier recomputed for the note's signed `infNFe`, when fiscal kept its
    /// XML and the digest check passed (read a stored value with `ContentDigest::parse`).
    pub content_digest: Option<ContentDigest>,
}

/// The NF-e the company issued through the system for a sale, in production, that the tax office
/// authorized or hasn't answered yet. A test note is none, nor is one typed or imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleNote {
    pub invoice_id: Uuid,
    pub number: String,
    pub processing: bool,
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

    /// The notes of these sales, oldest first (ADR 0037 D11).
    async fn sale_notes(
        &self,
        company_id: Uuid,
        sale_ids: &[Uuid],
    ) -> Result<Vec<SaleNote>, UseCaseError>;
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

    async fn sale_notes(
        &self,
        _company_id: Uuid,
        _sale_ids: &[Uuid],
    ) -> Result<Vec<SaleNote>, UseCaseError> {
        Ok(Vec::new())
    }
}
