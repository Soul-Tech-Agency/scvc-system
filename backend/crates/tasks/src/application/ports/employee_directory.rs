use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentEmployee {
    pub partner_id: Uuid,
    pub user_id: Option<Uuid>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmployeePerson {
    pub name: Option<String>,
    pub current: bool,
    pub user_id: Option<Uuid>,
}

#[async_trait]
pub trait EmployeeDirectory: Send + Sync {
    async fn current(
        &self,
        company_id: Uuid,
        today: NaiveDate,
    ) -> Result<Vec<CurrentEmployee>, UseCaseError>;

    async fn people(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        today: NaiveDate,
    ) -> Result<HashMap<Uuid, EmployeePerson>, UseCaseError>;

    async fn partners_of_users(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
        today: NaiveDate,
    ) -> Result<HashMap<Uuid, Uuid>, UseCaseError>;
}
