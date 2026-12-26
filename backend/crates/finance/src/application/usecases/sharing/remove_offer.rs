use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Sharing, owner_user, withdraw};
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
        let offer = repositories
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
        let (offer, actions) = withdraw(
            self.sharing.owners.as_ref(),
            actor,
            user_id,
            &account_name,
            offer,
        )
        .await?;
        let changes = Changes {
            actions,
            account_offers: vec![Stored::Changed(offer)],
            ..Changes::default()
        };
        repositories.unit_of_work.commit(changes).await?;
        Ok(())
    }
}
