use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    ISSUE, MANAGE, READ, TemplateDetails, by_assistant, hide_forms, newer_format, not_found,
    on_read_error, require_any,
};
use crate::application::repositories::template_repository::{ShownTemplate, TemplateRepository};

pub struct GetTemplateRequest {
    pub id: Uuid,
}

#[derive(Debug)]
pub struct GetTemplateResponse {
    pub data: TemplateDetails,
}

pub struct GetTemplateUseCase {
    template_repository: Arc<dyn TemplateRepository>,
}

impl GetTemplateUseCase {
    pub fn new(template_repository: Arc<dyn TemplateRepository>) -> Self {
        Self {
            template_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTemplateRequest,
    ) -> Result<GetTemplateResponse, UseCaseError> {
        require_any(actor, &[MANAGE, ISSUE, READ])?;
        let ShownTemplate {
            state,
            draft_unreadable,
            draft_newer,
        } = self
            .template_repository
            .find_to_show(actor.company_id(), request.id)
            .await
            .map_err(on_read_error)?
            .ok_or_else(not_found)?;
        hide_forms(actor, state.template.kind())?;
        let manages = actor.has(MANAGE);
        if !manages && state.published.is_none() {
            return Err(not_found());
        }
        if draft_newer && state.published.is_none() {
            return Err(newer_format());
        }
        Ok(GetTemplateResponse {
            data: TemplateDetails {
                state,
                draft_unreadable,
                show_draft: manages,
                show_issued_count: !by_assistant(actor) && (manages || actor.has(READ)),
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
    async fn a_manager_gets_the_published_version_and_the_draft() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72()), draft(2, DocumentDefinition::empty())],
            false,
        );
        let got = GetTemplateUseCase::new(repository)
            .handle(&manager(), GetTemplateRequest { id })
            .await
            .unwrap()
            .data;
        assert!(got.show_draft);
        assert!(got.show_issued_count);
        assert_eq!(got.required_permissions(), ["partner:read"]);
        assert_eq!(got.state.published.unwrap().number, 1);
        assert_eq!(got.state.draft.unwrap().number, 2);
    }

    #[tokio::test]
    async fn readers_and_issuers_get_the_published_definition_without_the_draft_even_archived() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72())],
            true,
        );
        let usecase = GetTemplateUseCase::new(repository);
        for (actor, sees_count) in [(reader(), true), (issuer(), false)] {
            let got = usecase
                .handle(&actor, GetTemplateRequest { id })
                .await
                .unwrap()
                .data;
            assert!(!got.show_draft);
            assert_eq!(got.show_issued_count, sees_count);
            assert!(got.state.template.is_archived());
            assert_eq!(got.required_permissions(), ["partner:read"]);
        }
    }

    #[tokio::test]
    async fn a_never_published_template_is_not_found_for_readers() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![draft(1, DocumentDefinition::empty())],
            false,
        );
        let error = GetTemplateUseCase::new(repository)
            .handle(&reader(), GetTemplateRequest { id })
            .await
            .unwrap_err();
        assert_eq!(code(&error), "not_found");
    }

    #[tokio::test]
    async fn another_companys_template_is_not_found() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            other_company(),
            "Ficha",
            vec![published(1, ac_72())],
            false,
        );
        let error = GetTemplateUseCase::new(repository)
            .handle(&manager(), GetTemplateRequest { id })
            .await
            .unwrap_err();
        assert_eq!(code(&error), "not_found");
    }

    #[tokio::test]
    async fn an_assistant_that_manages_gets_the_draft_without_the_issued_count_and_never_a_form() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let versions = || vec![published(1, ac_72()), draft(2, DocumentDefinition::empty())];
        let id = seed(&repository, company(), "Ficha", versions(), false);
        let form = seed_form(&repository, "Formulário", versions());
        let usecase = GetTemplateUseCase::new(repository);
        let got = usecase
            .handle(&assistant(), GetTemplateRequest { id })
            .await
            .unwrap()
            .data;
        assert!(got.show_draft && !got.show_issued_count);
        let hidden = usecase
            .handle(&assistant(), GetTemplateRequest { id: form })
            .await
            .unwrap_err();
        assert_eq!(code(&hidden), "not_found");
    }

    #[tokio::test]
    async fn refuses_without_permission_and_to_an_assistant_that_only_reads() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72())],
            false,
        );
        let usecase = GetTemplateUseCase::new(repository);
        assert_eq!(
            code(
                &usecase
                    .handle(&actor(&[]), GetTemplateRequest { id })
                    .await
                    .unwrap_err()
            ),
            "forbidden"
        );
        assert_forbidden_to_assistants_and_keys([
            usecase
                .handle(&reading_assistant(), GetTemplateRequest { id })
                .await
                .map(|_| ()),
            usecase
                .handle(&integration(), GetTemplateRequest { id })
                .await
                .map(|_| ()),
        ]);
    }
}
