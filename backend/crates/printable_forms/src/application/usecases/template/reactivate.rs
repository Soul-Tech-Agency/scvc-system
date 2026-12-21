use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    TemplateDetails, ensure_name_free, load, on_name_conflict, require_manage, template_action,
    template_snapshot,
};
use crate::application::repositories::template_repository::TemplateRepository;

pub struct ReactivateTemplateRequest {
    pub id: Uuid,
}

#[derive(Debug)]
pub struct ReactivateTemplateResponse {
    pub data: TemplateDetails,
}

pub struct ReactivateTemplateUseCase {
    template_repository: Arc<dyn TemplateRepository>,
}

impl ReactivateTemplateUseCase {
    pub fn new(template_repository: Arc<dyn TemplateRepository>) -> Self {
        Self {
            template_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReactivateTemplateRequest,
    ) -> Result<ReactivateTemplateResponse, UseCaseError> {
        require_manage(actor)?;
        let repository = self.template_repository.as_ref();
        let state = load(repository, actor, request.id).await?;
        let mut template = state.template;
        if template.is_archived() {
            ensure_name_free(
                repository,
                actor.company_id(),
                template.name(),
                Some(template.id()),
            )
            .await?;
            let before = template_snapshot(&template);
            template.reactivate();
            let action = template_action(actor, "reactivate", &template)
                .before(before)
                .after(template_snapshot(&template));
            if let Err(error) = repository.save_template(&template, &action).await {
                return Err(on_name_conflict(
                    repository,
                    error,
                    actor.company_id(),
                    template.name(),
                    Some(template.id()),
                )
                .await);
            }
        }
        let state = load(repository, actor, request.id).await?;
        Ok(ReactivateTemplateResponse {
            data: TemplateDetails {
                state,
                show_draft: true,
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

    #[tokio::test]
    async fn reactivates_an_archived_template() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72())],
            true,
        );
        let reactivated = ReactivateTemplateUseCase::new(repository.clone())
            .handle(&manager(), ReactivateTemplateRequest { id })
            .await
            .unwrap()
            .data;
        assert!(!reactivated.state.template.is_archived());
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn refuses_when_an_active_template_took_the_name_naming_it() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72())],
            true,
        );
        let holder = seed(
            &repository,
            company(),
            "FICHA",
            vec![published(1, ac_72())],
            false,
        );
        let error = ReactivateTemplateUseCase::new(repository.clone())
            .handle(&manager(), ReactivateTemplateRequest { id })
            .await
            .unwrap_err();
        let UseCaseError::Detailed(detailed) = error else {
            panic!("detailed");
        };
        assert_eq!(
            (detailed.code, detailed.conflicting_template_id),
            ("template_name_in_use", Some(holder))
        );
        assert!(repository.state(id).unwrap().template.is_archived());
    }

    #[tokio::test]
    async fn another_company_is_not_found_and_issuers_are_refused() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let foreign = seed(
            &repository,
            other_company(),
            "Ficha",
            vec![published(1, ac_72())],
            true,
        );
        let usecase = ReactivateTemplateUseCase::new(repository);
        assert_eq!(
            code(
                &usecase
                    .handle(&manager(), ReactivateTemplateRequest { id: foreign })
                    .await
                    .unwrap_err()
            ),
            "not_found"
        );
        assert_eq!(
            code(
                &usecase
                    .handle(&issuer(), ReactivateTemplateRequest { id: foreign })
                    .await
                    .unwrap_err()
            ),
            "forbidden"
        );
    }
}
