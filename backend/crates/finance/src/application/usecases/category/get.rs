use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::hides_payroll;
use crate::application::repositories::traits::settlement_repository::ForgivenPayables;
use crate::application::usecases::{Repositories, ensure_categories};
use crate::enterprise::entities::category::Category;

pub struct GetCategoryRequest {
    pub id: Uuid,
}

pub struct GetCategoryResponse {
    pub data: Category,
    pub forgiven_payables: Option<ForgivenPayables>,
}

pub struct GetCategoryUseCase {
    repositories: Repositories,
}

impl GetCategoryUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetCategoryRequest,
    ) -> Result<GetCategoryResponse, UseCaseError> {
        actor.require("category:read")?;

        ensure_categories(&self.repositories, actor).await?;
        let category = self
            .repositories
            .categories
            .find(actor.company_id(), request.id)
            .await?
            .filter(|category| !category.is_payroll() || !hides_payroll(actor))
            .ok_or(UseCaseError::NotFound("category"))?;

        let forgiven_payables = if actor.is_owner() {
            Some(
                self.repositories
                    .settlements
                    .forgiven_payables(actor.company_id(), category.id())
                    .await?,
            )
        } else {
            None
        };

        Ok(GetCategoryResponse {
            data: category,
            forgiven_payables,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn gets_a_category_of_the_company() {
        let kit = Kit::new();
        let energy = kit.expense();
        let other = Kit::new().expense();
        let usecase = GetCategoryUseCase::new(kit.repositories.clone());

        assert_eq!(
            usecase
                .handle(
                    &kit.member(&["category:read"]),
                    GetCategoryRequest { id: energy.id() }
                )
                .await
                .unwrap()
                .data,
            energy
        );
        assert!(matches!(
            usecase
                .handle(&kit.owner(), GetCategoryRequest { id: other.id() })
                .await,
            Err(UseCaseError::NotFound("category"))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&[]), GetCategoryRequest { id: energy.id() })
                .await,
            Err(UseCaseError::Forbidden("category:read"))
        ));
    }

    #[tokio::test]
    async fn forgiven_payables_are_shown_to_owners_only() {
        use crate::application::usecases::not_charged::origin_guard::testing::not_charge;
        use crate::enterprise::value_objects::title_kind::TitleKind;

        let kit = Kit::new();
        let energy = kit.expense().id();
        let usecase = GetCategoryUseCase::new(kit.repositories.clone());
        let get = |actor| {
            let usecase = &usecase;
            async move {
                usecase
                    .handle(&actor, GetCategoryRequest { id: energy })
                    .await
                    .unwrap()
                    .forgiven_payables
            }
        };
        assert_eq!(
            get(kit.owner()).await,
            Some(ForgivenPayables {
                count: 0,
                amount: 0
            })
        );

        let title = kit.manual_title(TitleKind::Payable, "2026-12-31", 1_000);
        not_charge(&kit, &title, 700).await;

        assert_eq!(
            get(kit.owner()).await,
            Some(ForgivenPayables {
                count: 1,
                amount: 700
            })
        );
        assert_eq!(
            get(kit.member(&["category:read", "title:read"])).await,
            None
        );
    }
}
