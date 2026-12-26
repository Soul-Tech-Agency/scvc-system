use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, label_json};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;

pub struct RemoveCardLabelRequest {
    pub id: Uuid,
}

pub struct RemoveCardLabelUseCase {
    repositories: Repositories,
}

impl RemoveCardLabelUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveCardLabelRequest,
    ) -> Result<(), UseCaseError> {
        actor.require("account:delete")?;
        let stored = self
            .repositories
            .paid_by_other
            .find_any(actor.company_id(), request.id)
            .await?
            .filter(|label| !label.is_removed())
            .ok_or(UseCaseError::NotFound("card_label"))?;
        let mut label = stored.clone();
        label.remove();
        let action =
            ActionPerformed::new(actor, "finance.card_label.remove", "card_label", label.id())
                .before(label_json(&stored))
                .after(label_json(&label))
                .personal_fields(PERSONAL_FIELDS);
        let mut changes = Changes::audited(action);
        changes.paid_by_other.labels.push(Stored::Changed(label));
        self.repositories.unit_of_work.commit(changes).await?;
        Ok(())
    }
}
