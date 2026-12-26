use shared_kernel::{Actor, PageMeta, UseCaseError};

use crate::application::usecases::{Repositories, page};
use crate::enterprise::entities::person_card_label::PersonCardLabel;

pub struct ListCardLabelsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListCardLabelsResponse {
    pub data: Vec<PersonCardLabel>,
    pub meta: PageMeta,
}

pub struct ListCardLabelsUseCase {
    repositories: Repositories,
}

impl ListCardLabelsUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListCardLabelsRequest,
    ) -> Result<ListCardLabelsResponse, UseCaseError> {
        actor.require("account:read")?;
        let page = page(request.page, request.per_page)?;
        let labels = self
            .repositories
            .paid_by_other
            .list(actor.company_id(), &page)
            .await?;
        Ok(ListCardLabelsResponse {
            meta: PageMeta::new(&page, labels.total),
            data: labels.items,
        })
    }
}
