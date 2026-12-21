use std::sync::Arc;

use shared_kernel::{Actor, Detailed, DetailedStatus, UseCaseError};
use uuid::Uuid;

use super::{load, require_manage, template_action, template_snapshot};
use crate::application::repositories::template_repository::TemplateRepository;

pub const CANNOT_DELETE: &str =
    "Este modelo já foi publicado ou tem documentos emitidos. Arquive-o em vez de excluir.";

pub struct DeleteTemplateRequest {
    pub id: Uuid,
}

#[derive(Debug)]
pub struct DeleteTemplateResponse {
    pub data: Uuid,
}

pub struct DeleteTemplateUseCase {
    template_repository: Arc<dyn TemplateRepository>,
}

fn cannot_delete() -> UseCaseError {
    Detailed::new(
        DetailedStatus::UnprocessableEntity,
        "invalid",
        CANNOT_DELETE,
    )
    .into()
}

impl DeleteTemplateUseCase {
    pub fn new(template_repository: Arc<dyn TemplateRepository>) -> Self {
        Self {
            template_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DeleteTemplateRequest,
    ) -> Result<DeleteTemplateResponse, UseCaseError> {
        require_manage(actor)?;
        let repository = self.template_repository.as_ref();
        let state = load(repository, actor, request.id).await?;
        if state.published.is_some() || state.issued_count > 0 {
            return Err(cannot_delete());
        }
        let action = template_action(actor, "delete", &state.template)
            .before(template_snapshot(&state.template));
        if !repository
            .delete(actor.company_id(), request.id, &action)
            .await?
        {
            return Err(cannot_delete());
        }
        Ok(DeleteTemplateResponse { data: request.id })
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
    async fn deletes_a_never_published_template() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![draft(1, DocumentDefinition::empty())],
            false,
        );
        let deleted = DeleteTemplateUseCase::new(repository.clone())
            .handle(&manager(), DeleteTemplateRequest { id })
            .await
            .unwrap();
        assert_eq!(deleted.data, id);
        assert!(repository.state(id).is_none());
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn refuses_a_published_template() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72())],
            false,
        );
        let error = DeleteTemplateUseCase::new(repository.clone())
            .handle(&manager(), DeleteTemplateRequest { id })
            .await
            .unwrap_err();
        assert_eq!(code(&error), "invalid");
        assert!(repository.state(id).is_some());
    }

    #[tokio::test]
    async fn another_company_is_not_found_and_issuers_are_refused() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let foreign = seed(
            &repository,
            other_company(),
            "Ficha",
            vec![draft(1, DocumentDefinition::empty())],
            false,
        );
        let usecase = DeleteTemplateUseCase::new(repository);
        assert_eq!(
            code(
                &usecase
                    .handle(&manager(), DeleteTemplateRequest { id: foreign })
                    .await
                    .unwrap_err()
            ),
            "not_found"
        );
        assert_eq!(
            code(
                &usecase
                    .handle(&issuer(), DeleteTemplateRequest { id: foreign })
                    .await
                    .unwrap_err()
            ),
            "forbidden"
        );
    }
}
