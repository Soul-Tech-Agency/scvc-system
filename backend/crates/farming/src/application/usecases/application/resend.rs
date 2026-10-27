use std::collections::HashMap;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ApplicationDeps, ApplicationDetails, application_action, stock_requested};

pub struct ResendApplicationRequest {
    pub id: Uuid,
}

pub struct ResendApplicationResponse {
    pub data: ApplicationDetails,
}

pub struct ResendApplicationUseCase {
    deps: ApplicationDeps,
}

impl ResendApplicationUseCase {
    pub fn new(deps: ApplicationDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ResendApplicationRequest,
    ) -> Result<ResendApplicationResponse, UseCaseError> {
        actor.require("field_application:create")?;
        let company_id = actor.company_id();

        let before = self
            .deps
            .applications
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("application"))?;
        let mut application = before.clone();
        application.resend()?;
        let planting = self
            .deps
            .plantings
            .find(company_id, application.planting_id())
            .await?
            .ok_or(UseCaseError::NotFound("planting"))?;
        let ids: Vec<Uuid> = application
            .items()
            .iter()
            .map(|item| item.product_id())
            .collect();
        let products: HashMap<_, _> = self
            .deps
            .products
            .find(company_id, &ids)
            .await?
            .into_iter()
            .map(|product| (product.id, product))
            .collect();
        self.deps.require_stock(&application, &products).await?;

        let event = stock_requested(actor, &application, planting.harvest_id());
        let action = application_action(actor, "resend", Some(&before), &application);
        self.deps
            .applications
            .save(&application, &action, &[event])
            .await?;

        Ok(ResendApplicationResponse {
            data: self.deps.one(company_id, application).await?,
        })
    }
}
