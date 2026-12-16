use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use super::require_read;
use crate::application::repositories::traits::manual_discount_kind_repository::{
    ManualDiscountKindFilter, ManualDiscountKindRepository, ManualDiscountKindView,
};
use crate::application::usecases::name_search;

#[derive(Default)]
pub struct ListManualDiscountKindsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub search: Option<String>,
    pub moisture: Option<bool>,
}

pub struct ListManualDiscountKindsResponse {
    pub data: Vec<ManualDiscountKindView>,
    pub meta: PageMeta,
}

pub struct ListManualDiscountKindsUseCase {
    kind_repository: Arc<dyn ManualDiscountKindRepository>,
}

impl ListManualDiscountKindsUseCase {
    pub fn new(kind_repository: Arc<dyn ManualDiscountKindRepository>) -> Self {
        Self { kind_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListManualDiscountKindsRequest,
    ) -> Result<ListManualDiscountKindsResponse, UseCaseError> {
        require_read(actor)?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let filter = ManualDiscountKindFilter {
            search: name_search(request.search.as_deref())?,
            moisture: request.moisture,
        };
        let kinds = self
            .kind_repository
            .list(actor.company_id(), &filter, &page)
            .await?;
        Ok(ListManualDiscountKindsResponse {
            data: kinds.items,
            meta: PageMeta::new(&page, kinds.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, integration, member, owner};
    use crate::application::usecases::manual_discount_kind::test_kind;

    async fn list(
        world: &World,
        actor: &Actor,
        request: ListManualDiscountKindsRequest,
    ) -> ListManualDiscountKindsResponse {
        ListManualDiscountKindsUseCase::new(world.store.clone())
            .handle(actor, request)
            .await
            .unwrap()
    }

    fn names(response: &ListManualDiscountKindsResponse) -> Vec<&str> {
        response
            .data
            .iter()
            .filter_map(|view| view.kind.name())
            .collect()
    }

    #[tokio::test]
    async fn lists_only_the_company_kinds_by_name_with_search_and_moisture_filters() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let creator = owner(world.company_id);
        test_kind(&world.store, &creator, "Umidade", true).await;
        test_kind(&world.store, &creator, "Impureza", false).await;
        test_kind(&world.store, &owner(Uuid::now_v7()), "Ardidos", false).await;
        let reader = member(world.company_id, &["manual_ticket:create"]);

        let all = list(&world, &reader, ListManualDiscountKindsRequest::default()).await;
        let moisture = list(
            &world,
            &reader,
            ListManualDiscountKindsRequest {
                moisture: Some(true),
                ..ListManualDiscountKindsRequest::default()
            },
        )
        .await;
        let searched = list(
            &world,
            &reader,
            ListManualDiscountKindsRequest {
                search: Some("IMPURÊ".to_string()),
                ..ListManualDiscountKindsRequest::default()
            },
        )
        .await;

        assert_eq!(names(&all), ["Impureza", "Umidade"]);
        assert_eq!(all.meta.total, 2);
        assert_eq!(names(&moisture), ["Umidade"]);
        assert_eq!(names(&searched), ["Impureza"]);
    }

    #[tokio::test]
    async fn an_integration_key_never_lists_the_kinds() {
        let world = World::new();

        assert!(matches!(
            ListManualDiscountKindsUseCase::new(world.store.clone())
                .handle(
                    &integration(world.company_id, &["discount_alias:read"]),
                    ListManualDiscountKindsRequest::default()
                )
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[tokio::test]
    async fn a_member_without_a_reading_permission_is_forbidden() {
        let world = World::new();

        assert!(matches!(
            ListManualDiscountKindsUseCase::new(world.store.clone())
                .handle(
                    &member(world.company_id, &["discount_alias:update"]),
                    ListManualDiscountKindsRequest::default()
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
