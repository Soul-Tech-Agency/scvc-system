use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompanyFiscalCounts {
    pub profiles: i64,
    pub product_taxes: i64,
    pub tax_profiles: i64,
    pub partner_tax_profiles: i64,
    pub tax_rules: i64,
    pub invoices: i64,
    pub invoice_imports: i64,
    pub invoice_import_idempotency: i64,
    pub write_idempotency: i64,
    pub number_voidings: i64,
}

impl CompanyFiscalCounts {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[async_trait]
pub trait CompanyFiscalRepository: Send + Sync {
    async fn count(&self, company_id: Uuid) -> Result<CompanyFiscalCounts, RepositoryError>;

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError>;
}
