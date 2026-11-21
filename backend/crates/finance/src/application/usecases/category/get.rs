use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::CategoryRepository;
use crate::application::usecases::ensure_categories;
use crate::enterprise::entities::Category;

pub(crate) struct GetCategoryRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetCategoryResponse {
    pub(crate) data: Category,
}

pub(crate) struct GetCategoryUseCase {
    category_repository: Arc<dyn CategoryRepository>,
}

impl GetCategoryUseCase {
    pub(crate) fn new(category_repository: Arc<dyn CategoryRepository>) -> Self {
        Self {
            category_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetCategoryRequest,
    ) -> Result<GetCategoryResponse, UseCaseError> {
        actor.require("category:read")?;

        ensure_categories(self.category_repository.as_ref(), actor.company_id()).await?;
        let data = self
            .category_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("category"))?;

        Ok(GetCategoryResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_not_found, owner};

    #[tokio::test]
    async fn an_unknown_category_is_not_found() {
        let result = GetCategoryUseCase::new(FakeFinance::new())
            .handle(
                &owner(Uuid::now_v7()),
                GetCategoryRequest { id: Uuid::now_v7() },
            )
            .await;
        assert!(is_not_found(&result));
    }
}
