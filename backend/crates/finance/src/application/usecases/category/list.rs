use shared_kernel::{Actor, PageMeta, UseCaseError};

use crate::application::usecases::{Repositories, ensure_categories, page, parse};
use crate::enterprise::entities::category::Category;

pub struct ListCategoriesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub kind: Option<String>,
}

pub struct ListCategoriesResponse {
    pub data: Vec<Category>,
    pub meta: PageMeta,
}

pub struct ListCategoriesUseCase {
    repositories: Repositories,
}

impl ListCategoriesUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListCategoriesRequest,
    ) -> Result<ListCategoriesResponse, UseCaseError> {
        actor.require("category:read")?;
        let page = page(request.page, request.per_page)?;
        let kind = parse(request.kind.as_deref())?;

        ensure_categories(&self.repositories, actor).await?;
        let categories = self
            .repositories
            .categories
            .list(actor.company_id(), kind, &page)
            .await?;

        Ok(ListCategoriesResponse {
            meta: PageMeta::new(&page, categories.total),
            data: categories.items,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    fn request(kind: Option<&str>) -> ListCategoriesRequest {
        ListCategoriesRequest {
            page: None,
            per_page: Some(100),
            kind: kind.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn the_first_read_creates_the_defaults_once() {
        let kit = Kit::new();
        let usecase = ListCategoriesUseCase::new(kit.repositories.clone());

        let first = usecase
            .handle(&kit.member(&["category:read"]), request(None))
            .await
            .unwrap();
        let second = usecase.handle(&kit.owner(), request(None)).await.unwrap();

        assert_eq!(first.meta.total, 11);
        assert_eq!(second.meta.total, 11);
        assert_eq!(
            kit.store.action_names(),
            ["finance.category.register_defaults"]
        );
        assert_eq!(first.data[0].name(), "Combustível");
        assert_eq!(first.data[10].name(), "Venda de grão");
    }

    #[tokio::test]
    async fn filters_by_kind() {
        let kit = Kit::new();

        let incomes = ListCategoriesUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), request(Some("income")))
            .await
            .unwrap();

        let names: Vec<&str> = incomes.data.iter().map(Category::name).collect();
        assert_eq!(
            names,
            [
                "Outras receitas",
                "Taxa de secagem e limpeza",
                "Venda de grão"
            ]
        );
    }

    #[tokio::test]
    async fn requires_category_read() {
        let kit = Kit::new();

        assert!(matches!(
            ListCategoriesUseCase::new(kit.repositories.clone())
                .handle(&kit.member(&[]), request(None))
                .await,
            Err(UseCaseError::Forbidden("category:read"))
        ));
        assert!(kit.store.state().categories.is_empty());
    }
}
