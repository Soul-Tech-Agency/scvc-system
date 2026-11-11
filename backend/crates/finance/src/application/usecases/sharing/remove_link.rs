use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Sharing, both_companies, link_json, other_name, owner_user};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::enterprise::entities::account_offer::AccountOffer;

pub struct RemoveSharingLinkRequest {
    pub id: Uuid,
}

pub struct RemoveSharingLinkUseCase {
    sharing: Sharing,
}

impl RemoveSharingLinkUseCase {
    pub fn new(sharing: Sharing) -> Self {
        Self { sharing }
    }

    /// An owner of either side (AC-21). Soft: the link and its live offers in one commit (link,
    /// then offers); past uses stay. A link of which the active company is not a side, or a removed
    /// one, is 404 after the owner check (D1.5).
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveSharingLinkRequest,
    ) -> Result<(), UseCaseError> {
        let user_id = owner_user(actor)?;
        let repositories = &self.sharing.repositories;
        let mut link = repositories
            .sharing
            .find_link(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("sharing_link"))?;
        let other = link
            .other_side(actor.company_id())
            .ok_or(UseCaseError::NotFound("sharing_link"))?;
        let withdrawn: Vec<Uuid> = repositories
            .sharing
            .live_offers_of_link(link.id())
            .await?
            .iter()
            .map(AccountOffer::id)
            .collect();
        let before = link;
        link.remove(user_id, Utc::now());
        let own_name = other_name(self.sharing.owners.as_ref(), actor.company_id()).await?;
        let other_name = other_name(self.sharing.owners.as_ref(), other).await?;
        let action = |name: &str| {
            let mut after = link_json(&link, name);
            if let Some(fields) = after.as_object_mut() {
                fields.insert("withdrawn_offer_ids".to_string(), json!(withdrawn));
            }
            ActionPerformed::new(
                actor,
                "finance.sharing_link.remove",
                "sharing_link",
                link.id(),
            )
            .before(link_json(&before, name))
            .after(after)
        };
        let changes = Changes {
            actions: both_companies(actor, other, action(&other_name), action(&own_name)),
            sharing_links: vec![Stored::Changed(link)],
            ..Changes::default()
        };
        repositories.unit_of_work.commit(changes).await?;
        Ok(())
    }
}
