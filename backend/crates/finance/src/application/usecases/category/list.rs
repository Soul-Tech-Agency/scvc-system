use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::{CategoryFilter, CategoryRepository};
use crate::application::usecases::ensure_categories;
use crate::enterprise::entities::Category;
use crate::enterprise::value_objects::CategoryKind;

pub(crate) struct ListCategoriesRequest {
    pub(crate) kind: Option<String>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListCategoriesResponse {
    pub(crate) data: Vec<Category>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListCategoriesUseCase {
    category_repository: Arc<dyn CategoryRepository>,
}

impl ListCategoriesUseCase {
    pub(crate) fn new(category_repository: Arc<dyn CategoryRepository>) -> Self {
        Self {
            category_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListCategoriesRequest,
    ) -> Result<ListCategoriesResponse, UseCaseError> {
        actor.require("category:read")?;

        let filter = CategoryFilter {
            kind: request
                .kind
                .as_deref()
                .map(CategoryKind::parse)
                .transpose()?,
        };
        ensure_categories(self.category_repository.as_ref(), actor).await?;
        let page = self
            .category_repository
            .list(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListCategoriesResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::owner;

    #[tokio::test]
    async fn the_first_read_creates_the_defaults_once() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let usecase = ListCategoriesUseCase::new(fake.clone());
        let request = |kind: Option<&str>| ListCategoriesRequest {
            kind: kind.map(str::to_string),
            page: PageRequest::new(None, None).unwrap(),
        };

        let all = usecase
            .handle(&owner(company_id), request(None))
            .await
            .unwrap();
        let income = usecase
            .handle(&owner(company_id), request(Some("income")))
            .await
            .unwrap();

        assert_eq!(all.meta.total, 11);
        let seeds: Vec<_> = fake
            .actions()
            .into_iter()
            .filter(|a| a.action == "finance.category.seed")
            .collect();
        assert_eq!(seeds.len(), 1);
        assert_eq!(
            seeds[0].after.as_ref().map(|a| a["count"].clone()),
            Some(serde_json::json!(11))
        );
        assert_eq!(income.meta.total, 3);
        assert_eq!(all.data[0].kind(), CategoryKind::Expense);
    }
}
