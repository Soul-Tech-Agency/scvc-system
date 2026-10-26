use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::DryerRepository;
use crate::enterprise::entities::dryer::Dryer;

pub struct ListDryersRequest {
    pub search: Option<String>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListDryersResponse {
    pub data: Vec<Dryer>,
    pub meta: PageMeta,
}

pub struct ListDryersUseCase {
    dryer_repository: Arc<dyn DryerRepository>,
}

impl ListDryersUseCase {
    pub fn new(dryer_repository: Arc<dyn DryerRepository>) -> Self {
        Self { dryer_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListDryersRequest,
    ) -> Result<ListDryersResponse, UseCaseError> {
        actor.require("dryer:read")?;

        let page = PageRequest::new(request.page, request.per_page)?;
        let search = request
            .search
            .as_deref()
            .map(str::trim)
            .filter(|search| !search.is_empty());
        let found = self
            .dryer_repository
            .list(actor.company_id(), search, &page)
            .await?;
        Ok(ListDryersResponse {
            meta: PageMeta::new(&page, found.total),
            data: found.items,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{World, member};

    #[tokio::test]
    async fn lists_the_dryers_not_removed_by_name_with_the_search() {
        let world = World::new();
        world.dryer("Secador 2");
        world.dryer("Secador 1");
        world.dryer("Fornalha");
        let mut removed = Dryer::new(world.company_id, "Secador 0", None).unwrap();
        removed.remove(Utc::now());
        world.store.add_dryer(removed);
        let usecase = ListDryersUseCase::new(world.store.clone());
        let actor = member(world.company_id, &["dryer:read"]);

        let response = usecase
            .handle(
                &actor,
                ListDryersRequest {
                    search: Some(" secador ".to_string()),
                    page: None,
                    per_page: None,
                },
            )
            .await
            .unwrap();

        let names: Vec<_> = response.data.iter().map(Dryer::name).collect();
        assert_eq!(names, ["Secador 1", "Secador 2"]);
        assert_eq!(response.meta.total, 2);
    }
}
