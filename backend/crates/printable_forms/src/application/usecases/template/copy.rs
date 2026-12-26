use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    TemplateDetails, ensure_name_free, load, not_found, on_name_conflict, require_manage, saved,
    template_action, template_name, template_snapshot,
};
use crate::application::repositories::template_repository::TemplateRepository;
use crate::enterprise::entities::template::{Template, TemplateName, TemplateVersion};

pub struct CopyTemplateRequest {
    pub id: Uuid,
    pub name: Option<String>,
}

#[derive(Debug)]
pub struct CopyTemplateResponse {
    pub data: TemplateDetails,
}

pub struct CopyTemplateUseCase {
    template_repository: Arc<dyn TemplateRepository>,
}

impl CopyTemplateUseCase {
    pub fn new(template_repository: Arc<dyn TemplateRepository>) -> Self {
        Self {
            template_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CopyTemplateRequest,
    ) -> Result<CopyTemplateResponse, UseCaseError> {
        require_manage(actor)?;
        let repository = self.template_repository.as_ref();
        let source = load(repository, actor, request.id).await?;
        let raw = request
            .name
            .unwrap_or_else(|| TemplateName::copy_of(source.template.name()));
        let name = template_name(&raw)?;
        ensure_name_free(repository, actor.company_id(), &name, None).await?;
        let (definition, edited_by_assistant) = match (source.published, source.draft) {
            (Some(published), _) => (published.definition, false),
            (None, Some(draft)) => (draft.definition, draft.edited_by_assistant),
            (None, None) => return Err(not_found()),
        };
        let user = actor.caller().require_user()?;
        let now = shared_kernel::now();
        let template = Template::new(
            actor.company_id(),
            source.template.kind(),
            name,
            Some(source.template.id()),
            user,
            now,
        );
        let draft = TemplateVersion {
            edited_by_assistant,
            ..TemplateVersion::draft(1, definition, user, now)
        };
        let action = template_action(actor, "copy", &template).after(template_snapshot(&template));
        match repository.create(&template, &draft, &action).await {
            Ok(written) => saved(written)?,
            Err(error) => {
                return Err(on_name_conflict(
                    repository,
                    error,
                    actor.company_id(),
                    template.name(),
                    None,
                )
                .await);
            }
        }
        let state = load(repository, actor, template.id()).await?;
        Ok(CopyTemplateResponse {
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
    async fn copies_the_newest_published_version_under_the_default_name() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72()), draft(2, DocumentDefinition::empty())],
            false,
        );
        let copy = CopyTemplateUseCase::new(repository.clone())
            .handle(&manager(), CopyTemplateRequest { id, name: None })
            .await
            .unwrap()
            .data;
        assert_eq!(copy.state.template.name().as_str(), "Ficha (cópia)");
        assert_eq!(copy.state.template.copied_from_id(), Some(id));
        let draft = copy.state.draft.unwrap();
        assert_eq!((draft.number, draft.definition), (1, ac_72()));
        assert!(copy.state.published.is_none());
    }

    #[tokio::test]
    async fn copies_the_draft_of_a_never_published_template_under_a_chosen_name() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![draft(1, ac_72())],
            false,
        );
        let copy = CopyTemplateUseCase::new(repository)
            .handle(
                &manager(),
                CopyTemplateRequest {
                    id,
                    name: Some("Outra".to_string()),
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(copy.state.template.name().as_str(), "Outra");
        assert_eq!(copy.state.draft.unwrap().definition, ac_72());
    }

    #[tokio::test]
    async fn copies_the_assistants_mark_with_a_draft_and_never_with_a_published_version() {
        let marked = |version: TemplateVersion| TemplateVersion {
            edited_by_assistant: true,
            ..version
        };
        for (version, expected) in [
            (marked(draft(1, ac_72())), true),
            (draft(1, ac_72()), false),
            (marked(published(1, ac_72())), false),
        ] {
            let repository = Arc::new(FakeTemplateRepository::default());
            let id = seed(&repository, company(), "Ficha", vec![version], false);
            let copy = CopyTemplateUseCase::new(repository)
                .handle(&manager(), CopyTemplateRequest { id, name: None })
                .await
                .unwrap()
                .data;
            assert_eq!(copy.state.draft.unwrap().edited_by_assistant, expected);
        }
    }

    #[tokio::test]
    async fn refuses_a_taken_or_too_long_name() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72())],
            false,
        );
        seed(
            &repository,
            company(),
            "Ficha (cópia)",
            vec![published(1, ac_72())],
            false,
        );
        let usecase = CopyTemplateUseCase::new(repository.clone());
        let error = usecase
            .handle(&manager(), CopyTemplateRequest { id, name: None })
            .await
            .unwrap_err();
        assert_eq!(code(&error), "template_name_in_use");
        let long = seed(
            &repository,
            company(),
            &"a".repeat(55),
            vec![published(1, ac_72())],
            false,
        );
        let error = usecase
            .handle(
                &manager(),
                CopyTemplateRequest {
                    id: long,
                    name: None,
                },
            )
            .await
            .unwrap_err();
        assert_eq!(code(&error), "invalid");
    }

    #[tokio::test]
    async fn another_company_is_not_found_and_issuers_are_refused() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let foreign = seed(
            &repository,
            other_company(),
            "Ficha",
            vec![published(1, ac_72())],
            false,
        );
        let usecase = CopyTemplateUseCase::new(repository);
        assert_eq!(
            code(
                &usecase
                    .handle(
                        &manager(),
                        CopyTemplateRequest {
                            id: foreign,
                            name: None
                        }
                    )
                    .await
                    .unwrap_err()
            ),
            "not_found"
        );
        assert_eq!(
            code(
                &usecase
                    .handle(
                        &issuer(),
                        CopyTemplateRequest {
                            id: foreign,
                            name: None
                        }
                    )
                    .await
                    .unwrap_err()
            ),
            "forbidden"
        );
    }
}
