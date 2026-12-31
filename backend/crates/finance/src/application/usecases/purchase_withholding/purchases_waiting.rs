use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::purchase_withholding_repository::WaitingPurchase;
use crate::application::usecases::{LabelIds, Labels, Ports, Repositories, load_labels, page};

pub struct ListPurchasesWaitingRequest {
    pub title_id: Uuid,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListPurchasesWaitingResponse {
    pub data: Vec<WaitingPurchase>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListPurchasesWaitingUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListPurchasesWaitingUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    /// Empty for a guide the company doesn't have or that nothing waits in: a guide may leave the
    /// list between one reading and the next.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPurchasesWaitingRequest,
    ) -> Result<ListPurchasesWaitingResponse, UseCaseError> {
        actor.require("purchase:read")?;
        let page = page(request.page, request.per_page)?;
        let listed = self
            .repositories
            .purchase_withholdings
            .purchases_waiting_for_note(actor.company_id(), request.title_id, &page)
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            LabelIds {
                partners: listed.items.iter().map(|row| row.producer_id).collect(),
                products: listed.items.iter().map(|row| row.product_id).collect(),
                ..LabelIds::default()
            },
        )
        .await?;

        Ok(ListPurchasesWaitingResponse {
            meta: PageMeta::new(&page, listed.total),
            data: listed.items,
            labels,
        })
    }
}
