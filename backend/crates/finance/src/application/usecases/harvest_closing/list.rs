use std::collections::HashMap;

use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{ClosingView, Known, mark_outdated, view};
use crate::application::repositories::traits::harvest_closing_repository::HarvestClosingFilter;
use crate::application::usecases::{Ports, Repositories, page, parse};

pub struct ListHarvestClosingsRequest {
    pub harvest_id: Option<Uuid>,
    pub status: Option<String>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListHarvestClosingsResponse {
    pub data: Vec<ClosingView>,
    pub meta: PageMeta,
}

pub struct ListHarvestClosingsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListHarvestClosingsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListHarvestClosingsRequest,
    ) -> Result<ListHarvestClosingsResponse, UseCaseError> {
        actor.require("finance_report:read")?;
        let filter = HarvestClosingFilter {
            harvest_id: request.harvest_id,
            status: parse(request.status.as_deref())?,
        };
        let page = page(request.page, request.per_page)?;
        let found = self
            .repositories
            .harvest_closings
            .list(actor.company_id(), &filter, &page)
            .await?;
        let mut data = Vec::with_capacity(found.items.len());
        for closing in found.items {
            data.push(
                view(
                    &self.ports,
                    actor,
                    closing,
                    Known {
                        harvest: None,
                        board_prices: HashMap::new(),
                        scale_codes: None,
                    },
                )
                .await?,
            );
        }
        mark_outdated(&self.ports, actor.company_id(), &mut data).await?;
        Ok(ListHarvestClosingsResponse {
            data,
            meta: PageMeta::new(&page, found.total),
        })
    }
}
