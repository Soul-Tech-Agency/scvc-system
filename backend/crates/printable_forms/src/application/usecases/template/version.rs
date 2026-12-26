use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    ISSUE, MANAGE, READ, by_assistant, hide_forms, load_to_issue, not_found, on_read_error,
    require_any,
};
use crate::application::repositories::template_repository::TemplateRepository;
use crate::enterprise::entities::template::TemplateVersion;

pub struct GetTemplateVersionRequest {
    pub id: Uuid,
    pub number: i32,
}

#[derive(Debug)]
pub struct GetTemplateVersionResponse {
    pub data: TemplateVersion,
}

pub struct GetTemplateVersionUseCase {
    template_repository: Arc<dyn TemplateRepository>,
}

impl GetTemplateVersionUseCase {
    pub fn new(template_repository: Arc<dyn TemplateRepository>) -> Self {
        Self {
            template_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTemplateVersionRequest,
    ) -> Result<GetTemplateVersionResponse, UseCaseError> {
        require_any(actor, &[MANAGE, READ, ISSUE])?;
        if by_assistant(actor) {
            let found = load_to_issue(self.template_repository.as_ref(), actor, request.id).await?;
            hide_forms(actor, found.template.kind())?;
        }
        let version = self
            .template_repository
            .find_published(actor.company_id(), request.id, request.number)
            .await
            .map_err(on_read_error)?
            .ok_or_else(not_found)?;
        Ok(GetTemplateVersionResponse { data: version })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::template_repository::FakeTemplateRepository;
    use crate::application::usecases::template::testing::*;
    use crate::enterprise::services::fixtures::ac_72;
    use crate::enterprise::value_objects::document_definition::DocumentDefinition;

    #[tokio::test]
    async fn answers_a_published_version_and_never_a_draft() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72()), draft(2, DocumentDefinition::empty())],
            false,
        );
        let usecase = GetTemplateVersionUseCase::new(repository);
        let version = usecase
            .handle(&reader(), GetTemplateVersionRequest { id, number: 1 })
            .await
            .unwrap();
        assert_eq!(version.data.definition, ac_72());
        let error = usecase
            .handle(&issuer(), GetTemplateVersionRequest { id, number: 2 })
            .await
            .unwrap_err();
        assert_eq!(code(&error), "not_found");
    }

    #[tokio::test]
    async fn another_companys_version_is_not_found_and_a_caller_without_the_three_is_refused() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            other_company(),
            "Ficha",
            vec![published(1, ac_72())],
            false,
        );
        let usecase = GetTemplateVersionUseCase::new(repository);
        let error = usecase
            .handle(&reader(), GetTemplateVersionRequest { id, number: 1 })
            .await
            .unwrap_err();
        assert_eq!(code(&error), "not_found");
        let error = usecase
            .handle(&manager(), GetTemplateVersionRequest { id, number: 1 })
            .await
            .unwrap_err();
        assert_eq!(code(&error), "not_found");
        let error = usecase
            .handle(&actor(&[]), GetTemplateVersionRequest { id, number: 1 })
            .await
            .unwrap_err();
        assert_eq!(code(&error), "forbidden");
    }

    #[tokio::test]
    async fn an_assistant_that_manages_reads_a_version_of_a_document_only() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let versions = || vec![published(1, ac_72())];
        let id = seed(&repository, company(), "Ficha", versions(), false);
        let form = seed_form(&repository, "Formulário", versions());
        let usecase = GetTemplateVersionUseCase::new(repository);
        let request = |id| GetTemplateVersionRequest { id, number: 1 };
        assert!(usecase.handle(&assistant(), request(id)).await.is_ok());
        let hidden = usecase.handle(&assistant(), request(form)).await;
        assert_eq!(code(&hidden.unwrap_err()), "not_found");
        let refused = usecase.handle(&reading_assistant(), request(id)).await;
        assert_eq!(code(&refused.unwrap_err()), "forbidden");
    }
}
