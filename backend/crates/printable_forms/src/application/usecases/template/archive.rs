use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TemplateDetails, load, require_manage, template_action, template_snapshot};
use crate::application::repositories::template_repository::TemplateRepository;

pub struct ArchiveTemplateRequest {
    pub id: Uuid,
}

#[derive(Debug)]
pub struct ArchiveTemplateResponse {
    pub data: TemplateDetails,
}

pub struct ArchiveTemplateUseCase {
    template_repository: Arc<dyn TemplateRepository>,
}

impl ArchiveTemplateUseCase {
    pub fn new(template_repository: Arc<dyn TemplateRepository>) -> Self {
        Self {
            template_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ArchiveTemplateRequest,
    ) -> Result<ArchiveTemplateResponse, UseCaseError> {
        require_manage(actor)?;
        let repository = self.template_repository.as_ref();
        let state = load(repository, actor, request.id).await?;
        let mut template = state.template;
        if !template.is_archived() {
            let before = template_snapshot(&template);
            template.archive(shared_kernel::now());
            let action = template_action(actor, "archive", &template)
                .before(before)
                .after(template_snapshot(&template));
            repository.save_template(&template, &action).await?;
        }
        let state = load(repository, actor, request.id).await?;
        Ok(ArchiveTemplateResponse {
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
    async fn archives_once_and_audits_once() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72())],
            false,
        );
        let usecase = ArchiveTemplateUseCase::new(repository.clone());
        let archived = usecase
            .handle(&manager(), ArchiveTemplateRequest { id })
            .await
            .unwrap()
            .data;
        assert!(archived.state.template.is_archived());
        usecase
            .handle(&manager(), ArchiveTemplateRequest { id })
            .await
            .unwrap();
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn another_company_is_not_found_and_readers_are_refused() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let foreign = seed(
            &repository,
            other_company(),
            "Ficha",
            vec![published(1, ac_72())],
            false,
        );
        let usecase = ArchiveTemplateUseCase::new(repository);
        assert_eq!(
            code(
                &usecase
                    .handle(&manager(), ArchiveTemplateRequest { id: foreign })
                    .await
                    .unwrap_err()
            ),
            "not_found"
        );
        assert_eq!(
            code(
                &usecase
                    .handle(&reader(), ArchiveTemplateRequest { id: foreign })
                    .await
                    .unwrap_err()
            ),
            "forbidden"
        );
    }
}
