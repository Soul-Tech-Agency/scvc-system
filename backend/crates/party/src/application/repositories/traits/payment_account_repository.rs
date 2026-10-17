use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::partner_payment_account::PartnerPaymentAccount;

#[async_trait]
pub trait PaymentAccountRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PartnerPaymentAccount>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<PartnerPaymentAccount>, RepositoryError>;

    async fn list_all(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<Vec<PartnerPaymentAccount>, RepositoryError>;

    async fn register(
        &self,
        account: &PartnerPaymentAccount,
        unmark: Option<Uuid>,
        actions: &[ActionPerformed],
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        account: &PartnerPaymentAccount,
        unmark: Option<Uuid>,
        actions: &[ActionPerformed],
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;
}
