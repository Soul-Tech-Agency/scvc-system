use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::issued_form_repository::{
    IssuedFilter, IssuedForm, IssuedFormRepository,
};
use crate::application::usecases::template::{READ, guard};
use crate::enterprise::value_objects::template_kind::TemplateKind;

pub struct ListIssuedFormsRequest {
    pub template_id: Option<Uuid>,
    pub number: Option<i64>,
    pub kind: Option<TemplateKind>,
    pub search: Option<String>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Debug)]
pub struct ListIssuedFormsResponse {
    pub data: Vec<IssuedForm>,
    pub meta: PageMeta,
}

pub struct ListIssuedFormsUseCase {
    issued_forms: Arc<dyn IssuedFormRepository>,
}

impl ListIssuedFormsUseCase {
    pub fn new(issued_forms: Arc<dyn IssuedFormRepository>) -> Self {
        Self { issued_forms }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListIssuedFormsRequest,
    ) -> Result<ListIssuedFormsResponse, UseCaseError> {
        guard(actor)?;
        actor.require(READ)?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let filter = IssuedFilter {
            template_id: request.template_id,
            number: request.number,
            kind: request.kind,
            search: request
                .search
                .map(|search| search.trim().to_string())
                .filter(|search| !search.is_empty()),
        };
        let found = self
            .issued_forms
            .list(actor.company_id(), &filter, &page)
            .await?;
        Ok(ListIssuedFormsResponse {
            data: found.items,
            meta: PageMeta::new(&page, found.total),
        })
    }
}
