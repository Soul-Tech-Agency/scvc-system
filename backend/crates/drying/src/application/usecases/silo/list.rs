use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::SiloRepository;
use crate::enterprise::entities::silo::Silo;

pub struct ListSilosRequest {
    pub search: Option<String>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListSilosResponse {
    pub data: Vec<Silo>,
    pub meta: PageMeta,
}

pub struct ListSilosUseCase {
    silo_repository: Arc<dyn SiloRepository>,
}

impl ListSilosUseCase {
    pub fn new(silo_repository: Arc<dyn SiloRepository>) -> Self {
        Self { silo_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListSilosRequest,
    ) -> Result<ListSilosResponse, UseCaseError> {
        actor.require("dryer:read")?;

        let page = PageRequest::new(request.page, request.per_page)?;
        let search = request
            .search
            .as_deref()
            .map(str::trim)
            .filter(|search| !search.is_empty());
        let found = self
            .silo_repository
            .list(actor.company_id(), search, &page)
            .await?;
        Ok(ListSilosResponse {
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
    async fn lists_the_silos_not_removed_by_name_with_the_search() {
        let world = World::new();
        world.silo("Silo 2");
        world.silo("Silo 1");
        world.silo("Pulmão");
        let mut removed = Silo::new(world.company_id, "Silo 0").unwrap();
        removed.remove(Utc::now());
        world.store.add_silo(removed);
        let usecase = ListSilosUseCase::new(world.store.clone());
        let actor = member(world.company_id, &["dryer:read"]);

        let response = usecase
            .handle(
                &actor,
                ListSilosRequest {
                    search: Some(" silo ".to_string()),
                    page: None,
                    per_page: None,
                },
            )
            .await
            .unwrap();

        let names: Vec<_> = response.data.iter().map(Silo::name).collect();
        assert_eq!(names, ["Silo 1", "Silo 2"]);
        assert_eq!(response.meta.total, 2);
    }
}
