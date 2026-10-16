use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::export::ExportEntry;
use uuid::Uuid;

pub const FIRST_PAGE: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExportBatch {
    pub entries: Vec<ExportEntry>,
    pub has_more: bool,
}

impl ExportBatch {
    pub fn last(entries: Vec<ExportEntry>) -> Self {
        Self {
            entries,
            has_more: false,
        }
    }
}

#[async_trait]
pub trait CompanyDataSource: Send + Sync {
    fn folder(&self) -> &'static str;

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError>;
}
