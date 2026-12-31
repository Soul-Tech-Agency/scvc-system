use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TicketLabels, TicketSources};
use crate::application::repositories::traits::ticket_repository::{
    HeldTicket, PossibleDuplicate, RedoView, TicketRepository,
};
use crate::enterprise::entities::ticket::Ticket;

pub struct GetTicketRequest {
    pub id: Uuid,
}

pub struct GetTicketResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
    pub redos: Vec<RedoView>,
    pub possible_duplicates: Vec<PossibleDuplicate>,
    pub held: Vec<HeldTicket>,
}

pub struct GetTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

impl GetTicketUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTicketRequest,
    ) -> Result<GetTicketResponse, UseCaseError> {
        actor.require("ticket:read")?;

        let ticket = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        let mut labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        let redos = self
            .ticket_repository
            .find_redos(actor.company_id(), ticket.id())
            .await?;
        labels
            .load_redo_users(&self.sources, actor.company_id(), &redos)
            .await?;
        labels
            .load_exits(
                &self.sources,
                self.ticket_repository.as_ref(),
                actor.company_id(),
                &[&ticket],
            )
            .await?;
        let possible_duplicates = self
            .ticket_repository
            .possible_duplicates(actor.company_id(), &[ticket.id()])
            .await?;
        let held = self
            .ticket_repository
            .old_ones_in_review(actor.company_id(), &[ticket.id()])
            .await?;

        Ok(GetTicketResponse {
            data: ticket,
            labels,
            redos,
            possible_duplicates,
            held,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::ports::harvest_catalog::MovedStock;
    use crate::application::ports::product_catalog::CatalogProduct;
    use crate::application::usecases::fixtures::{World, member, owner};
    use crate::application::usecases::ticket::update::{UpdateTicketRequest, UpdateTicketUseCase};
    use crate::enterprise::value_objects::negative_balance::NegativeBalance;
    use crate::enterprise::value_objects::stock_status::StockStatus;

    fn usecase(world: &World) -> GetTicketUseCase {
        GetTicketUseCase::new(world.store.clone(), world.sources())
    }

    #[tokio::test]
    async fn returns_the_ticket_with_its_corrections_and_the_names_of_who_corrected() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let clerk = member(world.company_id, &["ticket:update"]);
        UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &clerk,
                UpdateTicketRequest {
                    tractor_plate: Some(None),
                    ..UpdateTicketRequest::new(ticket.id(), "Placa digitada errada")
                },
            )
            .await
            .unwrap();

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["ticket:read"]),
                GetTicketRequest { id: ticket.id() },
            )
            .await
            .unwrap();

        assert!(response.data.is_corrected());
        assert_eq!(response.data.corrections()[0].fields(), ["tractor_plate"]);
        assert_eq!(response.labels.user_name(clerk.user_id().unwrap()), None);
        assert_eq!(
            response.labels.user_name(world.scale.responsible_user_id()),
            Some("Ana Souza")
        );
    }

    #[tokio::test]
    async fn a_negative_balance_keeps_its_owner_and_product_when_the_codes_change() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Requested).await;
        let movement_id = Uuid::now_v7();
        world.store.update_ticket(ticket.id(), |ticket| {
            let negative = NegativeBalance::new(None, -2_540_500).unwrap();
            assert!(ticket.record_posted(movement_id, Some(negative)));
        });
        let joaos = MovedStock {
            product_id: world.diesel,
            owner_id: Some(world.joao),
        };
        let read = async |movement_id| {
            let harvests = world.harvests();
            let sources = TicketSources {
                harvests: Arc::new(harvests.moving(world.company_id, movement_id, joaos)),
                ..world.sources()
            };
            GetTicketUseCase::new(world.store.clone(), sources)
                .handle(
                    &member(world.company_id, &["ticket:read"]),
                    GetTicketRequest { id: ticket.id() },
                )
                .await
                .unwrap()
        };

        let known = read(movement_id).await;
        let unknown = read(Uuid::now_v7()).await;

        assert_eq!(known.labels.negative_balance_of(&known.data), Some(joaos));
        assert_eq!(known.labels.partner_name(world.joao), Some("João da Silva"));
        assert_eq!(known.labels.product_name(world.diesel), Some("Diesel S10"));
        assert_eq!(unknown.labels.negative_balance_of(&unknown.data), None);
    }

    #[tokio::test]
    async fn a_ticket_reader_gets_the_category_subcategory_and_unit_of_the_linked_product() {
        let world = World::new().linked();
        let ticket = world.import(&owner(world.company_id)).await;

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["ticket:read"]),
                GetTicketRequest { id: ticket.id() },
            )
            .await
            .unwrap();

        let product_id = response
            .labels
            .aliases()
            .product(response.data.product().unwrap().alias_id())
            .unwrap()
            .product_id()
            .unwrap();
        let product = response.labels.product(product_id).unwrap();
        assert_eq!(product.name, "Soja");
        assert_eq!(product.category, "grain");
        assert_eq!(product.subcategory.as_deref(), Some("soybean"));
        assert_eq!(product.unit, "kilogram");
    }

    fn soybean(world: &World, subcategory: Option<&str>) -> CatalogProduct {
        CatalogProduct {
            id: world.soybean,
            name: "Soja".to_string(),
            measured_in_kilograms: true,
            category: "grain".to_string(),
            subcategory: subcategory.map(str::to_string),
            unit: "kilogram".to_string(),
        }
    }

    async fn linked_product(world: &World, products: FakeProductCatalog) -> Option<CatalogProduct> {
        let ticket = world.import(&owner(world.company_id)).await;
        let sources = TicketSources {
            products: Arc::new(products),
            ..world.sources()
        };
        let response = GetTicketUseCase::new(world.store.clone(), sources)
            .handle(
                &member(world.company_id, &["ticket:read"]),
                GetTicketRequest { id: ticket.id() },
            )
            .await
            .unwrap();
        let alias = response
            .labels
            .aliases()
            .product(response.data.product().unwrap().alias_id())
            .unwrap();
        assert_eq!(alias.product_id(), Some(world.soybean));
        response.labels.product(world.soybean).cloned()
    }

    #[tokio::test]
    async fn a_linked_product_gone_from_the_catalog_has_no_category_subcategory_or_unit() {
        let world = World::new().linked();

        let product = linked_product(&world, FakeProductCatalog::default()).await;

        assert_eq!(product, None);
    }

    #[tokio::test]
    async fn a_product_of_another_company_has_no_category_subcategory_or_unit() {
        let world = World::new().linked();
        let catalog = FakeProductCatalog::default().with(Uuid::now_v7(), soybean(&world, None));

        let product = linked_product(&world, catalog).await;

        assert_eq!(product, None);
    }

    #[tokio::test]
    async fn a_product_without_subcategory_keeps_its_category_and_unit() {
        let world = World::new().linked();
        let catalog = FakeProductCatalog::default().with(world.company_id, soybean(&world, None));

        let product = linked_product(&world, catalog).await.unwrap();

        assert_eq!(product.category, "grain");
        assert_eq!(product.subcategory, None);
        assert_eq!(product.unit, "kilogram");
    }

    #[tokio::test]
    async fn a_removed_ticket_or_one_of_another_company_is_not_found() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;

        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), GetTicketRequest { id: ticket.id() })
                .await,
            Err(UseCaseError::NotFound("ticket"))
        ));
        world
            .store
            .update_ticket(ticket.id(), |ticket| ticket.remove_for_test());
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    GetTicketRequest { id: ticket.id() }
                )
                .await,
            Err(UseCaseError::NotFound("ticket"))
        ));
    }

    #[tokio::test]
    async fn requires_ticket_read() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["scale:read"]),
                    GetTicketRequest { id: ticket.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("ticket:read"))
        ));
    }
}
