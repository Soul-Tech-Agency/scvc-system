use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use super::ScaleLabels;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::enterprise::entities::scale::Scale;

pub struct ListScalesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListScalesResponse {
    pub data: Vec<Scale>,
    pub labels: ScaleLabels,
    pub meta: PageMeta,
}

pub struct ListScalesUseCase {
    scale_repository: Arc<dyn ScaleRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl ListScalesUseCase {
    pub fn new(
        scale_repository: Arc<dyn ScaleRepository>,
        membership_directory: Arc<dyn MembershipDirectory>,
    ) -> Self {
        Self {
            scale_repository,
            membership_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListScalesRequest,
    ) -> Result<ListScalesResponse, UseCaseError> {
        actor.require("scale:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;

        let scales = self
            .scale_repository
            .list(actor.company_id(), &page)
            .await?;
        let references: Vec<&Scale> = scales.items.iter().collect();
        let labels = ScaleLabels::load(
            self.scale_repository.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &references,
        )
        .await?;

        Ok(ListScalesResponse {
            data: scales.items,
            labels,
            meta: PageMeta::new(&page, scales.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner, scale};

    fn usecase(world: &World) -> ListScalesUseCase {
        ListScalesUseCase::new(world.store.clone(), Arc::new(world.memberships()))
    }

    fn all() -> ListScalesRequest {
        ListScalesRequest {
            page: None,
            per_page: None,
        }
    }

    #[tokio::test]
    async fn lists_the_scales_of_the_company_by_name_without_the_removed() {
        let world = World::new();
        let filial = scale(world.company_id, "Balança da filial");
        let mut removed = scale(world.company_id, "Antiga");
        removed.remove();
        world.store.add_scale(filial.clone());
        world.store.add_scale(removed);
        world
            .store
            .add_scale(scale(Uuid::now_v7(), "Outra companhia"));

        let response = usecase(&world)
            .handle(&member(world.company_id, &["scale:read"]), all())
            .await
            .unwrap();

        assert_eq!(
            response.data.iter().map(Scale::name).collect::<Vec<_>>(),
            ["Balança da filial", "Balança da matriz"]
        );
        assert_eq!(response.meta.total, 2);
        assert_eq!(
            response
                .labels
                .responsible_name(world.scale.responsible_user_id()),
            Some("Ana Souza")
        );
    }

    #[tokio::test]
    async fn requires_scale_read() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(&member(world.company_id, &[]), all())
                .await,
            Err(UseCaseError::Forbidden("scale:read"))
        ));
        assert!(
            usecase(&world)
                .handle(&owner(world.company_id), all())
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn pages_come_in_name_order_and_stay_between_one_and_a_hundred() {
        let world = World::new();
        world
            .store
            .add_scale(scale(world.company_id, "Balança da filial"));
        world
            .store
            .add_scale(scale(world.company_id, "Balança do silo"));
        let reader = member(world.company_id, &["scale:read"]);
        let list = usecase(&world);
        let page = |page: Option<u32>, per_page: Option<u32>| {
            list.handle(&reader, ListScalesRequest { page, per_page })
        };

        let first = page(Some(1), Some(2)).await.unwrap();
        let second = page(Some(2), Some(2)).await.unwrap();
        let past_the_end = page(Some(3), Some(2)).await.unwrap();
        let defaults = page(None, None).await.unwrap();
        let largest = page(None, Some(100)).await.unwrap();

        let names = |response: &ListScalesResponse| {
            response
                .data
                .iter()
                .map(|scale| scale.name().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&first), ["Balança da filial", "Balança da matriz"]);
        assert_eq!(names(&second), ["Balança do silo"]);
        assert!(past_the_end.data.is_empty());
        assert_eq!(
            (first.meta.page, first.meta.per_page, first.meta.total),
            (1, 2, 3)
        );
        assert_eq!(past_the_end.meta.total, 3);
        assert_eq!((defaults.meta.page, defaults.meta.per_page), (1, 20));
        assert_eq!(largest.meta.per_page, 100);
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
