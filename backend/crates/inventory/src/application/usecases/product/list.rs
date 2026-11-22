use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, parse_ids};

use crate::application::repositories::{ProductFilter, ProductRepository};
use crate::enterprise::entities::Product;
use crate::enterprise::value_objects::normalize_name;

pub(crate) struct ListProductsRequest {
    pub(crate) category: Option<String>,
    pub(crate) subcategory: Option<String>,
    pub(crate) search: Option<String>,
    pub(crate) ids: Option<String>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListProductsResponse {
    pub(crate) data: Vec<Product>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListProductsUseCase {
    product_repository: Arc<dyn ProductRepository>,
}

impl ListProductsUseCase {
    pub(crate) fn new(product_repository: Arc<dyn ProductRepository>) -> Self {
        Self { product_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListProductsRequest,
    ) -> Result<ListProductsResponse, UseCaseError> {
        actor.require("product:read")?;

        let filter = ProductFilter {
            category: request.category,
            subcategory: request.subcategory,
            search: request
                .search
                .as_deref()
                .map(normalize_name)
                .filter(|term| !term.is_empty()),
            ids: parse_ids(request.ids.as_deref())?,
        };
        let page = self
            .product_repository
            .list(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListProductsResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{invalid_field, is_forbidden, owner, restricted};
    use crate::enterprise::entities::product::tests::{diesel, soybean};

    fn request(category: Option<&str>, search: Option<&str>) -> ListProductsRequest {
        ListProductsRequest {
            category: category.map(str::to_string),
            subcategory: None,
            search: search.map(str::to_string),
            ids: None,
            page: PageRequest::new(None, None).unwrap(),
        }
    }

    #[tokio::test]
    async fn filters_by_category_and_searches_without_accents() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        fake.add_product(diesel(company_id));
        fake.add_product(soybean(company_id));
        fake.add_product(soybean(Uuid::now_v7()));
        let usecase = ListProductsUseCase::new(fake.clone());

        let grain = usecase
            .handle(&owner(company_id), request(Some("grain"), None))
            .await
            .unwrap();
        let search = usecase
            .handle(&owner(company_id), request(None, Some("DÍESEL")))
            .await
            .unwrap();

        assert_eq!(grain.meta.total, 1);
        assert_eq!(grain.data[0].name(), "Soja");
        assert_eq!(search.data.len(), 1);
        assert_eq!(search.data[0].name(), "Diesel S10");
    }

    #[tokio::test]
    async fn ids_returns_those_products_removed_or_not_with_the_other_filters() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let kept = soybean(company_id);
        let mut removed = diesel(company_id);
        removed.remove(chrono::Utc::now());
        let other = soybean(Uuid::now_v7());
        fake.add_product(kept.clone());
        fake.add_product(removed.clone());
        fake.add_product(other.clone());
        let usecase = ListProductsUseCase::new(fake.clone());
        let ids = format!("{},{},{}", kept.id(), removed.id(), other.id());

        let all = usecase
            .handle(&owner(company_id), request(None, None))
            .await
            .unwrap();
        let by_ids = usecase
            .handle(
                &owner(company_id),
                ListProductsRequest {
                    ids: Some(ids.clone()),
                    ..request(None, None)
                },
            )
            .await
            .unwrap();
        let fuel = usecase
            .handle(
                &owner(company_id),
                ListProductsRequest {
                    ids: Some(ids),
                    ..request(Some("fuel"), None)
                },
            )
            .await
            .unwrap();
        let bad = usecase
            .handle(
                &owner(company_id),
                ListProductsRequest {
                    ids: Some("1,2".into()),
                    ..request(None, None)
                },
            )
            .await;

        assert_eq!(all.data, vec![kept.clone()]);
        assert_eq!(by_ids.meta.total, 2);
        assert_eq!(fuel.data, vec![removed]);
        assert!(fuel.data[0].deleted_at().is_some());
        assert_eq!(invalid_field(&bad), Some("ids"));
    }

    #[tokio::test]
    async fn requires_product_read() {
        let result = ListProductsUseCase::new(FakeInventory::new())
            .handle(&restricted(Uuid::now_v7(), &[]), request(None, None))
            .await;

        assert!(is_forbidden(&result));
    }
}
