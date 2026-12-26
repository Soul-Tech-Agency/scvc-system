use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate};
use crate::application::repositories::traits::paid_by_other_repository::{
    OffsetLabel, PaidByOtherRepository,
};
use crate::enterprise::entities::person_card_label::PersonCardLabel;

#[async_trait]
impl PaidByOtherRepository for FakeFinance {
    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PersonCardLabel>, RepositoryError> {
        Ok(self
            .state()
            .person_card_labels
            .iter()
            .find(|label| label.company_id() == company_id && label.id() == id)
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<PersonCardLabel>, RepositoryError> {
        let mut labels: Vec<PersonCardLabel> = self
            .state()
            .person_card_labels
            .iter()
            .filter(|label| label.company_id() == company_id && !label.is_removed())
            .cloned()
            .collect();
        labels.sort_by(|a, b| (a.name(), a.id()).cmp(&(b.name(), b.id())));
        Ok(paginate(labels, page))
    }

    async fn labels_of(
        &self,
        company_id: Uuid,
        offset_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, OffsetLabel>, RepositoryError> {
        let state = self.state();
        Ok(state
            .label_uses
            .iter()
            .filter(|used| used.company_id == company_id && offset_ids.contains(&used.offset_id))
            .filter_map(|used| {
                let label = state
                    .person_card_labels
                    .iter()
                    .find(|label| label.id() == used.label_id)?;
                Some((
                    used.offset_id,
                    OffsetLabel {
                        id: label.id(),
                        name: label.name().to_string(),
                    },
                ))
            })
            .collect())
    }
}
