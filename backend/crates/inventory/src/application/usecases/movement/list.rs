use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, DomainError, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{MovementFilter, MovementRepository};
use crate::enterprise::entities::Movement;
use crate::enterprise::value_objects::MovementOrigin;

pub(crate) struct ListMovementsRequest {
    pub(crate) product_id: Option<Uuid>,
    pub(crate) owner_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) kind: Option<MovementKind>,
    pub(crate) used_in_harvest_id: Option<Uuid>,
    pub(crate) origin: Option<String>,
    pub(crate) origin_id: Option<Uuid>,
    pub(crate) from: Option<DateTime<Utc>>,
    pub(crate) to: Option<DateTime<Utc>>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListMovementsResponse {
    pub(crate) data: Vec<Movement>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListMovementsUseCase {
    movement_repository: Arc<dyn MovementRepository>,
}

impl ListMovementsUseCase {
    pub(crate) fn new(movement_repository: Arc<dyn MovementRepository>) -> Self {
        Self {
            movement_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListMovementsRequest,
    ) -> Result<ListMovementsResponse, UseCaseError> {
        actor.require("movement:read")?;

        if request
            .origin
            .as_deref()
            .is_some_and(|o| !MovementOrigin::valid_text(o))
        {
            return Err(DomainError::invalid("origin", "Origem inválida.").into());
        }
        let filter = MovementFilter {
            product_id: request.product_id,
            owner_id: request.owner_id,
            harvest_id: request.harvest_id,
            kind: request.kind,
            used_in_harvest_id: request.used_in_harvest_id,
            origin: request.origin,
            origin_id: request.origin_id,
            from: request.from,
            to: request.to,
        };
        let page = self
            .movement_repository
            .list(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListMovementsResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{invalid_field, owner};
    use crate::enterprise::entities::movement::tests::{draft, line};

    fn request() -> ListMovementsRequest {
        ListMovementsRequest {
            product_id: None,
            owner_id: None,
            harvest_id: None,
            kind: None,
            used_in_harvest_id: None,
            origin: None,
            origin_id: None,
            from: None,
            to: None,
            page: PageRequest::new(None, None).unwrap(),
        }
    }

    #[tokio::test]
    async fn lists_the_company_movements_newest_first_with_filters() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let first = Movement::new(
            draft(MovementKind::Entry, vec![line(company_id, product_id, 5)]),
            Utc::now(),
        )
        .unwrap();
        let second = Movement::new(
            draft(MovementKind::Exit, vec![line(company_id, product_id, -1)]),
            Utc::now() + chrono::Duration::seconds(1),
        )
        .unwrap();
        let other = Movement::new(
            draft(
                MovementKind::Entry,
                vec![line(Uuid::now_v7(), product_id, 5)],
            ),
            Utc::now(),
        )
        .unwrap();
        fake.state()
            .movements
            .extend([first.clone(), second.clone(), other]);
        let usecase = ListMovementsUseCase::new(fake.clone());

        let all = usecase.handle(&owner(company_id), request()).await.unwrap();
        let exits = usecase
            .handle(
                &owner(company_id),
                ListMovementsRequest {
                    kind: Some(MovementKind::Exit),
                    ..request()
                },
            )
            .await
            .unwrap();
        let bad_origin = usecase
            .handle(
                &owner(company_id),
                ListMovementsRequest {
                    origin: Some("gift".into()),
                    ..request()
                },
            )
            .await;

        assert_eq!(
            all.data.iter().map(Movement::id).collect::<Vec<_>>(),
            vec![second.id(), first.id()]
        );
        assert_eq!(exits.data, vec![second]);
        assert_eq!(invalid_field(&bad_origin), Some("origin"));
    }
}
