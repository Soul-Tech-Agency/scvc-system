use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::CategoryRepository;
use crate::application::usecases::{accepted, ensure_categories, snapshot};
use crate::enterprise::entities::Category;

pub(crate) struct RemoveCategoryRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct RemoveCategoryResponse {
    pub(crate) data: Category,
}

pub(crate) struct RemoveCategoryUseCase {
    category_repository: Arc<dyn CategoryRepository>,
}

impl RemoveCategoryUseCase {
    pub(crate) fn new(category_repository: Arc<dyn CategoryRepository>) -> Self {
        Self {
            category_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RemoveCategoryRequest,
    ) -> Result<RemoveCategoryResponse, UseCaseError> {
        actor.require("category:delete")?;

        ensure_categories(self.category_repository.as_ref(), actor).await?;
        let mut category = self
            .category_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("category"))?;
        let before = snapshot::category(&category);
        category.remove(Utc::now())?;

        let action =
            ActionPerformed::new(actor, "finance.category.remove", "category", category.id())
                .before(before)
                .after(snapshot::category(&category));
        accepted(self.category_repository.remove(&category, &action).await?)?;

        Ok(RemoveCategoryResponse { data: category })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{owner, rule_code};
    use crate::application::usecases::system_category;
    use crate::enterprise::entities::Title;
    use crate::enterprise::entities::title::tests::title;
    use crate::enterprise::value_objects::{CategoryKind, SystemCategory, TitleKind, TitleOrigin};

    #[tokio::test]
    async fn refuses_a_system_category_and_one_in_use() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let freight = system_category(
            fake.as_ref(),
            &shared_kernel::Actor::system(None, company_id),
            SystemCategory::Freight,
        )
        .await
        .unwrap();
        let energy = fake
            .state()
            .categories
            .iter()
            .find(|c| c.name() == "Energia")
            .map(|c| c.id())
            .unwrap();
        let salaries = fake
            .state()
            .categories
            .iter()
            .find(|c| c.name() == "Salários" && c.kind() == CategoryKind::Expense)
            .map(|c| c.id())
            .unwrap();
        let used = title(
            company_id,
            TitleKind::Payable,
            TitleOrigin::Manual,
            &[("2026-02-01", 10)],
        );
        fake.add_title(
            Title::restore(
                used.id(),
                company_id,
                used.kind(),
                used.partner_id(),
                used.description(),
                energy,
                used.origin(),
                used.installments().to_vec(),
                0,
                used.created_at(),
                None,
            )
            .unwrap(),
        );
        let usecase = RemoveCategoryUseCase::new(fake.clone());

        let system = usecase
            .handle(&owner(company_id), RemoveCategoryRequest { id: freight })
            .await;
        let in_use = usecase
            .handle(&owner(company_id), RemoveCategoryRequest { id: energy })
            .await;
        let free = usecase
            .handle(&owner(company_id), RemoveCategoryRequest { id: salaries })
            .await;

        assert_eq!(rule_code(&system), Some("system_category"));
        assert_eq!(rule_code(&in_use), Some("category_in_use"));
        assert!(free.unwrap().data.deleted_at().is_some());
    }
}
