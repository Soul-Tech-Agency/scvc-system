use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::MovementRepository;
use crate::enterprise::entities::Movement;

pub(crate) struct GetMovementRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetMovementResponse {
    pub(crate) data: Movement,
}

pub(crate) struct GetMovementUseCase {
    movement_repository: Arc<dyn MovementRepository>,
}

impl GetMovementUseCase {
    pub(crate) fn new(movement_repository: Arc<dyn MovementRepository>) -> Self {
        Self {
            movement_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetMovementRequest,
    ) -> Result<GetMovementResponse, UseCaseError> {
        actor.require("movement:read")?;

        let movement = self
            .movement_repository
            .find_visible(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("movement"))?;

        Ok(GetMovementResponse { data: movement })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{is_forbidden, is_not_found, owner, restricted};
    use crate::enterprise::entities::movement::tests::{draft, line};
    use crate::enterprise::entities::{Movement, MovementLine};

    #[tokio::test]
    async fn a_transfer_between_companies_is_visible_in_both() {
        let fake = FakeInventory::new();
        let origin = Uuid::now_v7();
        let destination = Uuid::now_v7();
        let movement = Movement::new(
            draft(
                MovementKind::Transfer,
                vec![
                    MovementLine::new(1, origin, Uuid::now_v7(), None, None, -1, 0),
                    MovementLine::new(2, destination, Uuid::now_v7(), None, None, 1, 0),
                ],
            ),
            Utc::now(),
        )
        .unwrap();
        fake.state().movements.push(movement.clone());
        let usecase = GetMovementUseCase::new(fake.clone());
        let request = || GetMovementRequest { id: movement.id() };

        assert!(usecase.handle(&owner(origin), request()).await.is_ok());
        assert!(usecase.handle(&owner(destination), request()).await.is_ok());
        assert!(is_not_found(
            &usecase.handle(&owner(Uuid::now_v7()), request()).await
        ));
        assert!(is_forbidden(
            &usecase.handle(&restricted(origin, &[]), request()).await
        ));
    }

    #[tokio::test]
    async fn gets_a_movement_with_its_lines() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let movement = Movement::new(
            draft(
                MovementKind::Entry,
                vec![line(company_id, Uuid::now_v7(), 5)],
            ),
            Utc::now(),
        )
        .unwrap();
        fake.state().movements.push(movement.clone());

        let found = GetMovementUseCase::new(fake.clone())
            .handle(
                &restricted(company_id, &["movement:read"]),
                GetMovementRequest { id: movement.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(found, movement);
    }
}
