use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{TitleChange, TitleRepository};
use crate::application::usecases::{accepted, snapshot};
use crate::enterprise::entities::Title;

pub(crate) struct RemoveTitleRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct RemoveTitleResponse {
    pub(crate) data: Title,
}

pub(crate) struct RemoveTitleUseCase {
    title_repository: Arc<dyn TitleRepository>,
}

impl RemoveTitleUseCase {
    pub(crate) fn new(title_repository: Arc<dyn TitleRepository>) -> Self {
        Self { title_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RemoveTitleRequest,
    ) -> Result<RemoveTitleResponse, UseCaseError> {
        actor.require("title:delete")?;

        let mut title = self
            .title_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        let before = snapshot::title(&title);
        title.remove(Utc::now())?;

        let action = ActionPerformed::new(actor, "finance.title.remove", "title", title.id())
            .before(before)
            .after(snapshot::title(&title))
            .personal_fields(["/description"])
            .subject_ids([title.partner_id()]);
        accepted(
            self.title_repository
                .save(&TitleChange::Remove(title.clone()), &action)
                .await?,
        )?;

        Ok(RemoveTitleResponse { data: title })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{owner, rule_code};
    use crate::application::usecases::title::tests::stored_title;
    use crate::enterprise::value_objects::TitleOrigin;

    #[tokio::test]
    async fn removes_only_a_manual_title() {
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
            TitleOrigin::Sale(Uuid::now_v7()),
            &[("2026-02-01", 10)],
        )
        .await;
        let usecase = RemoveTitleUseCase::new(fake.clone());

        let removed = usecase
            .handle(&owner(company_id), RemoveTitleRequest { id: manual.id() })
            .await;
        let refused = usecase
            .handle(
                &owner(company_id),
                RemoveTitleRequest { id: generated.id() },
            )
            .await;

        assert!(removed.unwrap().data.deleted_at().is_some());
        assert!(fake.title(manual.id()).unwrap().deleted_at().is_some());
        assert_eq!(rule_code(&refused), Some("title_generated"));
        assert_eq!(
            fake.actions()
                .into_iter()
                .find(|a| a.action == "finance.title.remove")
                .map(|a| a.personal_fields),
            Some(vec!["/description".to_string()])
        );
    }
}
