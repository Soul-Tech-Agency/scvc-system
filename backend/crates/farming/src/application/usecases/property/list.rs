use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, UseCaseError};

use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::application::usecases::{page_request, search};
use crate::enterprise::entities::property::Property;

pub struct ListPropertiesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub search: Option<String>,
}

pub struct ListPropertiesResponse {
    pub data: Vec<Property>,
    pub meta: PageMeta,
}

pub struct ListPropertiesUseCase {
    property_repository: Arc<dyn PropertyRepository>,
}

impl ListPropertiesUseCase {
    pub fn new(property_repository: Arc<dyn PropertyRepository>) -> Self {
        Self {
            property_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPropertiesRequest,
    ) -> Result<ListPropertiesResponse, UseCaseError> {
        actor.require("field:read")?;
        let page = page_request(request.page, request.per_page)?;
        let search = search(request.search.as_deref())?;

        let properties = self
            .property_repository
            .list(actor.company_id(), search.as_deref(), &page)
            .await?;

        Ok(ListPropertiesResponse {
            data: properties.items,
            meta: PageMeta::new(&page, properties.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    #[tokio::test]
    async fn lists_the_companys_properties_by_name_without_the_removed_and_filters_by_name() {
        let world = World::new();
        let zebu = world.property("Zebu");
        let parauna = world.property("Paraúna");
        world.removed_property("Antiga");
        World::new().property("Outra");
        let usecase = ListPropertiesUseCase::new(world.store.clone());
        let request = |search: Option<&str>| ListPropertiesRequest {
            page: None,
            per_page: None,
            search: search.map(str::to_string),
        };

        let all = usecase.handle(&world.owner(), request(None)).await.unwrap();
        let found = usecase
            .handle(&world.owner(), request(Some("para")))
            .await
            .unwrap();

        assert_eq!(all.data, vec![parauna.clone(), zebu]);
        assert_eq!(all.meta.total, 2);
        assert_eq!(found.data, vec![parauna]);
    }
}
