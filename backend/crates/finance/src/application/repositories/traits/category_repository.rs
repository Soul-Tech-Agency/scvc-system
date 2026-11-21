use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::Outcome;
use crate::enterprise::entities::Category;
use crate::enterprise::value_objects::{CategoryKind, SystemCategory};

pub(crate) type SeedAction = Box<dyn FnOnce(&[Category]) -> ActionPerformed + Send>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CategoryFilter {
    pub(crate) kind: Option<CategoryKind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CategoryTotals {
    pub(crate) category: Category,
    pub(crate) due: i64,
    pub(crate) done: i64,
}

#[async_trait]
pub(crate) trait CategoryRepository: Send + Sync {
    async fn ensure_defaults(
        &self,
        company_id: Uuid,
        defaults: &[Category],
        action: SeedAction,
    ) -> Result<(), RepositoryError>;
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Category>, RepositoryError>;
    async fn find_system(
        &self,
        company_id: Uuid,
        key: SystemCategory,
    ) -> Result<Option<Category>, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        filter: &CategoryFilter,
        page: &PageRequest,
    ) -> Result<Page<Category>, RepositoryError>;
    async fn register(
        &self,
        category: &Category,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn update(
        &self,
        category: &Category,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn remove(
        &self,
        category: &Category,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn report(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<CategoryTotals>, RepositoryError>;
}
