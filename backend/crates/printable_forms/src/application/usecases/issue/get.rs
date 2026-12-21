use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::issued_form_repository::{IssuedForm, IssuedFormRepository};
use crate::application::usecases::template::{READ, guard};

pub struct GetIssuedFormRequest {
    pub id: Uuid,
}

#[derive(Debug)]
pub struct GetIssuedFormResponse {
    pub data: IssuedForm,
}

pub struct GetIssuedFormUseCase {
    issued_forms: Arc<dyn IssuedFormRepository>,
}

impl GetIssuedFormUseCase {
    pub fn new(issued_forms: Arc<dyn IssuedFormRepository>) -> Self {
        Self { issued_forms }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetIssuedFormRequest,
    ) -> Result<GetIssuedFormResponse, UseCaseError> {
        guard(actor)?;
        actor.require(READ)?;
        let form = self
            .issued_forms
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("issued_form"))?;
        Ok(GetIssuedFormResponse { data: form })
    }
}
