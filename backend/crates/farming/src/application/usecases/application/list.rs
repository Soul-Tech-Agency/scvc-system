use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{ApplicationDeps, ApplicationDetails};
use crate::application::repositories::traits::application_repository::ApplicationFilter;
use crate::application::usecases::page_request;
use crate::enterprise::value_objects::stock_status::StockStatus;

pub struct ListApplicationsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub planting_id: Option<Uuid>,
    pub field_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub property_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub stock_status: Option<StockStatus>,
    pub started_from: Option<NaiveDate>,
    pub started_to: Option<NaiveDate>,
}

pub struct ListApplicationsResponse {
    pub data: Vec<ApplicationDetails>,
    pub meta: PageMeta,
}

pub struct ListApplicationsUseCase {
    deps: ApplicationDeps,
}

impl ListApplicationsUseCase {
    pub fn new(deps: ApplicationDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListApplicationsRequest,
    ) -> Result<ListApplicationsResponse, UseCaseError> {
        actor.require("field_application:read")?;
        let page = page_request(request.page, request.per_page)?;
        if let (Some(from), Some(to)) = (request.started_from, request.started_to)
            && to < from
        {
            return Err(DomainError::Invalid {
                field: "started_to",
                message: "A data final não pode ser antes da inicial.".to_string(),
            }
            .into());
        }

        let found = self
            .deps
            .applications
            .list(
                actor.company_id(),
                &ApplicationFilter {
                    planting_id: request.planting_id,
                    field_id: request.field_id,
                    harvest_id: request.harvest_id,
                    property_id: request.property_id,
                    product_id: request.product_id,
                    stock_status: request.stock_status,
                    started_from: request.started_from,
                    started_to: request.started_to,
                },
                &page,
            )
            .await?;

        Ok(ListApplicationsResponse {
            meta: PageMeta::new(&page, found.total),
            data: self.deps.details(actor.company_id(), found.items).await?,
        })
    }
}
