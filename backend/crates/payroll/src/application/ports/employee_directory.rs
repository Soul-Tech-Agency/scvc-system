use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryEmployee {
    pub id: Uuid,
    pub partner_id: Uuid,
    pub registered: bool,
    pub job_title: String,
    pub admitted_on: NaiveDate,
    pub terminated_on: Option<NaiveDate>,
    pub cost_center_id: Option<Uuid>,
}

impl DirectoryEmployee {
    pub fn active_on(&self, first: NaiveDate, last: NaiveDate) -> bool {
        self.admitted_on <= last && self.terminated_on.is_none_or(|end| end >= first)
    }
}

#[async_trait]
pub trait EmployeeDirectory: Send + Sync {
    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<DirectoryEmployee>, UseCaseError>;

    async fn all(&self, company_id: Uuid) -> Result<Vec<DirectoryEmployee>, UseCaseError>;

    async fn count_with_cost_center(
        &self,
        company_id: Uuid,
        cost_center_id: Uuid,
    ) -> Result<i64, UseCaseError>;
}
