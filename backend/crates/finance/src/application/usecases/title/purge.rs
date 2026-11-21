use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::TitleRepository;
use crate::application::usecases::{accepted, snapshot};
use crate::enterprise::entities::Title;

pub(crate) struct PurgeTitleRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct PurgeTitleResponse {
    pub(crate) data: Title,
}

pub(crate) struct PurgeTitleUseCase {
    title_repository: Arc<dyn TitleRepository>,
}

impl PurgeTitleUseCase {
    pub(crate) fn new(title_repository: Arc<dyn TitleRepository>) -> Self {
        Self { title_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: PurgeTitleRequest,
    ) -> Result<PurgeTitleResponse, UseCaseError> {
        actor.require_owner()?;

        let title = self
            .title_repository
            .find_including_removed(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        title.clone().remove(Utc::now())?;

        let action = ActionPerformed::new(actor, "finance.title.purge", "title", title.id())
            .before(snapshot::title(&title))
            .personal_fields(["/description"])
            .subject_ids([title.partner_id()]);
        accepted(self.title_repository.purge(&title, &action).await?)?;

        Ok(PurgeTitleResponse { data: title })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_forbidden, owner, restricted, rule_code};
    use crate::application::usecases::title::tests::stored_title;
    use crate::enterprise::value_objects::TitleOrigin;

    #[tokio::test]
    async fn the_owner_purges_a_manual_title_without_settlements() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let manual = stored_title(
            &fake,
            company_id,
            TitleOrigin::Manual,
            &[("2026-02-01", 10)],
        )
        .await;
        let generated = stored_title(
            &fake,
            company_id,
            TitleOrigin::Withdrawal(Uuid::now_v7()),
            &[("2026-02-01", 10)],
        )
        .await;
        let usecase = PurgeTitleUseCase::new(fake.clone());

        let forbidden = usecase
            .handle(
                &restricted(company_id, &["title:delete"]),
                PurgeTitleRequest { id: manual.id() },
            )
            .await;
        let purged = usecase
            .handle(&owner(company_id), PurgeTitleRequest { id: manual.id() })
            .await;
        let refused = usecase
            .handle(&owner(company_id), PurgeTitleRequest { id: generated.id() })
            .await;

        assert!(is_forbidden(&forbidden));
        assert!(purged.is_ok());
        assert!(fake.title(manual.id()).is_none());
        assert_eq!(rule_code(&refused), Some("title_generated"));
        assert_eq!(
            fake.actions()
                .into_iter()
                .find(|a| a.action == "finance.title.purge")
                .map(|a| a.personal_fields),
            Some(vec!["/description".to_string()])
        );
    }
}
