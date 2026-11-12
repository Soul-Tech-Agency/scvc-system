use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::enterprise::entities::account_offer::AccountOffer;
use crate::enterprise::entities::sharing_link::SharingLink;

/// The conflict name a commit answers when an offer's link is no longer live, or the active company
/// is not one of its sides, or the account is not the active company's live account (the offer's
/// INSERT ... SELECT wrote no row, or the account FK refused it).
pub const OFFER_TARGET_GONE: &str = "finance.account_offers.target";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedOffer {
    pub offer: AccountOffer,
    pub account_name: String,
}

/// Reads of sharing links and account offers (ADR 0025 Decision 1). Every read is scoped by the
/// active company: links by a side, offers by the account's company or the target company.
#[async_trait]
pub trait SharingRepository: Send + Sync {
    /// The live link with that id of which the company is a side.
    async fn find_link(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<SharingLink>, RepositoryError>;

    async fn live_link_between(&self, one: Uuid, other: Uuid) -> Result<bool, RepositoryError>;

    /// The company's live links, `created_at` DESC, `id` DESC.
    async fn links(&self, company_id: Uuid) -> Result<Vec<SharingLink>, RepositoryError>;

    /// The live offers on those links where the company is the account's or the target company,
    /// with the account's name, ordered by the account's name. An offer of a removed account is
    /// left out: a removed account is no longer offered (ADR 0025 Decision 3, step 3).
    async fn offers_on(
        &self,
        company_id: Uuid,
        link_ids: &[Uuid],
    ) -> Result<Vec<NamedOffer>, RepositoryError>;

    /// The live offers to the company on live links, with the account's name; an offer of a
    /// removed account is left out.
    async fn offers_to(&self, company_id: Uuid) -> Result<Vec<NamedOffer>, RepositoryError>;

    /// The live offer of the company's own account on the link, the account removed or not, so its
    /// owner can still withdraw it.
    async fn live_offer(
        &self,
        account_company_id: Uuid,
        link_id: Uuid,
        account_id: Uuid,
    ) -> Result<Option<AccountOffer>, RepositoryError>;

    /// The live offers on the link (to withdraw them with it). No company filter: call it only
    /// with a link already found by `find_link` for the active company.
    async fn live_offers_of_link(
        &self,
        link_id: Uuid,
    ) -> Result<Vec<AccountOffer>, RepositoryError>;
}
