use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use shared_kernel::RepositoryError;

use super::{
    TemplateDetails, load, name_in_use, not_found, require_manage, template_action,
    template_snapshot,
};
use crate::application::repositories::template_repository::{
    NAME_TAKEN, Reactivation, TemplateRepository,
};
use crate::enterprise::entities::template::Template;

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
        let make_action = |before: &Template, after: &Template| {
            template_action(actor, "reactivate", after)
                .before(template_snapshot(before))
                .after(template_snapshot(after))
        };
        match repository
            .reactivate(actor.company_id(), request.id, &make_action)
            .await
        {
            Ok(Some(Reactivation::NameTaken(holder))) => return Err(name_in_use(Some(holder))),
            Ok(Some(_)) => {}
            Ok(None) => return Err(not_found()),
            Err(RepositoryError::Conflict(what)) if what == NAME_TAKEN => {
                return Err(name_in_use(None));
            }
            Err(error) => return Err(error.into()),
        }
        let state = load(repository, actor, request.id).await?;
        Ok(ReactivateTemplateResponse {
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
