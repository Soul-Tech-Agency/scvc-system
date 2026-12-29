use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, card_json, credit_lock};
use crate::application::repositories::traits::credit_card_repository::CreditCardLock;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::account::check_closed_months;
use crate::application::usecases::{Repositories, rule};

pub struct RemoveCardRequest {
    pub id: Uuid,
    pub confirm_closed_months: bool,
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

        let view = self
            .repositories
            .cards
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("card"))?;
        let stored = &view.card;
        let mut card = stored.clone();
        card.remove();

        let action = ActionPerformed::new(actor, "finance.card.remove", "card", card.id())
            .before(card_json(stored))
            .after(card_json(&card))
            .personal_fields(PERSONAL_FIELDS);
        let mut changes = Changes::audited(action);
        changes.cards.push(Stored::Changed(card));
        if let Some(credit) = &view.credit {
            let owed = self
                .repositories
                .credit_cards
                .figures(actor.company_id(), stored.id())
                .await?
                .iter()
                .any(|bill| bill.open_amount > 0);
            if owed || credit.balance != 0 {
                return Err(rule(
                    "card_has_balance",
                    "O cartão ainda tem valor em fatura. Quite as faturas antes de remover.",
                ));
            }
            let account_view = self
                .repositories
                .accounts
                .view(actor.company_id(), credit.card.account_id())
                .await?
                .ok_or(UseCaseError::NotFound("card"))?;
            changes.closed_months_confirmed = check_closed_months(
                actor,
                account_view.close.last_closed_month,
                request.confirm_closed_months,
            )?;
            let mut account = account_view.account;
            account.remove();
            changes.accounts.push(Stored::Changed(account));
            changes.credit.locks.push(CreditCardLock {
                nothing_owed: true,
                ..credit_lock(&view)
            });
        }
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(())
    }
}
