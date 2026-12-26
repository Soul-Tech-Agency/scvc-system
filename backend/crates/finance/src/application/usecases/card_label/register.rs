use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, key_reused, once};
use shared_kernel::{Actor, UseCaseError};

use super::{PERSONAL_FIELDS, label_json, name_in_use};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::card::CREDIT_CARDS_OFFERED;
use crate::application::usecases::{Repositories, attempt_of, record_removed, rule};
use crate::enterprise::entities::person_card_label::PersonCardLabel;

pub struct RegisterCardLabelRequest {
    pub name: String,
    pub retry: Option<RequestKey>,
}

pub struct RegisterCardLabelResponse {
    pub data: PersonCardLabel,
    /// The label an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterCardLabelUseCase {
    repositories: Repositories,
    offered: bool,
}

impl RegisterCardLabelUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self {
            repositories,
            offered: CREDIT_CARDS_OFFERED,
        }
    }

    #[cfg(test)]
    pub fn offering_credit(mut self) -> Self {
        self.offered = true;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterCardLabelRequest,
    ) -> Result<RegisterCardLabelResponse, UseCaseError> {
        actor.require("account:create")?;
        if !self.offered {
            return Err(rule(
                "credit_cards_not_offered",
                "O cartão de crédito ainda não está disponível no sistema.",
            ));
        }
        let attempt = attempt_of(actor, request.retry.as_ref())?;
        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        let id = match outcome {
            Outcome::Saved(data) => {
                return Ok(RegisterCardLabelResponse {
                    data,
                    replayed: false,
                });
            }
            Outcome::Replayed(id) => id,
        };
        let data = self
            .repositories
            .paid_by_other
            .find_any(actor.company_id(), id)
            .await?
            .filter(|label| !label.is_removed())
            .ok_or_else(record_removed)?;
        if data.version() != 0 && !actor.has("account:read") {
            return Err(key_reused());
        }
        Ok(RegisterCardLabelResponse {
            data,
            replayed: true,
        })
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterCardLabelRequest,
        attempt: Option<&Attempt>,
    ) -> Result<PersonCardLabel, UseCaseError> {
        let label = PersonCardLabel::new(actor.company_id(), &request.name)?;
        let action = ActionPerformed::new(
            actor,
            "finance.card_label.register",
            "card_label",
            label.id(),
        )
        .after(label_json(&label))
        .personal_fields(PERSONAL_FIELDS);
        let mut changes = Changes::audited(action);
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), label.id()));
        changes
            .paid_by_other
            .labels
            .push(Stored::New(label.clone()));
        self.repositories
            .unit_of_work
            .commit(changes)
            .await
            .map_err(name_in_use)?;
        Ok(label)
    }
}
