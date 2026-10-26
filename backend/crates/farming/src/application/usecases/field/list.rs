use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::field_repository::{FieldFilter, FieldRepository};
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::application::usecases::{FieldDetails, field_details, page_request, search};

pub struct ListFieldsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub property_id: Option<Uuid>,
    pub without_property: bool,
    pub search: Option<String>,
}

pub struct ListFieldsResponse {
    pub data: Vec<FieldDetails>,
    pub meta: PageMeta,
}

pub struct ListFieldsUseCase {
    property_repository: Arc<dyn PropertyRepository>,
    field_repository: Arc<dyn FieldRepository>,
}

impl ListFieldsUseCase {
    pub fn new(
        property_repository: Arc<dyn PropertyRepository>,
        field_repository: Arc<dyn FieldRepository>,
    ) -> Self {
        Self {
            property_repository,
            field_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListFieldsRequest,
    ) -> Result<ListFieldsResponse, UseCaseError> {
        actor.require("field:read")?;
        let page = page_request(request.page, request.per_page)?;
        let filter = FieldFilter {
            property_id: request.property_id,
            without_property: request.without_property,
            search: search(request.search.as_deref())?,
        };

        let fields = self
            .field_repository
            .list(actor.company_id(), &filter, &page)
            .await?;

        Ok(ListFieldsResponse {
            data: field_details(
                self.property_repository.as_ref(),
                actor.company_id(),
                fields.items,
            )
            .await?,
            meta: PageMeta::new(&page, fields.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn request() -> ListFieldsRequest {
        ListFieldsRequest {
            page: None,
            per_page: None,
            property_id: None,
            without_property: false,
            search: None,
        }
    }

    fn names(response: &ListFieldsResponse) -> Vec<&str> {
        response
            .data
            .iter()
            .map(|details| details.field.name())
            .collect()
    }

    #[tokio::test]
    async fn lists_by_property_name_without_property_first_then_by_name_and_filters() {
        let world = World::new();
        let zebu = world.property("Zebu");
        let parauna = world.property("Paraúna");
        world.field(Some(&zebu), "Talhão A", 10_000);
        world.field(Some(&parauna), "Talhão B", 10_000);
        world.field(Some(&parauna), "Talhão A", 10_000);
        world.field(None, "Talhão C", 10_000);
        world.removed_field(None, "Talhão Z");
        World::new().field(None, "Outro", 10_000);
        let usecase = ListFieldsUseCase::new(world.store.clone(), world.store.clone());

        let all = usecase.handle(&world.owner(), request()).await.unwrap();
        let of_parauna = usecase
            .handle(
                &world.owner(),
                ListFieldsRequest {
                    property_id: Some(parauna.id()),
                    ..request()
                },
            )
            .await
            .unwrap();
        let without = usecase
            .handle(
                &world.owner(),
                ListFieldsRequest {
                    without_property: true,
                    ..request()
                },
            )
            .await
            .unwrap();
        let searched = usecase
            .handle(
                &world.owner(),
                ListFieldsRequest {
                    search: Some("talhão b".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(
            names(&all),
            ["Talhão C", "Talhão A", "Talhão B", "Talhão A"]
        );
        assert_eq!(all.data[1].property_name.as_deref(), Some("Paraúna"));
        assert_eq!(all.meta.total, 4);
        assert_eq!(names(&of_parauna), ["Talhão A", "Talhão B"]);
        assert_eq!(names(&without), ["Talhão C"]);
        assert_eq!(names(&searched), ["Talhão B"]);
    }
}
