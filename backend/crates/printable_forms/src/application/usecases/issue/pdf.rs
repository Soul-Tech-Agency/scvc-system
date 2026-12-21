use std::sync::Arc;

use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::pdf_store::{PdfStore, pdf_key};
use crate::application::repositories::issued_form_repository::{IssuedForm, IssuedFormRepository};
use crate::application::usecases::template::{READ, guard};

pub struct GetIssuedPdfRequest {
    pub id: Uuid,
}

#[derive(Debug)]
pub struct GetIssuedPdfResponse {
    pub data: IssuedForm,
    pub pdf: Vec<u8>,
}

pub struct GetIssuedPdfUseCase {
    issued_forms: Arc<dyn IssuedFormRepository>,
    pdfs: Arc<dyn PdfStore>,
}

impl GetIssuedPdfUseCase {
    pub fn new(issued_forms: Arc<dyn IssuedFormRepository>, pdfs: Arc<dyn PdfStore>) -> Self {
        Self { issued_forms, pdfs }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetIssuedPdfRequest,
    ) -> Result<GetIssuedPdfResponse, UseCaseError> {
        guard(actor)?;
        actor.require(READ)?;
        let form = self
            .issued_forms
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("issued_form"))?;
        let pdf = self
            .pdfs
            .get(&pdf_key(form.company_id, form.file_id))
            .await?
            .ok_or_else(|| {
                UseCaseError::from(RepositoryError::Unexpected(Box::new(std::io::Error::other(
                    "stored pdf missing",
                ))))
            })?;
        Ok(GetIssuedPdfResponse { data: form, pdf })
    }
}
