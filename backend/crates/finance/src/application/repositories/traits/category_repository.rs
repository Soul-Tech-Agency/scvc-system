use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::category::Category;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::system_category::SystemCategory;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CategoryTotals {
    pub category_id: Uuid,
    pub due: i64,
    pub done: i64,
    /// #140 A2.6: the live "Não cobrar" settlements in the period (`not_charged`,
    /// `creditor_forgave`), never inside `done`.
    pub not_charged: i64,
    /// ADR 0053 D9: the part of `done` paid with someone else's card and not paid back.
    pub paid_by_other: i64,
    /// The part of `done` settled by an encontro de contas.
    pub encontro_done: i64,
    /// "Estornado": what reversals took back in the period, whole titles included; `due` already
    /// leaves it out, so it is never deducted from it again.
    pub reversed: i64,
}

#[async_trait]
pub trait CategoryRepository: Send + Sync {
    async fn ensure_defaults(
        &self,
        company_id: Uuid,
        defaults: &[Category],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    /// ADR 0025 D4.5: the system category of `category.company_id()` with its key, inserted in its
    /// own small commit when missing (`ON CONFLICT ... DO NOTHING`, a concurrent first one waits on
    /// the unique index), then read back. The action is enqueued only when this call inserted it.
    /// A live category already named so makes it "{name} (sistema)", as `system_beside`.
    async fn ensure_system(
        &self,
        category: &Category,
        action: &ActionPerformed,
    ) -> Result<Category, RepositoryError>;

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Category>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Category>, RepositoryError>;

    async fn system(
        &self,
        company_id: Uuid,
        key: SystemCategory,
    ) -> Result<Option<Category>, RepositoryError>;

    async fn system_keys(&self, company_id: Uuid) -> Result<Vec<SystemCategory>, RepositoryError>;

    async fn by_name(
        &self,
        company_id: Uuid,
        name: &str,
    ) -> Result<Option<Category>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        kind: Option<CategoryKind>,
        hide_payroll: bool,
        page: &PageRequest,
    ) -> Result<Page<Category>, RepositoryError>;

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError>;

    async fn report(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<CategoryTotals>, RepositoryError>;

    /// `report` without the payroll categories, nor what an employee was paid in any other one.
    async fn report_without_payroll(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<CategoryTotals>, RepositoryError>;
}
