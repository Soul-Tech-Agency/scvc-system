use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    Sharing, SharingLinkView, already_offered, both_companies, offer_error, offer_json, other_name,
    owner_not_shared, owner_user, view_of,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::enterprise::entities::account_offer::AccountOffer;

pub struct RegisterAccountOfferRequest {
    pub link_id: Uuid,
    pub account_id: Uuid,
}

pub struct RegisterAccountOfferUseCase {
    sharing: Sharing,
}

impl RegisterAccountOfferUseCase {
    pub fn new(sharing: Sharing) -> Self {
        Self { sharing }
    }

    /// An owner of the account's company (AC-9). Order: 403 owner, 404 link (not a side, or
    /// removed), 404 account (not the active company's, or removed), 422 `link_owner_not_shared`
    /// (D1.1), 409 `account_already_offered`. The target is the link's other side, computed again
    /// in SQL from the link at the insert (D1.5, Delta 3a T6).
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterAccountOfferRequest,
    ) -> Result<SharingLinkView, UseCaseError> {
        let user_id = owner_user(actor)?;
        let company_id = actor.company_id();
        let repositories = &self.sharing.repositories;
        let link = repositories
            .sharing
            .find_link(company_id, request.link_id)
            .await?
            .ok_or(UseCaseError::NotFound("sharing_link"))?;
        let account = repositories
            .accounts
            .find(company_id, request.account_id)
            .await?
            .filter(|account| !account.is_removed())
            .ok_or(UseCaseError::NotFound("account"))?;
        let offer = AccountOffer::new(&link, company_id, account.id(), user_id, Utc::now())?;
        let other = offer.offered_to_company_id();
        if !self
            .sharing
            .owners
            .share_an_owner(company_id, other)
            .await?
        {
            return Err(owner_not_shared());
        }
        if repositories
            .sharing
            .live_offer(company_id, link.id(), account.id())
            .await?
            .is_some()
        {
            return Err(already_offered());
        }
        let own_name = other_name(self.sharing.owners.as_ref(), company_id).await?;
        let other_name = other_name(self.sharing.owners.as_ref(), other).await?;
        let action = |name: &str, with_account_id: bool| {
            ActionPerformed::new(
                actor,
                "finance.account_offer.create",
                "account_offer",
                offer.id(),
            )
            .after(offer_json(&offer, account.name(), name, with_account_id))
            .personal_fields(["/account_name"])
        };
        let changes = Changes {
            actions: both_companies(
                actor,
                other,
                action(&other_name, true),
                action(&own_name, false),
            ),
            account_offers: vec![Stored::New(offer)],
            ..Changes::default()
        };
        repositories
            .unit_of_work
            .commit(changes)
            .await
            .map_err(offer_error)?;
        view_of(&self.sharing, company_id, link).await
    }
}
