use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum PartitionedTable {
    RequestRecords,
    ChangeRecords,
}

impl PartitionedTable {
    pub(crate) const ALL: [Self; 2] = [Self::RequestRecords, Self::ChangeRecords];

    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::RequestRecords => "request_records",
            Self::ChangeRecords => "change_records",
        }
    }

    pub(crate) fn partition_name(&self, month: NaiveDate) -> String {
        format!("{}_{}", self.as_str(), month.format("%Y_%m"))
    }
}

#[async_trait]
pub(crate) trait PartitionRepository: Send + Sync {
    async fn existing(&self) -> Result<Vec<String>, RepositoryError>;

    async fn create(
        &self,
        table: PartitionedTable,
        month: NaiveDate,
    ) -> Result<(), RepositoryError>;
}
