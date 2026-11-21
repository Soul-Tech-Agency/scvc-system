use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::CategoryRepository;
use crate::application::usecases::{accepted, ensure_categories, snapshot};
use crate::enterprise::entities::Category;

pub(crate) struct UpdateCategoryRequest {
    pub(crate) id: Uuid,
    pub(crate) name: String,
}

pub(crate) struct UpdateCategoryResponse {
    pub(crate) data: Category,
}

pub(crate) struct UpdateCategoryUseCase {
    category_repository: Arc<dyn CategoryRepository>,
}

impl UpdateCategoryUseCase {
    pub(crate) fn new(category_repository: Arc<dyn CategoryRepository>) -> Self {
        Self {
            category_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UpdateCategoryRequest,
    ) -> Result<UpdateCategoryResponse, UseCaseError> {
        actor.require("category:update")?;

        ensure_categories(self.category_repository.as_ref(), actor).await?;
        let mut category = self
            .category_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("category"))?;
        let before = snapshot::category(&category);
        category.rename(&request.name)?;

        let action =
            ActionPerformed::new(actor, "finance.category.update", "category", category.id())
                .before(before)
                .after(snapshot::category(&category));
        accepted(self.category_repository.update(&category, &action).await?)?;

        Ok(UpdateCategoryResponse { data: category })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{owner, rule_code};
    use crate::application::usecases::system_category;
    use crate::enterprise::value_objects::SystemCategory;

    #[tokio::test]
    async fn renames_a_system_category_but_not_to_a_name_in_use() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let freight = system_category(
            fake.as_ref(),
            &shared_kernel::Actor::system(None, company_id),
            SystemCategory::Freight,
        )
        .await
        .unwrap();
        let usecase = UpdateCategoryUseCase::new(fake.clone());

        let renamed = usecase
            .handle(
                &owner(company_id),
                UpdateCategoryRequest {
                    id: freight,
                    name: "Fretes".into(),
                },
            )
            .await;
        let taken = usecase
            .handle(
                &owner(company_id),
                UpdateCategoryRequest {
                    id: freight,
                    name: "Energia".into(),
                },
            )
            .await;

        assert_eq!(renamed.unwrap().data.name(), "Fretes");
        assert_eq!(rule_code(&taken), Some("name_in_use"));
    }
}
