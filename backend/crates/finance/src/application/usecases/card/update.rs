use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, bank_account, card_json, refused};
use crate::application::repositories::traits::card_repository::CardView;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::account::NAME_IN_USE;
use crate::application::usecases::{Repositories, conflict};

pub struct UpdateCardRequest {
    pub id: Uuid,
    pub version: Option<i64>,
    pub name: Option<String>,
    pub brand: Option<String>,
    pub last_digits: Option<String>,
    pub bank_account_id: Option<Uuid>,
}

pub struct UpdateCardResponse {
    pub data: CardView,
}

pub struct UpdateCardUseCase {
    repositories: Repositories,
}

impl UpdateCardUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateCardRequest,
    ) -> Result<UpdateCardResponse, UseCaseError> {
        actor.require("account:update")?;

        let stored = self
            .repositories
            .cards
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("card"))?;
        if request
            .version
            .is_some_and(|version| version != stored.card.version())
        {
            return Err(UseCaseError::Repository(RepositoryError::Conflict(
                "finance.cards".to_string(),
            )));
        }

        let mut card = stored.card.clone();
        if let Some(name) = &request.name {
            card.rename(name)?;
        }
        if let Some(brand) = &request.brand {
            card.change_brand(brand)?;
        }
        if let Some(last_digits) = &request.last_digits {
            card.change_last_digits(last_digits)?;
        }
        if let Some(account_id) = request.bank_account_id
            && account_id != card.bank_account_id()
        {
            bank_account(&self.repositories, actor.company_id(), account_id).await?;
            card.debit_from(account_id);
        }
        if card.name() != stored.card.name()
            && self
                .repositories
                .accounts
                .name_taken(actor.company_id(), card.name(), Some(card.id()))
                .await?
        {
            return Err(conflict("account_name_in_use", NAME_IN_USE));
        }
        if card == stored.card {
            return Ok(UpdateCardResponse { data: stored });
        }

        let action = ActionPerformed::new(actor, "finance.card.update", "card", card.id())
            .before(card_json(&stored.card))
            .after(card_json(&card))
            .personal_fields(PERSONAL_FIELDS);
        let mut changes = Changes::audited(action);
        changes.cards.push(Stored::Changed(card));
        self.repositories
            .unit_of_work
            .commit(changes)
            .await
            .map_err(|error| refused(error.into()))?;

        let data = self
            .repositories
            .cards
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("card"))?;
        Ok(UpdateCardResponse { data })
    }
}
