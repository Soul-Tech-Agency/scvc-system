use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::tax_rule::{TaxRule, TaxRuleScope};
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;
use crate::enterprise::value_objects::ncm::Ncm;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaxRuleFilter {
    pub operation: Option<FiscalOperation>,
    pub profile_id: Option<Uuid>,
    pub destination: Option<Destination>,
    pub ncm: Option<Ncm>,
}

#[async_trait]
pub trait TaxRuleRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TaxRule>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<TaxRule>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TaxRuleFilter,
        page: &PageRequest,
    ) -> Result<Page<TaxRule>, RepositoryError>;

    async fn of_scope(
        &self,
        company_id: Uuid,
        operation: FiscalOperation,
        profile_id: Uuid,
        destination: Destination,
    ) -> Result<Vec<TaxRule>, RepositoryError>;

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn scope_taken(
        &self,
        company_id: Uuid,
        scope: &TaxRuleScope,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn register(
        &self,
        rule: &TaxRule,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(&self, rule: &TaxRule, action: &ActionPerformed) -> Result<(), RepositoryError>;
}
