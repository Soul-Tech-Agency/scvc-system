use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::labels;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::repositories::traits::product_alias_repository::{
    ProductAliasFilter, ProductAliasRepository,
};
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::{AliasLabels, name_search};
use crate::enterprise::entities::product_alias::ProductAlias;

#[derive(Default)]
pub struct ListProductAliasesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub scale_id: Option<Uuid>,
    pub linked: Option<bool>,
    pub product_id: Option<Uuid>,
    pub no_stock: Option<bool>,
    pub search: Option<String>,
}

pub struct ListProductAliasesResponse {
    pub data: Vec<ProductAlias>,
    pub labels: AliasLabels,
    pub meta: PageMeta,
}

pub struct ListProductAliasesUseCase {
    product_alias_repository: Arc<dyn ProductAliasRepository>,
    scale_repository: Arc<dyn ScaleRepository>,
    product_catalog: Arc<dyn ProductCatalog>,
}

impl ListProductAliasesUseCase {
    pub fn new(
        product_alias_repository: Arc<dyn ProductAliasRepository>,
        scale_repository: Arc<dyn ScaleRepository>,
        product_catalog: Arc<dyn ProductCatalog>,
    ) -> Self {
        Self {
            product_alias_repository,
            scale_repository,
            product_catalog,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListProductAliasesRequest,
    ) -> Result<ListProductAliasesResponse, UseCaseError> {
        actor.require("product_alias:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let filter = ProductAliasFilter {
            scale_id: request.scale_id,
            linked: request.linked,
            product_id: request.product_id,
            no_stock: request.no_stock,
            search: name_search(request.search.as_deref())?,
        };

        let aliases = self
            .product_alias_repository
            .list(actor.company_id(), &filter, &page)
            .await?;
        let references: Vec<&ProductAlias> = aliases.items.iter().collect();
        let labels = labels(
            self.scale_repository.as_ref(),
            self.product_catalog.as_ref(),
            actor.company_id(),
            &references,
        )
        .await?;

        Ok(ListProductAliasesResponse {
            data: aliases.items,
            labels,
            meta: PageMeta::new(&page, aliases.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};

    fn usecase(world: &World) -> ListProductAliasesUseCase {
        ListProductAliasesUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.products()),
        )
    }

    async fn codes(world: &World, request: ListProductAliasesRequest) -> Vec<String> {
        usecase(world)
            .handle(&member(world.company_id, &["product_alias:read"]), request)
            .await
            .unwrap()
            .data
            .iter()
            .map(|alias| alias.external_id().to_string())
            .collect()
    }

    #[tokio::test]
    async fn filters_by_link_product_and_a_search_without_accents() {
        let world = World::new().linked();
        let mut request = world.request();
        request.external_id = "9002".to_string();
        request.product = Some(
            crate::application::usecases::ticket::register::ImportedCodeRequest {
                external_id: "4".to_string(),
                name: "MILHO EM GRÃO".to_string(),
            },
        );
        world.import_request(request).await;

        assert_eq!(
            codes(
                &world,
                ListProductAliasesRequest {
                    linked: Some(false),
                    ..ListProductAliasesRequest::default()
                }
            )
            .await,
            ["4"]
        );
        assert_eq!(
            codes(
                &world,
                ListProductAliasesRequest {
                    product_id: Some(world.soybean),
                    ..ListProductAliasesRequest::default()
                }
            )
            .await,
            ["3"]
        );
        assert_eq!(
            codes(
                &world,
                ListProductAliasesRequest {
                    search: Some("milho em grao".to_string()),
                    scale_id: Some(world.scale.id()),
                    ..ListProductAliasesRequest::default()
                }
            )
            .await,
            ["4"]
        );
    }

    #[tokio::test]
    async fn the_search_also_matches_the_code_without_accents_capitals_or_punctuation() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let mut request = world.request();
        request.external_id = "9002".to_string();
        request.product = Some(
            crate::application::usecases::ticket::register::ImportedCodeRequest {
                external_id: "GRÃO-01".to_string(),
                name: String::new(),
            },
        );
        world.import_request(request).await;

        for (search, expected) in [("grao01", "GRÃO-01"), ("Grao-0", "GRÃO-01"), ("3", "3")] {
            assert_eq!(
                codes(
                    &world,
                    ListProductAliasesRequest {
                        search: Some(search.to_string()),
                        ..ListProductAliasesRequest::default()
                    }
                )
                .await,
                [expected],
                "{search}"
            );
        }
    }

    #[tokio::test]
    async fn the_code_search_keeps_the_other_filters_and_stays_inside_the_company() {
        let world = World::new().linked();
        world.import(&owner(world.company_id)).await;
        let mut request = world.request();
        request.external_id = "9002".to_string();
        request.product = Some(
            crate::application::usecases::ticket::register::ImportedCodeRequest {
                external_id: "GRÃO-01".to_string(),
                name: String::new(),
            },
        );
        world.import_request(request).await;
        let search = |text: &str| ListProductAliasesRequest {
            search: Some(text.to_string()),
            ..ListProductAliasesRequest::default()
        };

        assert_eq!(codes(&world, search("o01")).await, ["GRÃO-01"]);
        assert_eq!(
            codes(
                &world,
                ListProductAliasesRequest {
                    linked: Some(true),
                    ..search("grao01")
                }
            )
            .await,
            Vec::<String>::new()
        );
        assert_eq!(
            codes(
                &world,
                ListProductAliasesRequest {
                    linked: Some(false),
                    ..search("grao01")
                }
            )
            .await,
            ["GRÃO-01"]
        );
        assert_eq!(
            codes(
                &world,
                ListProductAliasesRequest {
                    scale_id: Some(Uuid::now_v7()),
                    ..search("grao01")
                }
            )
            .await,
            Vec::<String>::new()
        );
        assert!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), search("grao01"))
                .await
                .unwrap()
                .data
                .is_empty()
        );
    }

    #[tokio::test]
    async fn the_product_details_come_only_for_the_linked_codes() {
        let world = World::new().linked();
        let mut request = world.request();
        request.external_id = "9002".to_string();
        request.product = Some(
            crate::application::usecases::ticket::register::ImportedCodeRequest {
                external_id: "4".to_string(),
                name: "MILHO".to_string(),
            },
        );
        world.import_request(request).await;

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                ListProductAliasesRequest::default(),
            )
            .await
            .unwrap();

        let linked: Vec<_> = response
            .data
            .iter()
            .map(|alias| {
                (
                    alias.external_id(),
                    alias
                        .product_id()
                        .and_then(|id| response.labels.product(id)),
                )
            })
            .collect();
        assert_eq!(linked.len(), 2);
        for (code, product) in linked {
            match code {
                "3" => {
                    let product = product.unwrap();
                    assert_eq!(product.category, "grain");
                    assert_eq!(product.subcategory.as_deref(), Some("soybean"));
                    assert_eq!(product.unit, "kilogram");
                }
                _ => assert_eq!(product, None, "{code}"),
            }
        }
    }

    #[tokio::test]
    async fn requires_product_alias_read() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["product_alias:update"]),
                    ListProductAliasesRequest::default()
                )
                .await,
            Err(UseCaseError::Forbidden("product_alias:read"))
        ));
    }

    #[tokio::test]
    async fn pages_come_newest_first_and_stay_between_one_and_a_hundred() {
        let world = World::new();
        for (index, code) in ["1", "2", "3"].into_iter().enumerate() {
            let mut request = world.request();
            request.external_id = format!("{}", 9000 + index);
            request.product = Some(
                crate::application::usecases::ticket::register::ImportedCodeRequest {
                    external_id: code.to_string(),
                    name: format!("Produto {code}"),
                },
            );
            world.import_request(request).await;
        }
        let reader = member(world.company_id, &["product_alias:read"]);
        let list = usecase(&world);
        let page = |page: Option<u32>, per_page: Option<u32>| {
            list.handle(
                &reader,
                ListProductAliasesRequest {
                    page,
                    per_page,
                    ..ListProductAliasesRequest::default()
                },
            )
        };
        let codes = |response: &ListProductAliasesResponse| {
            response
                .data
                .iter()
                .map(|alias| alias.external_id().to_string())
                .collect::<Vec<_>>()
        };

        let first = page(Some(1), Some(2)).await.unwrap();
        let second = page(Some(2), Some(2)).await.unwrap();
        let past_the_end = page(Some(3), Some(2)).await.unwrap();
        let defaults = page(None, None).await.unwrap();

        assert_eq!(codes(&first), ["3", "2"]);
        assert_eq!(codes(&second), ["1"]);
        assert!(past_the_end.data.is_empty());
        assert_eq!(
            (first.meta.page, first.meta.per_page, first.meta.total),
            (1, 2, 3)
        );
        assert_eq!((defaults.meta.page, defaults.meta.per_page), (1, 20));
        assert!(page(None, Some(100)).await.is_ok());
        for (bad_page, bad_per_page, field) in [
            (Some(0), None, "page"),
            (None, Some(0), "per_page"),
            (None, Some(101), "per_page"),
        ] {
            match page(bad_page, bad_per_page).await {
                Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                    field: actual,
                    ..
                })) => assert_eq!(actual, field),
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
    }
}
