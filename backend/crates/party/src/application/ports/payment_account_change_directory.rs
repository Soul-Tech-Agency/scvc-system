use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{CallerKind, Page, UseCaseError};
use uuid::Uuid;

use crate::enterprise::value_objects::payment_account::method::PaymentMethod;

pub const PAYMENT_ACCOUNT_REGISTER_ACTION: &str = "party.partner_payment_account.register";
pub const PAYMENT_ACCOUNT_UPDATE_ACTION: &str = "party.partner_payment_account.update";

/// What one author did to a partner's payment account: his newest change, and whether he added it.
/// It never carries the key, the account or the holder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentAccountChange {
    pub account_id: Uuid,
    pub partner_id: Uuid,
    pub method: PaymentMethod,
    pub added: bool,
    pub changed_by: CallerKind,
    pub changed_at: DateTime<Utc>,
}

#[async_trait]
pub trait PaymentAccountChangeDirectory: Send + Sync {
    /// The company's changes since `since`, one for each account and author, the newest `limit`
    /// first, and how many there are in all. An account that only stopped being the primary, because another became it, is no change.
    async fn changed_since(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
        limit: usize,
    ) -> Result<Page<PaymentAccountChange>, UseCaseError>;
}
