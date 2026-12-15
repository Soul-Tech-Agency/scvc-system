use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::enterprise::entities::partner_document::PartnerDocument;

#[async_trait]
pub trait PartnerDocumentRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PartnerDocument>, RepositoryError>;

    async fn list_by_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<Vec<PartnerDocument>, RepositoryError>;
}
