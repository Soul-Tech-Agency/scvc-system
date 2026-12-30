use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::labels;
use crate::application::repositories::traits::discount_alias_repository::{
    DiscountAliasFilter, DiscountAliasRepository,
};
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::{AliasLabels, name_search};
use crate::enterprise::entities::discount_alias::DiscountAlias;

#[derive(Default)]
pub struct ListDiscountAliasesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub scale_id: Option<Uuid>,
    pub search: Option<String>,
    pub moisture: Option<bool>,
    pub impurity: Option<bool>,
}

pub struct ListDiscountAliasesResponse {
    pub data: Vec<DiscountAlias>,
    pub labels: AliasLabels,
    pub meta: PageMeta,
}

pub struct ListDiscountAliasesUseCase {
    discount_alias_repository: Arc<dyn DiscountAliasRepository>,
    scale_repository: Arc<dyn ScaleRepository>,
}

impl ListDiscountAliasesUseCase {
    pub fn new(
        discount_alias_repository: Arc<dyn DiscountAliasRepository>,
        scale_repository: Arc<dyn ScaleRepository>,
    ) -> Self {
        Self {
            discount_alias_repository,
            scale_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListDiscountAliasesRequest,
    ) -> Result<ListDiscountAliasesResponse, UseCaseError> {
        actor.require("discount_alias:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let filter = DiscountAliasFilter {
            scale_id: request.scale_id,
            search: name_search(request.search.as_deref())?,
            moisture: request.moisture,
            impurity: request.impurity,
        };

        let aliases = self
            .discount_alias_repository
            .list(actor.company_id(), &filter, &page)
            .await?;
        let references: Vec<&DiscountAlias> = aliases.items.iter().collect();
        let labels = labels(
            self.scale_repository.as_ref(),
            actor.company_id(),
            &references,
        )
        .await?;

        Ok(ListDiscountAliasesResponse {
            data: aliases.items,
            labels,
            meta: PageMeta::new(&page, aliases.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use rust_decimal::Decimal;

    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};
    use crate::application::usecases::ticket::register::ImportedDiscountRequest;

    fn usecase(world: &World) -> ListDiscountAliasesUseCase {
        ListDiscountAliasesUseCase::new(world.store.clone(), world.store.clone())
    }

    #[tokio::test]
    async fn every_discount_kind_the_scale_sends_appears_and_is_searchable() {
        let world = World::new();
        let mut request = world.request();
        request.discounts.push(ImportedDiscountRequest {
            external_id: "9".to_string(),
            name: "Grãos ardidos".to_string(),
            measured_value: None,
            discount_percentage: None,
            weight_kg: Decimal::from(100),
        });
        world.import_request(request).await;

        let all = usecase(&world)
            .handle(
                &member(world.company_id, &["discount_alias:read"]),
                ListDiscountAliasesRequest::default(),
            )
            .await
            .unwrap();
        let searched = usecase(&world)
            .handle(
                &owner(world.company_id),
                ListDiscountAliasesRequest {
                    search: Some("GRAOS".to_string()),
                    ..ListDiscountAliasesRequest::default()
                },
            )
            .await
            .unwrap();

        assert_eq!(all.meta.total, 2);
        assert_eq!(searched.data.len(), 1);
        assert_eq!(searched.data[0].external_id(), "9");
        assert!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    ListDiscountAliasesRequest::default()
                )
                .await
                .unwrap()
                .data
                .is_empty()
        );
    }

    #[tokio::test]
    async fn the_search_also_matches_the_code_without_capitals_or_punctuation() {
        let world = World::new();
        let mut request = world.request();
        request.discounts.push(ImportedDiscountRequest {
            external_id: "UMD.2".to_string(),
            name: String::new(),
            measured_value: None,
            discount_percentage: None,
            weight_kg: Decimal::from(100),
        });
        world.import_request(request).await;

        for (search, expected) in [("umd2", "UMD.2"), ("Umd-", "UMD.2"), ("1", "1")] {
            let found = usecase(&world)
                .handle(
                    &member(world.company_id, &["discount_alias:read"]),
                    ListDiscountAliasesRequest {
                        search: Some(search.to_string()),
                        ..ListDiscountAliasesRequest::default()
                    },
                )
                .await
                .unwrap();
            let codes: Vec<&str> = found.data.iter().map(|alias| alias.external_id()).collect();
            assert_eq!(codes, [expected], "{search}");
        }
    }

    #[tokio::test]
    async fn the_code_search_matches_inside_the_code_and_keeps_the_scale_filter_and_the_company() {
        let world = World::new();
        let mut request = world.request();
        request.discounts.push(ImportedDiscountRequest {
            external_id: "UMD.2".to_string(),
            name: "Ardidos 1".to_string(),
            measured_value: None,
            discount_percentage: None,
            weight_kg: Decimal::from(100),
        });
        world.import_request(request).await;
        let search = |text: &str, scale_id: Option<Uuid>| ListDiscountAliasesRequest {
            search: Some(text.to_string()),
            scale_id,
            ..ListDiscountAliasesRequest::default()
        };
        let list = |request: ListDiscountAliasesRequest| async {
            let mut codes: Vec<String> = usecase(&world)
                .handle(&member(world.company_id, &["discount_alias:read"]), request)
                .await
                .unwrap()
                .data
                .iter()
                .map(|alias| alias.external_id().to_string())
                .collect();
            codes.sort();
            codes
        };

        assert_eq!(list(search("md2", None)).await, ["UMD.2"]);
        assert_eq!(
            list(search("1", None)).await,
            ["1", "UMD.2"],
            "the code of one and the name of the other"
        );
        assert_eq!(list(search("md2", Some(world.scale.id()))).await, ["UMD.2"]);
        assert!(list(search("md2", Some(Uuid::now_v7()))).await.is_empty());
        assert!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), search("md2", None))
                .await
                .unwrap()
                .data
                .is_empty()
        );
    }

    #[tokio::test]
    async fn requires_discount_alias_read() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &[]),
                    ListDiscountAliasesRequest::default()
                )
                .await,
            Err(UseCaseError::Forbidden("discount_alias:read"))
        ));
    }

    #[tokio::test]
    async fn pages_come_newest_first_and_stay_between_one_and_a_hundred() {
        let world = World::new();
        let mut request = world.request();
        request.discounts = ["1", "2", "3"]
            .into_iter()
            .map(|code| ImportedDiscountRequest {
                external_id: code.to_string(),
                name: format!("Desconto {code}"),
                measured_value: None,
                discount_percentage: None,
                weight_kg: Decimal::from(10),
            })
            .collect();
        world.import_request(request).await;
        let reader = owner(world.company_id);
        let list = usecase(&world);
        let page = |page: Option<u32>, per_page: Option<u32>| {
            list.handle(
                &reader,
                ListDiscountAliasesRequest {
                    page,
                    per_page,
                    ..ListDiscountAliasesRequest::default()
                },
            )
        };

        let first = page(Some(1), Some(2)).await.unwrap();
        let second = page(Some(2), Some(2)).await.unwrap();
        let defaults = page(None, None).await.unwrap();

        assert_eq!(first.data.len(), 2);
        assert_eq!(second.data.len(), 1);
        let mut every: Vec<_> = first.data.iter().chain(second.data.iter()).collect();
        every.dedup_by_key(|alias| alias.id());
        assert_eq!(every.len(), 3);
        assert!(every.windows(2).all(
            |pair| (pair[0].created_at(), pair[0].id()) > (pair[1].created_at(), pair[1].id())
        ));
        assert_eq!(
            (first.meta.page, first.meta.per_page, first.meta.total),
            (1, 2, 3)
        );
        assert_eq!((defaults.meta.page, defaults.meta.per_page), (1, 20));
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
