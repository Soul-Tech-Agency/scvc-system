use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{bill_touches, bills_of, card_of_entry, check_unpaid, entry_json};
use crate::application::repositories::traits::credit_card_repository::{CardMove, EntryView};
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::document::sees_payroll;
use crate::application::usecases::{Repositories, period_lock};
use crate::enterprise::value_objects::card_entry_kind::CardEntryKind;

pub struct MoveCardEntryRequest {
    pub id: Uuid,
    /// How many bills away from the ones the rule gives, and not from where it is now: the same
    /// request twice moves it once.
    pub shift: i16,
}

pub struct MoveCardEntryResponse {
    pub data: EntryView,
}

pub struct MoveCardEntryUseCase {
    repositories: Repositories,
}

impl MoveCardEntryUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: MoveCardEntryRequest,
    ) -> Result<MoveCardEntryResponse, UseCaseError> {
        actor.require("settlement:update")?;

        let company_id = actor.company_id();
        let view = self
            .find(company_id, request.id)
            .await?
            .filter(|view| !view.payroll || sees_payroll(actor))
            .ok_or(UseCaseError::NotFound("card_entry"))?;
        let before = view.entry.clone();
        let mut after = before.clone();
        if !after.move_to(request.shift)? {
            return Ok(MoveCardEntryResponse { data: view });
        }
        check_unpaid(&self.repositories, &before).await?;
        let (lock, card) = card_of_entry(&self.repositories, company_id, before.card_id).await?;

        let action = ActionPerformed::new(actor, "finance.card_entry.move", "card_entry", after.id)
            .before(json!({ "entry": entry_json(&before) }))
            .after(json!({ "entry": entry_json(&after) }));
        let mut changes = Changes::audited(action);
        changes.periods.extend(bill_touches(&card, &before));
        changes.periods.extend(bill_touches(&card, &after));
        changes.credit.locks.push(lock);
        changes.credit.bills = bills_of(&card, after.installments.iter().map(|part| part.month));
        changes.credit.moves.push(CardMove { before, after });
        period_lock::commit(&self.repositories, changes).await?;

        let data = self
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("card_entry"))?;
        Ok(MoveCardEntryResponse { data })
    }

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<EntryView>, UseCaseError> {
        Ok(self
            .repositories
            .credit_cards
            .entry(company_id, id)
            .await?
            .filter(|view| {
                matches!(
                    view.entry.kind,
                    CardEntryKind::Purchase | CardEntryKind::Charge | CardEntryKind::Credit
                )
            }))
    }
}
