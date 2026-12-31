use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::discount_alias_repository::{
    DiscountAliasRepository, ReceivedTickets,
};

pub struct ReceivedTicketsRequest {
    pub id: Uuid,
    pub moisture: bool,
}

pub struct ReceivedTicketsResponse {
    pub data: ReceivedTickets,
}

pub struct ReceivedTicketsUseCase {
    discount_alias_repository: Arc<dyn DiscountAliasRepository>,
}

impl ReceivedTicketsUseCase {
    pub fn new(discount_alias_repository: Arc<dyn DiscountAliasRepository>) -> Self {
        Self {
            discount_alias_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReceivedTicketsRequest,
    ) -> Result<ReceivedTicketsResponse, UseCaseError> {
        actor.require("discount_alias:update")?;
        actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;

        self.discount_alias_repository
            .find_scale_alias(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("discount_alias"))?;
        Ok(ReceivedTicketsResponse {
            data: self
                .discount_alias_repository
                .received_tickets(actor.company_id(), request.id, request.moisture)
                .await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, integration, member, owner};

    async fn count(
        world: &World,
        actor: &Actor,
        moisture: bool,
    ) -> Result<ReceivedTickets, UseCaseError> {
        let id = world.store.discount_aliases()[0].id();
        ReceivedTicketsUseCase::new(world.store.clone())
            .handle(actor, ReceivedTicketsRequest { id, moisture })
            .await
            .map(|response| response.data)
    }

    #[tokio::test]
    async fn counts_the_received_tickets_the_mark_would_change() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let who = member(world.company_id, &["discount_alias:update"]);

        assert_eq!(count(&world, &who, true).await.unwrap().tickets, 1);
        assert_eq!(count(&world, &who, false).await.unwrap().tickets, 0);
    }

    #[tokio::test]
    async fn needs_the_permission_a_person_and_the_same_company() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;

        let reader = member(world.company_id, &["discount_alias:read"]);
        assert!(matches!(
            count(&world, &reader, true).await,
            Err(UseCaseError::Forbidden("discount_alias:update"))
        ));
        let key = integration(world.company_id, &["discount_alias:update"]);
        assert!(matches!(
            count(&world, &key, true).await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(matches!(
            count(&world, &owner(Uuid::now_v7()), true).await,
            Err(UseCaseError::NotFound("discount_alias"))
        ));
    }
}
