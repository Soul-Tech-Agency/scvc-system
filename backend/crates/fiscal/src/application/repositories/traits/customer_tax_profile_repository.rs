use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::customer_tax_profile::CustomerTaxProfile;
use crate::enterprise::value_objects::system_tax_profile::SystemTaxProfile;

#[async_trait]
pub trait CustomerTaxProfileRepository: Send + Sync {
    async fn system_keys(&self, company_id: Uuid)
    -> Result<Vec<SystemTaxProfile>, RepositoryError>;

    async fn register_defaults(
        &self,
        profiles: &[CustomerTaxProfile],
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError>;

    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CustomerTaxProfile>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<CustomerTaxProfile>, RepositoryError>;

    async fn system(
        &self,
        company_id: Uuid,
        key: SystemTaxProfile,
    ) -> Result<Option<CustomerTaxProfile>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<CustomerTaxProfile>, RepositoryError>;

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError>;

    async fn register(
        &self,
        profile: &CustomerTaxProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        profile: &CustomerTaxProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
