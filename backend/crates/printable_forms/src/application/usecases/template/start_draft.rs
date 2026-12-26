use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    TemplateDetails, WrittenDraft, draft_changed, hide_forms, load, not_found, on_draft_conflict,
    require_manage_draft, template_action,
};
use crate::application::repositories::template_repository::TemplateRepository;
use crate::enterprise::entities::template::TemplateVersion;

pub struct StartTemplateDraftRequest {
    pub id: Uuid,
}

#[derive(Debug)]
pub struct StartTemplateDraftResponse {
    pub data: TemplateDetails,
    pub written: WrittenDraft,
}

pub struct StartTemplateDraftUseCase {
    template_repository: Arc<dyn TemplateRepository>,
}

impl StartTemplateDraftUseCase {
    pub fn new(template_repository: Arc<dyn TemplateRepository>) -> Self {
        Self {
            template_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: StartTemplateDraftRequest,
    ) -> Result<StartTemplateDraftResponse, UseCaseError> {
        require_manage_draft(actor)?;
        let repository = self.template_repository.as_ref();
        let state = load(repository, actor, request.id).await?;
        hide_forms(actor, state.template.kind())?;
        if state.draft.is_some() {
            return Err(draft_changed());
        }
        let published = state.published.ok_or_else(not_found)?;
        let user = actor.caller().require_user()?;
        let draft = TemplateVersion::draft(
            published.number + 1,
            published.definition,
            user,
            shared_kernel::now(),
        );
        let action = template_action(actor, "draft.start", &state.template)
            .after(serde_json::json!({ "number": draft.number }));
        repository
            .start_draft(actor.company_id(), request.id, &draft, &action)
            .await
            .map_err(on_draft_conflict)?;
        let state = load(repository, actor, request.id).await?;
        Ok(StartTemplateDraftResponse {
            written: WrittenDraft::of(request.id, &draft),
            data: TemplateDetails {
                draft_unreadable: false,
                state,
                show_draft: true,
                show_issued_count: true,
            },
        })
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
    async fn copies_the_newest_published_version_into_draft_n_plus_one() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![
                published(1, DocumentDefinition::empty()),
                published(2, ac_72()),
            ],
            false,
        );
        let started = StartTemplateDraftUseCase::new(repository.clone())
            .handle(&manager(), StartTemplateDraftRequest { id })
            .await
            .unwrap()
            .data;
        let draft = started.state.draft.unwrap();
        assert_eq!((draft.number, draft.definition), (3, ac_72()));
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn an_assistant_starts_an_unmarked_draft_but_not_one_of_a_form() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let marked = TemplateVersion {
            edited_by_assistant: true,
            ..published(1, ac_72())
        };
        let id = seed(&repository, company(), "Ficha", vec![marked], false);
        let form = seed_form(&repository, "Formulário", vec![published(1, ac_72())]);
        let usecase = StartTemplateDraftUseCase::new(repository);
        let started = usecase
            .handle(&assistant(), StartTemplateDraftRequest { id })
            .await
            .unwrap()
            .data;
        assert!(!started.state.draft.unwrap().edited_by_assistant);
        let hidden = usecase
            .handle(&assistant(), StartTemplateDraftRequest { id: form })
            .await
            .unwrap_err();
        assert_eq!(code(&hidden), "not_found");
    }

    #[tokio::test]
    async fn an_existing_draft_is_a_conflict() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72()), draft(2, ac_72())],
            false,
        );
        let error = StartTemplateDraftUseCase::new(repository)
            .handle(&manager(), StartTemplateDraftRequest { id })
            .await
            .unwrap_err();
        assert_eq!(code(&error), "conflict");
    }

    #[tokio::test]
    async fn another_companys_template_is_not_found_and_issuers_are_refused() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let foreign = seed(
            &repository,
            other_company(),
            "Ficha",
            vec![published(1, ac_72())],
            false,
        );
        let own = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72())],
            false,
        );
        let usecase = StartTemplateDraftUseCase::new(repository);
        let error = usecase
            .handle(&manager(), StartTemplateDraftRequest { id: foreign })
            .await
            .unwrap_err();
        assert_eq!(code(&error), "not_found");
        let error = usecase
            .handle(&issuer(), StartTemplateDraftRequest { id: own })
            .await
            .unwrap_err();
        assert_eq!(code(&error), "forbidden");
    }
}
