use std::sync::Arc;

use shared_kernel::{Actor, Detailed, DetailedStatus, UseCaseError};
use uuid::Uuid;

use super::{load, not_found, on_draft_conflict, require_manage, template_action};
use crate::application::repositories::template_repository::TemplateRepository;

pub const NEVER_PUBLISHED: &str =
    "Este modelo ainda não foi publicado. Para descartá-lo, use Excluir modelo.";

pub struct DiscardTemplateDraftRequest {
    pub id: Uuid,
}

#[derive(Debug)]
pub struct DiscardTemplateDraftResponse {
    pub data: i32,
}

pub struct DiscardTemplateDraftUseCase {
    template_repository: Arc<dyn TemplateRepository>,
}

impl DiscardTemplateDraftUseCase {
    pub fn new(template_repository: Arc<dyn TemplateRepository>) -> Self {
        Self {
            template_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DiscardTemplateDraftRequest,
    ) -> Result<DiscardTemplateDraftResponse, UseCaseError> {
        require_manage(actor)?;
        let repository = self.template_repository.as_ref();
        let state = load(repository, actor, request.id).await?;
        let draft = state.draft.ok_or_else(not_found)?;
        if state.published.is_none() {
            return Err(Detailed::new(
                DetailedStatus::UnprocessableEntity,
                "invalid",
                NEVER_PUBLISHED,
            )
            .into());
        }
        let action = template_action(actor, "draft.discard", &state.template)
            .before(serde_json::json!({ "number": draft.number }));
        repository
            .discard_draft(actor.company_id(), request.id, draft.number, &action)
            .await
            .map_err(on_draft_conflict)?;
        Ok(DiscardTemplateDraftResponse { data: draft.number })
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
    async fn discards_the_new_draft_of_a_published_template() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72()), draft(2, ac_72())],
            false,
        );
        let discarded = DiscardTemplateDraftUseCase::new(repository.clone())
            .handle(&manager(), DiscardTemplateDraftRequest { id })
            .await
            .unwrap();
        assert_eq!(discarded.data, 2);
        let state = repository.state(id).unwrap();
        assert!(state.draft.is_none());
        assert_eq!(state.published.unwrap().number, 1);
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn refuses_the_only_draft_of_a_never_published_template() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![draft(1, DocumentDefinition::empty())],
            false,
        );
        let error = DiscardTemplateDraftUseCase::new(repository.clone())
            .handle(&manager(), DiscardTemplateDraftRequest { id })
            .await
            .unwrap_err();
        let UseCaseError::Detailed(detailed) = error else {
            panic!("detailed");
        };
        assert_eq!(
            (detailed.code, detailed.message.as_str()),
            ("invalid", NEVER_PUBLISHED)
        );
        assert!(repository.state(id).unwrap().draft.is_some());
    }

    #[tokio::test]
    async fn without_a_draft_or_in_another_company_it_is_not_found() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let no_draft = seed(
            &repository,
            company(),
            "A",
            vec![published(1, ac_72())],
            false,
        );
        let foreign = seed(
            &repository,
            other_company(),
            "B",
            vec![published(1, ac_72()), draft(2, ac_72())],
            false,
        );
        let usecase = DiscardTemplateDraftUseCase::new(repository);
        for id in [no_draft, foreign] {
            let error = usecase
                .handle(&manager(), DiscardTemplateDraftRequest { id })
                .await
                .unwrap_err();
            assert_eq!(code(&error), "not_found");
        }
        let error = usecase
            .handle(&reader(), DiscardTemplateDraftRequest { id: no_draft })
            .await
            .unwrap_err();
        assert_eq!(code(&error), "forbidden");
    }
}
