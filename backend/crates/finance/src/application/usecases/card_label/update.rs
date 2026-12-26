use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, label_json, name_in_use};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::enterprise::entities::person_card_label::PersonCardLabel;

pub struct UpdateCardLabelRequest {
    pub id: Uuid,
    pub version: Option<i64>,
    pub name: String,
}

pub struct UpdateCardLabelResponse {
    pub data: PersonCardLabel,
}

pub struct UpdateCardLabelUseCase {
    repositories: Repositories,
}

impl UpdateCardLabelUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    /// A removed label is renamed too (ADR 0053 D9): its name still shows in what it paid.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateCardLabelRequest,
    ) -> Result<UpdateCardLabelResponse, UseCaseError> {
        actor.require("account:update")?;
        let find = || {
            self.repositories
                .paid_by_other
                .find_any(actor.company_id(), request.id)
        };
        let stored = find().await?.ok_or(UseCaseError::NotFound("card_label"))?;
        if request
            .version
            .is_some_and(|version| version != stored.version())
        {
            return Err(UseCaseError::Repository(RepositoryError::Conflict(
                "finance.card_labels".to_string(),
            )));
        }
        let mut label = stored.clone();
        label.rename(&request.name)?;
        if label == stored {
            return Ok(UpdateCardLabelResponse { data: stored });
        }
        let action =
            ActionPerformed::new(actor, "finance.card_label.update", "card_label", label.id())
                .before(label_json(&stored))
                .after(label_json(&label))
                .personal_fields(PERSONAL_FIELDS);
        let mut changes = Changes::audited(action);
        changes.paid_by_other.labels.push(Stored::Changed(label));
        self.repositories
            .unit_of_work
            .commit(changes)
            .await
            .map_err(name_in_use)?;
        let data = find().await?.ok_or(UseCaseError::NotFound("card_label"))?;
        Ok(UpdateCardLabelResponse { data })
    }
}
