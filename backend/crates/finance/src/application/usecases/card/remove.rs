use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, card_json};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;

pub struct RemoveCardRequest {
    pub id: Uuid,
}

pub struct RemoveCardUseCase {
    repositories: Repositories,
}

impl RemoveCardUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveCardRequest,
    ) -> Result<(), UseCaseError> {
        actor.require("account:delete")?;

        let stored = self
            .repositories
            .cards
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("card"))?
            .card;
        let mut card = stored.clone();
        card.remove();

        let action = ActionPerformed::new(actor, "finance.card.remove", "card", card.id())
            .before(card_json(&stored))
            .after(card_json(&card))
            .personal_fields(PERSONAL_FIELDS);
        let mut changes = Changes::audited(action);
        changes.cards.push(Stored::Changed(card));
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(())
    }
}
