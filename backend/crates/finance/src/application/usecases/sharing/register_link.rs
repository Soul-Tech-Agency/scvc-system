use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    Sharing, SharingLinkView, both_companies, link_error, link_exists, link_json, other_name,
    owner_user, view_of,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::enterprise::entities::sharing_link::SharingLink;

pub struct RegisterSharingLinkRequest {
    pub company_id: Uuid,
}

pub struct RegisterSharingLinkUseCase {
    sharing: Sharing,
}

impl RegisterSharingLinkUseCase {
    pub fn new(sharing: Sharing) -> Self {
        Self { sharing }
    }

    /// Order (ADR 0025 D1.5, binding): a user, an owner here, an owner of `company_id` (the same
    /// 403 for "not an owner", "not a member" and "no such company"), the company itself (422),
    /// then a live link of the pair (409). So the 409 is reached only by an owner of both.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterSharingLinkRequest,
    ) -> Result<SharingLinkView, UseCaseError> {
        let user_id = owner_user(actor)?;
        if !self
            .sharing
            .owners
            .is_owner(request.company_id, user_id)
            .await?
        {
            return Err(UseCaseError::Forbidden("owner"));
        }
        let link = SharingLink::new(actor.company_id(), request.company_id, user_id, Utc::now())?;
        if self
            .sharing
            .repositories
            .sharing
            .live_link_between(link.low_company_id(), link.high_company_id())
            .await?
        {
            return Err(link_exists());
        }
        let own_name = other_name(self.sharing.owners.as_ref(), actor.company_id()).await?;
        let other_name = other_name(self.sharing.owners.as_ref(), request.company_id).await?;
        let action = |name: &str| {
            ActionPerformed::new(
                actor,
                "finance.sharing_link.create",
                "sharing_link",
                link.id(),
            )
            .after(link_json(&link, name))
        };
        let changes = Changes {
            actions: both_companies(
                actor,
                request.company_id,
                action(&other_name),
                action(&own_name),
            ),
            sharing_links: vec![Stored::New(link)],
            ..Changes::default()
        };
        self.sharing
            .repositories
            .unit_of_work
            .commit(changes)
            .await
            .map_err(link_error)?;
        view_of(&self.sharing, actor.company_id(), link).await
    }
}
