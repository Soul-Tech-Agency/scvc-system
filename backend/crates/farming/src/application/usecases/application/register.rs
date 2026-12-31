use std::collections::HashMap;

use chrono::NaiveDate;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once, record_removed};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{
    ApplicationDeps, ApplicationDetails, application_action, brasilia_today, stock_requested,
};
use crate::application::ports::product_catalog::CatalogProduct;
use crate::enterprise::entities::application::{
    Application, NewApplication, NewItem, product_field,
};
use crate::enterprise::value_objects::field_operation::FieldOperation;
use crate::enterprise::value_objects::stock_status::StockStatus;

pub struct RegisterApplicationRequest {
    pub planting_id: Uuid,
    pub started_on: NaiveDate,
    pub ended_on: Option<NaiveDate>,
    pub applied_area_m2: Option<i64>,
    pub area_per_pump_m2: Option<i64>,
    pub operation: Option<FieldOperation>,
    pub machine_id: Option<Uuid>,
    pub notes: Option<String>,
    pub items: Vec<NewItem>,
    pub retry: Option<RequestKey>,
}

pub struct RegisterApplicationResponse {
    pub data: ApplicationDetails,
    /// The application an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterApplicationUseCase {
    deps: ApplicationDeps,
}

impl RegisterApplicationUseCase {
    pub fn new(deps: ApplicationDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterApplicationRequest,
    ) -> Result<RegisterApplicationResponse, UseCaseError> {
        actor.require("field_application:create")?;
        let attempt = request
            .retry
            .clone()
            .map(|retry| Attempt::new(actor, retry))
            .transpose()?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.deps.applications.find_attempt(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(response) => Ok(response),
            Outcome::Replayed(id) => {
                let application = self
                    .deps
                    .applications
                    .find(actor.company_id(), id)
                    .await?
                    .filter(|application| application.stock_status() != StockStatus::Canceled)
                    .ok_or_else(record_removed)?;
                let application = if actor.has("field_application:read") {
                    application
                } else {
                    application.without_stock_answers()
                };
                Ok(RegisterApplicationResponse {
                    data: self.deps.one(actor.company_id(), application).await?,
                    replayed: true,
                })
            }
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterApplicationRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterApplicationResponse, UseCaseError> {
        let company_id = actor.company_id();

        let planting = self
            .deps
            .plantings
            .find(company_id, request.planting_id)
            .await?
            .filter(|planting| !planting.is_removed())
            .ok_or(UseCaseError::NotFound("planting"))?;
        let field = self
            .deps
            .fields
            .find(company_id, planting.field_id())
            .await?
            .ok_or(UseCaseError::NotFound("field"))?;
        let machine = match request.machine_id {
            Some(id) => Some(
                self.deps
                    .machines
                    .find(company_id, id)
                    .await?
                    .ok_or(UseCaseError::NotFound("machine"))?,
            ),
            None => None,
        };
        let application = Application::new(NewApplication {
            planting: &planting,
            field: &field,
            today: brasilia_today(),
            started_on: request.started_on,
            ended_on: request.ended_on,
            applied_area_m2: request.applied_area_m2,
            area_per_pump_m2: request.area_per_pump_m2,
            operation: request.operation,
            machine: machine.as_ref(),
            notes: request.notes.as_deref(),
            items: &request.items,
        })?;

        let ids: Vec<Uuid> = request.items.iter().map(|item| item.product_id).collect();
        let products: HashMap<Uuid, CatalogProduct> = self
            .deps
            .products
            .find(company_id, &ids)
            .await?
            .into_iter()
            .map(|product| (product.id, product))
            .collect();
        for (index, id) in ids.iter().enumerate() {
            let product = products.get(id).ok_or(UseCaseError::NotFound("product"))?;
            if product.is_grain() {
                return Err(DomainError::Invalid {
                    field: product_field(index),
                    message: "Escolha um insumo do estoque da fazenda.".to_string(),
                }
                .into());
            }
        }
        self.deps.require_stock(&application, &products).await?;

        let event = stock_requested(actor, &application, planting.harvest_id());
        let action = application_action(actor, "register", None, &application);
        self.deps
            .applications
            .register(&application, &action, &[event], attempt)
            .await?;

        Ok(RegisterApplicationResponse {
            data: self.deps.one(company_id, application).await?,
            replayed: false,
        })
    }
}
