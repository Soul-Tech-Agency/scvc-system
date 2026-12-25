use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    TemplateDetails, ensure_name_free, load, not_found, on_name_conflict, require_manage,
    template_action, template_name, template_snapshot,
};
use crate::application::repositories::template_repository::TemplateRepository;
use crate::enterprise::entities::template::Template;

pub struct RenameTemplateRequest {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug)]
pub struct RenameTemplateResponse {
    pub data: TemplateDetails,
}

pub struct RenameTemplateUseCase {
    template_repository: Arc<dyn TemplateRepository>,
}

impl RenameTemplateUseCase {
    pub fn new(template_repository: Arc<dyn TemplateRepository>) -> Self {
        Self {
            template_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RenameTemplateRequest,
    ) -> Result<RenameTemplateResponse, UseCaseError> {
        require_manage(actor)?;
        let repository = self.template_repository.as_ref();
        let state = load(repository, actor, request.id).await?;
        let name = template_name(&request.name)?;
        if !state.template.is_archived() {
            ensure_name_free(repository, actor.company_id(), &name, Some(request.id)).await?;
        }
        let make_action = |before: &Template, after: &Template| {
            template_action(actor, "rename", after)
                .before(template_snapshot(before))
                .after(template_snapshot(after))
        };
        match repository
            .rename(actor.company_id(), request.id, &name, &make_action)
            .await
        {
            Ok(Some(_)) => {}
            Ok(None) => return Err(not_found()),
            Err(error) => {
                return Err(on_name_conflict(
                    repository,
                    error,
                    actor.company_id(),
                    &name,
                    Some(request.id),
                )
                .await);
            }
        }
        let state = load(repository, actor, request.id).await?;
        Ok(RenameTemplateResponse {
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

    fn rename(id: Uuid, name: &str) -> RenameTemplateRequest {
        RenameTemplateRequest {
            id,
            name: name.to_string(),
        }
    }

    #[tokio::test]
    async fn renames_and_audits_before_and_after() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72())],
            false,
        );
        let renamed = RenameTemplateUseCase::new(repository.clone())
            .handle(&manager(), rename(id, "Ficha de compra"))
            .await
            .unwrap()
            .data;
        assert_eq!(renamed.state.template.name().as_str(), "Ficha de compra");
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn an_active_template_cannot_take_an_active_name_but_keeping_its_own_is_fine() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72())],
            false,
        );
        let holder = seed(
            &repository,
            company(),
            "Contrato",
            vec![published(1, ac_72())],
            false,
        );
        let usecase = RenameTemplateUseCase::new(repository);
        let error = usecase
            .handle(&manager(), rename(id, "contrato"))
            .await
            .unwrap_err();
        let UseCaseError::Detailed(detailed) = error else {
            panic!("detailed");
        };
        assert_eq!(detailed.conflicting_template_id, Some(holder));
        assert!(
            usecase
                .handle(&manager(), rename(id, "FICHA"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn an_archived_template_is_renamed_without_the_active_check() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Velho",
            vec![published(1, ac_72())],
            true,
        );
        seed(
            &repository,
            company(),
            "Contrato",
            vec![published(1, ac_72())],
            false,
        );
        assert!(
            RenameTemplateUseCase::new(repository)
                .handle(&manager(), rename(id, "Contrato"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn refuses_a_bad_name_another_company_and_issuers() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72())],
            false,
        );
        let foreign = seed(
            &repository,
            other_company(),
            "Ficha",
            vec![published(1, ac_72())],
            false,
        );
        let usecase = RenameTemplateUseCase::new(repository);
        assert_eq!(
            code(
                &usecase
                    .handle(&manager(), rename(id, " "))
                    .await
                    .unwrap_err()
            ),
            "invalid"
        );
        assert_eq!(
            code(
                &usecase
                    .handle(&manager(), rename(foreign, "X"))
                    .await
                    .unwrap_err()
            ),
            "not_found"
        );
        assert_eq!(
            code(
                &usecase
                    .handle(&issuer(), rename(id, "X"))
                    .await
                    .unwrap_err()
            ),
            "forbidden"
        );
    }
}
