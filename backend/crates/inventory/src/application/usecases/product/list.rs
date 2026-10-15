use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::product_repository::{
    ProductFilter, ProductRepository,
};
use crate::application::usecases::CategoryFilter;
use crate::enterprise::entities::product::Product;
use crate::enterprise::value_objects::product::normalized_name::NormalizedName;

pub struct ListProductsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub category: Option<String>,
    pub subcategory: Option<String>,
    pub search: Option<String>,
}

pub struct ListProductsResponse {
    pub data: Vec<Product>,
    pub meta: PageMeta,
}

pub struct ListProductsUseCase {
    product_repository: Arc<dyn ProductRepository>,
}

impl ListProductsUseCase {
    pub fn new(product_repository: Arc<dyn ProductRepository>) -> Self {
        Self { product_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListProductsRequest,
    ) -> Result<ListProductsResponse, UseCaseError> {
        actor.require("product:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let categories =
            CategoryFilter::new(request.category.as_deref(), request.subcategory.as_deref())?;
        let filter = ProductFilter {
            category: categories.category,
            subcategory: categories.subcategory,
            search: request
                .search
                .as_deref()
                .map(NormalizedName::new)
                .filter(|search| !search.is_empty()),
        };

        let products = self
            .product_repository
            .list(actor.company_id(), &filter, &page)
            .await?;

        Ok(ListProductsResponse {
            data: products.items,
            meta: PageMeta::new(&page, products.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{diesel, member, soybean, urea};

    fn request(
        category: Option<&str>,
        subcategory: Option<&str>,
        search: Option<&str>,
    ) -> ListProductsRequest {
        ListProductsRequest {
            page: None,
            per_page: None,
            category: category.map(str::to_string),
            subcategory: subcategory.map(str::to_string),
            search: search.map(str::to_string),
        }
    }

    async fn names(company_id: Uuid, request: ListProductsRequest) -> Vec<String> {
        let mut removed = urea(company_id);
        removed.rename("Ureia velha").unwrap();
        removed.remove();
        let repository = Arc::new(FakeProductRepository::with(vec![
            soybean(company_id),
            diesel(company_id),
            urea(company_id),
            removed,
            diesel(Uuid::now_v7()),
        ]));
        ListProductsUseCase::new(repository)
            .handle(&member(company_id, &["product:read"]), request)
            .await
            .unwrap()
            .data
            .iter()
            .map(|product| product.name().to_string())
            .collect()
    }

    #[tokio::test]
    async fn lists_the_active_products_of_the_company_newest_first() {
        assert_eq!(
            names(Uuid::now_v7(), request(None, None, None)).await,
            ["Ureia 46%", "Diesel S10", "Soja"]
        );
    }

    #[tokio::test]
    async fn filters_by_category_and_sub_item() {
        let company_id = Uuid::now_v7();

        assert_eq!(
            names(company_id, request(Some("fuel"), None, None)).await,
            ["Diesel S10"]
        );
        assert_eq!(
            names(company_id, request(None, Some("soybean"), None)).await,
            ["Soja"]
        );
    }

    #[tokio::test]
    async fn searches_the_name_without_accents_or_case() {
        assert_eq!(
            names(Uuid::now_v7(), request(None, None, Some("URÉIA"))).await,
            ["Ureia 46%"]
        );
    }

    #[tokio::test]
    async fn a_blank_search_lists_everything() {
        assert_eq!(
            names(Uuid::now_v7(), request(None, None, Some(" % ")))
                .await
                .len(),
            3
        );
    }

    #[tokio::test]
    async fn rejects_an_unknown_category_or_sub_item() {
        let usecase = ListProductsUseCase::new(Arc::new(FakeProductRepository::default()));
        let actor = member(Uuid::now_v7(), &["product:read"]);

        for (request, expected) in [
            (request(Some("graos"), None, None), "category"),
            (request(Some("grain"), Some("urea"), None), "subcategory"),
        ] {
            match usecase.handle(&actor, request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                    assert_eq!(field, expected)
                }
                other => panic!("expected invalid, got {:?}", other.err()),
            }
        }
    }

    #[tokio::test]
    async fn paginates_with_the_total() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeProductRepository::with(vec![
            soybean(company_id),
            diesel(company_id),
            urea(company_id),
        ]));

        let response = ListProductsUseCase::new(repository)
            .handle(
                &member(company_id, &["product:read"]),
                ListProductsRequest {
                    page: Some(2),
                    per_page: Some(2),
                    category: None,
                    subcategory: None,
                    search: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert_eq!(response.meta.total, 3);
        assert_eq!(response.meta.page, 2);
    }

    #[tokio::test]
    async fn requires_product_read() {
        assert!(matches!(
            ListProductsUseCase::new(Arc::new(FakeProductRepository::default()))
                .handle(&member(Uuid::now_v7(), &[]), request(None, None, None))
                .await,
            Err(UseCaseError::Forbidden("product:read"))
        ));
    }
}
