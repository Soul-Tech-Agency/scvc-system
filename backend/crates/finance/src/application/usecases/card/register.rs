use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{CREDIT_CARDS_OFFERED, PERSONAL_FIELDS, bank_account, card_json, refused};
use crate::application::repositories::traits::card_repository::CardView;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::account::NAME_IN_USE;
use crate::application::usecases::{Repositories, conflict, invalid};
use crate::enterprise::entities::card::Card;
use crate::enterprise::value_objects::card_kind::CardKind;

pub struct RegisterCardRequest {
    pub kind: String,
    pub name: String,
    pub brand: String,
    pub last_digits: String,
    pub bank_account_id: Uuid,
}

pub struct RegisterCardResponse {
    pub data: CardView,
}

pub struct RegisterCardUseCase {
    repositories: Repositories,
}

impl RegisterCardUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterCardRequest,
    ) -> Result<RegisterCardResponse, UseCaseError> {
        actor.require("account:create")?;

        if request.kind.parse::<CardKind>()? == CardKind::Credit && !CREDIT_CARDS_OFFERED {
            return Err(invalid("kind", "Tipo de cartão inválido."));
        }
        let card = Card::debit(
            actor.company_id(),
            &request.name,
            &request.brand,
            &request.last_digits,
            request.bank_account_id,
        )?;
        let account = bank_account(
            &self.repositories,
            actor.company_id(),
            card.bank_account_id(),
        )
        .await?;
        if self
            .repositories
            .accounts
            .name_taken(actor.company_id(), card.name(), None)
            .await?
        {
            return Err(conflict("account_name_in_use", NAME_IN_USE));
        }

        let action = ActionPerformed::new(actor, "finance.card.register", "card", card.id())
            .after(card_json(&card))
            .personal_fields(PERSONAL_FIELDS);
        let mut changes = Changes::audited(action);
        changes.cards.push(Stored::New(card.clone()));
        self.repositories
            .unit_of_work
            .commit(changes)
            .await
            .map_err(|error| refused(error.into()))?;

        Ok(RegisterCardResponse {
            data: CardView {
                card,
                bank_account_name: account.name().to_string(),
            },
        })
    }
}
