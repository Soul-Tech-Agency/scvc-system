use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Sharing, both_companies, offer_json, other_name, owner_user};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};

pub struct RemoveAccountOfferRequest {
    pub link_id: Uuid,
    pub account_id: Uuid,
}

pub struct RemoveAccountOfferUseCase {
    sharing: Sharing,
}

impl RemoveAccountOfferUseCase {
    pub fn new(sharing: Sharing) -> Self {
        Self { sharing }
    }

    /// An owner of the account's company (AC-22): withdraws the live offer (soft); new uses stop at
    /// once, past ones stay. No live offer of an own account on a link of the company: 404.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveAccountOfferRequest,
    ) -> Result<(), UseCaseError> {
        let user_id = owner_user(actor)?;
        let company_id = actor.company_id();
        let repositories = &self.sharing.repositories;
        let link = repositories
            .sharing
            .find_link(company_id, request.link_id)
            .await?
            .ok_or(UseCaseError::NotFound("sharing_link"))?;
        let mut offer = repositories
            .sharing
            .live_offer(company_id, link.id(), request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account_offer"))?;
        let account_name = repositories
            .accounts
            .find_any(company_id, offer.account_id())
            .await?
            .map(|account| account.name().to_string())
            .unwrap_or_default();
        let before = offer;
        offer.withdraw(user_id, Utc::now());
        let other = offer.offered_to_company_id();
        let own_name = other_name(self.sharing.owners.as_ref(), company_id).await?;
        let other_name = other_name(self.sharing.owners.as_ref(), other).await?;
        let action = |name: &str, with_account_id: bool| {
            ActionPerformed::new(
                actor,
                "finance.account_offer.remove",
                "account_offer",
                offer.id(),
            )
            .before(offer_json(&before, &account_name, name, with_account_id))
            .after(offer_json(&offer, &account_name, name, with_account_id))
            .personal_fields(["/account_name"])
        };
        let changes = Changes {
            actions: both_companies(
                actor,
                other,
                action(&other_name, true),
                action(&own_name, false),
            ),
            account_offers: vec![Stored::Changed(offer)],
            ..Changes::default()
        };
        repositories.unit_of_work.commit(changes).await?;
        Ok(())
    }
}
