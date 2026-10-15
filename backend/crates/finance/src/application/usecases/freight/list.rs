use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::repositories::traits::freight_repository::FreightFilter;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, page};
use crate::enterprise::entities::freight::Freight;
use crate::enterprise::value_objects::period::DatePeriod;

pub struct ListFreightsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub ticket_id: Option<Uuid>,
    pub carrier_id: Option<Uuid>,
    pub company_pays: Option<bool>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
}

pub struct ListFreightsResponse {
    pub data: Vec<Freight>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListFreightsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListFreightsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListFreightsRequest,
    ) -> Result<ListFreightsResponse, UseCaseError> {
        actor.require("freight:read")?;
        let page = page(request.page, request.per_page)?;
        let filter = FreightFilter {
            ticket_id: request.ticket_id,
            carrier_id: request.carrier_id,
            company_pays: request.company_pays,
            period: DatePeriod::new(request.from, request.to)?,
        };

        let freights = self
            .repositories
            .freights
            .list(actor.company_id(), &filter, &page)
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(freights.items.iter()),
        )
        .await?;

        Ok(ListFreightsResponse {
            meta: PageMeta::new(&page, freights.total),
            data: freights.items,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    fn request(company_pays: Option<bool>) -> ListFreightsRequest {
        ListFreightsRequest {
            page: None,
            per_page: None,
            ticket_id: None,
            carrier_id: None,
            company_pays,
            from: None,
            to: None,
        }
    }

    #[tokio::test]
    async fn filters_by_who_pays() {
        let kit = Kit::new();
        let paid = kit.freight(true);
        kit.freight(false);

        let response = ListFreightsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.member(&["freight:read"]), request(Some(true)))
            .await
            .unwrap();

        assert_eq!(response.data, [paid]);
    }

    #[tokio::test]
    async fn requires_freight_read() {
        let kit = Kit::new();

        assert!(matches!(
            ListFreightsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&[]), request(None))
                .await,
            Err(UseCaseError::Forbidden("freight:read"))
        ));
    }
}
