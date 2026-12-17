use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::tax_rule::{TaxRule, TaxRuleScope, TaxRuleVersion};
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;
use crate::enterprise::value_objects::ncm::Ncm;

pub const VERSION_IN_USE_CONFLICT: &str = "tax_rule_version_in_use";
pub const LAST_VERSION_CONFLICT: &str = "tax_rule_last_version";
pub const VERSION_DATE_CONFLICT: &str = "tax_rule_versions_date_key";
pub const RULE_GONE: &str = "tax_rule_gone";
pub const VERSION_GONE: &str = "tax_rule_version_gone";
pub const VERSION_STALE_CONFLICT: &str = "fiscal.tax_rule_versions";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaxRuleFilter {
    pub operation: Option<FiscalOperation>,
    pub profile_id: Option<Uuid>,
    pub destination: Option<Destination>,
    pub ncm: Option<Ncm>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VersionChange<'a> {
    Register(&'a TaxRuleVersion),
    Update {
        before: &'a TaxRuleVersion,
        after: &'a TaxRuleVersion,
    },
    Remove {
        before: &'a TaxRuleVersion,
        after: &'a TaxRuleVersion,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VersionEdit<'a> {
    pub before: &'a TaxRuleVersion,
    pub after: &'a TaxRuleVersion,
}

impl<'a> VersionChange<'a> {
    pub fn target(&self) -> &'a TaxRuleVersion {
        match *self {
            VersionChange::Register(version)
            | VersionChange::Update { after: version, .. }
            | VersionChange::Remove { after: version, .. } => version,
        }
    }
}

#[async_trait]
pub trait TaxRuleRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
        on: NaiveDate,
    ) -> Result<Option<TaxRule>, RepositoryError>;

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
        on: NaiveDate,
    ) -> Result<Option<TaxRule>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        on: NaiveDate,
    ) -> Result<Vec<TaxRule>, RepositoryError>;

    async fn find_with_version(
        &self,
        company_id: Uuid,
        version_id: Uuid,
    ) -> Result<Option<TaxRule>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TaxRuleFilter,
        page: &PageRequest,
        on: NaiveDate,
    ) -> Result<Page<TaxRule>, RepositoryError>;

    async fn of_scope(
        &self,
        company_id: Uuid,
        operation: FiscalOperation,
        profile_id: Uuid,
        destination: Destination,
        on: NaiveDate,
    ) -> Result<Vec<TaxRule>, RepositoryError>;

    async fn versions(
        &self,
        company_id: Uuid,
        rule_id: Uuid,
    ) -> Result<Vec<TaxRuleVersion>, RepositoryError>;

    async fn version(
        &self,
        company_id: Uuid,
        rule_id: Uuid,
        version_id: Uuid,
    ) -> Result<Option<TaxRuleVersion>, RepositoryError>;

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

    async fn save(
        &self,
        rule: &TaxRule,
        version: Option<VersionEdit<'_>>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn change_version(
        &self,
        change: VersionChange<'_>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
