use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{FreightFilter, FreightRepository};
use crate::enterprise::entities::Freight;

pub(crate) struct ListFreightsRequest {
    pub(crate) ticket_id: Option<Uuid>,
    pub(crate) carrier_id: Option<Uuid>,
    pub(crate) company_pays: Option<bool>,
    pub(crate) from: Option<DateTime<Utc>>,
    pub(crate) to: Option<DateTime<Utc>>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListFreightsResponse {
    pub(crate) data: Vec<Freight>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListFreightsUseCase {
    freight_repository: Arc<dyn FreightRepository>,
}

impl ListFreightsUseCase {
    pub(crate) fn new(freight_repository: Arc<dyn FreightRepository>) -> Self {
        Self { freight_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListFreightsRequest,
    ) -> Result<ListFreightsResponse, UseCaseError> {
        actor.require("freight:read")?;

        let filter = FreightFilter {
            ticket_id: request.ticket_id,
            carrier_id: request.carrier_id,
            company_pays: request.company_pays,
            from: request.from,
            to: request.to,
        };
        let page = self
            .freight_repository
            .list(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListFreightsResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_forbidden, restricted};

    #[tokio::test]
    async fn needs_the_read_permission() {
        let result = ListFreightsUseCase::new(FakeFinance::new())
            .handle(
                &restricted(Uuid::now_v7(), &[]),
                ListFreightsRequest {
                    ticket_id: None,
                    carrier_id: None,
                    company_pays: None,
                    from: None,
                    to: None,
                    page: PageRequest::new(None, None).unwrap(),
                },
            )
            .await;
        assert!(is_forbidden(&result));
    }
}
