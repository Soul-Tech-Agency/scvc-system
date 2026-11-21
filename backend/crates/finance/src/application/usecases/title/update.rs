use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{InstallmentFields, plan};
use crate::application::repositories::{CategoryRepository, TitleChange, TitleRepository};
use crate::application::usecases::{accepted, checked_category, snapshot};
use crate::enterprise::entities::Title;

pub(crate) struct UpdateTitleRequest {
    pub(crate) id: Uuid,
    pub(crate) description: Option<String>,
    pub(crate) category_id: Option<Uuid>,
    pub(crate) installments: Option<Vec<InstallmentFields>>,
}

pub(crate) struct UpdateTitleResponse {
    pub(crate) data: Title,
}

pub(crate) struct UpdateTitleUseCase {
    title_repository: Arc<dyn TitleRepository>,
    category_repository: Arc<dyn CategoryRepository>,
}

impl UpdateTitleUseCase {
    pub(crate) fn new(
        title_repository: Arc<dyn TitleRepository>,
        category_repository: Arc<dyn CategoryRepository>,
    ) -> Self {
        Self {
            title_repository,
            category_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UpdateTitleRequest,
    ) -> Result<UpdateTitleResponse, UseCaseError> {
        actor.require("title:update")?;

        let mut title = self
            .title_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        let before = snapshot::title(&title);
        if let Some(category_id) = request.category_id {
            checked_category(
                self.category_repository.as_ref(),
                actor,
                category_id,
                title.kind().category_kind(),
            )
            .await?;
        }
        title.update_details(request.description.as_deref(), request.category_id)?;
        if let Some(installments) = request.installments {
            title.replace_installments(plan(installments))?;
        }

        let action = ActionPerformed::new(actor, "finance.title.update", "title", title.id())
            .before(before)
            .after(snapshot::title(&title))
            .personal_fields(["/description"])
            .subject_ids([title.partner_id()]);
        accepted(
            self.title_repository
                .save(&TitleChange::Update(title.clone()), &action)
                .await?,
        )?;

        Ok(UpdateTitleResponse { data: title })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::RepositoryError;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{owner, rule_code};
    use crate::application::usecases::title::tests::stored_title;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::value_objects::TitleOrigin;

    fn installments(plan: &[(&str, i64)]) -> Option<Vec<InstallmentFields>> {
        Some(
            plan.iter()
                .map(|(d, a)| InstallmentFields {
                    due_on: date(d),
                    amount: *a,
                })
                .collect(),
        )
    }

    #[tokio::test]
    async fn splits_a_generated_title_keeping_its_total() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let title = stored_title(
            &fake,
            company_id,
            TitleOrigin::Purchase(Uuid::now_v7()),
            &[("2026-02-01", 300)],
        )
        .await;
        let usecase = UpdateTitleUseCase::new(fake.clone(), fake.clone());
        let request = |plan| UpdateTitleRequest {
            id: title.id(),
            description: Some("Compra".into()),
            category_id: None,
            installments: plan,
        };

        let changed = usecase
            .handle(
                &owner(company_id),
                request(installments(&[("2026-02-01", 100), ("2026-03-01", 200)])),
            )
            .await;
        let total = usecase
            .handle(
                &owner(company_id),
                request(installments(&[("2026-02-01", 100)])),
            )
            .await;

        assert_eq!(changed.unwrap().data.installments().len(), 2);
        let action = fake
            .actions()
            .into_iter()
            .find(|a| a.action == "finance.title.update")
            .unwrap();
        assert_eq!(action.personal_fields, vec!["/description".to_string()]);
        assert_eq!(fake.title(title.id()).unwrap().version(), 1);
        assert_eq!(rule_code(&total), Some("title_total_fixed"));
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let title = stored_title(
            &fake,
            company_id,
            TitleOrigin::Manual,
            &[("2026-02-01", 300)],
        )
        .await;
        let mut moved = title.clone();
        moved.update_details(Some("Outro"), None).unwrap();
        fake.state().apply_title(&TitleChange::Update(moved));
        let stale = title.clone();

        let result = fake
            .save(
                &TitleChange::Update(stale),
                &shared_kernel::events::ActionPerformed::new(
                    &owner(company_id),
                    "x",
                    "title",
                    title.id(),
                ),
            )
            .await;

        assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    }
}
