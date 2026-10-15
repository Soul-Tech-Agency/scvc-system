use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::{Repositories, ensure_categories};
use crate::enterprise::entities::category::Category;

pub struct GetCategoryRequest {
    pub id: Uuid,
}

pub struct GetCategoryResponse {
    pub data: Category,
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
            .ok_or(UseCaseError::NotFound("category"))?;

        Ok(GetCategoryResponse { data: category })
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
}
