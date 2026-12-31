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

    /// How many rows of the company the module tells before its files are asked for, a row of more
    /// than 1 KB counting once for each KB; 0 from a module that does not count.
    async fn count_rows(&self, _company_id: Uuid) -> Result<i64, UseCaseError> {
        Ok(0)
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError>;
}
