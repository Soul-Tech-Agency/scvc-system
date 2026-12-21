use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::issued_form_repository::{
    IssuedFilter, IssuedForm, IssuedFormRepository,
};
use crate::application::usecases::template::list::check_search;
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
        check_search(request.search.as_deref())?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::issued_form_repository::FakeIssuedFormRepository;
    use crate::application::repositories::fakes::template_repository::FakeTemplateRepository;
    use crate::application::usecases::issue::testing::issuing;
    use crate::application::usecases::template::testing::{assistant, issuer};

    fn request() -> ListIssuedFormsRequest {
        ListIssuedFormsRequest {
            template_id: None,
            number: None,
            kind: None,
            search: None,
            page: None,
            per_page: None,
        }
    }

    #[tokio::test]
    async fn refuses_a_search_over_two_hundred_characters() {
        let usecase = ListIssuedFormsUseCase::new(Arc::new(FakeIssuedFormRepository::new(
            Arc::new(FakeTemplateRepository::default()),
        )));
        let request = ListIssuedFormsRequest {
            search: Some("a".repeat(201)),
            ..request()
        };
        assert!(matches!(
            usecase.handle(&issuing(&[]), request).await,
            Err(UseCaseError::Detailed(detailed)) if detailed.code == "invalid"
        ));
    }

    #[tokio::test]
    async fn needs_read_and_refuses_assistants() {
        let usecase = ListIssuedFormsUseCase::new(Arc::new(FakeIssuedFormRepository::new(
            Arc::new(FakeTemplateRepository::default()),
        )));
        assert!(usecase.handle(&issuing(&[]), request()).await.is_ok());
        for actor in [issuer(), assistant()] {
            assert!(matches!(
                usecase.handle(&actor, request()).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
    }
}
