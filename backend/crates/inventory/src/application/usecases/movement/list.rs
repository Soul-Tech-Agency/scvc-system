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
    pub(crate) own_stock: bool,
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
        if request.own_stock && request.owner_id.is_some() {
            return Err(DomainError::invalid(
                "own_stock",
                "Escolha um parceiro ou o estoque próprio, não os dois.",
            )
            .into());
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
            own_stock: request.own_stock,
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
            own_stock: false,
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

    #[tokio::test]
    async fn own_stock_keeps_movements_with_a_line_in_the_company_own_stock() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let producer_id = Uuid::now_v7();
        let own = Movement::new(
            draft(MovementKind::Entry, vec![line(company_id, product_id, 5)]),
            Utc::now(),
        )
        .unwrap();
        let mut producer_line = line(company_id, product_id, 5);
        producer_line.owner_id = Some(producer_id);
        let producer =
            Movement::new(draft(MovementKind::Entry, vec![producer_line]), Utc::now()).unwrap();
        fake.state().movements.extend([own.clone(), producer]);
        let usecase = ListMovementsUseCase::new(fake.clone());

        let only_own = usecase
            .handle(
                &owner(company_id),
                ListMovementsRequest {
                    own_stock: true,
                    ..request()
                },
            )
            .await
            .unwrap();
        let both = usecase
            .handle(
                &owner(company_id),
                ListMovementsRequest {
                    own_stock: true,
                    owner_id: Some(producer_id),
                    ..request()
                },
            )
            .await;

        assert_eq!(only_own.data, vec![own]);
        assert_eq!(invalid_field(&both), Some("own_stock"));
    }

    #[tokio::test]
    async fn fills_reversed_by_with_the_reversal_id() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let entry = Movement::new(
            draft(MovementKind::Entry, vec![line(company_id, product_id, 5)]),
            Utc::now(),
        )
        .unwrap();
        let reversal = entry.reversal(Utc::now() + chrono::Duration::seconds(1));
        fake.state()
            .movements
            .extend([entry.clone(), reversal.clone()]);
        let usecase = ListMovementsUseCase::new(fake.clone());

        let all = usecase.handle(&owner(company_id), request()).await.unwrap();

        assert_eq!(all.data[0].id(), reversal.id());
        assert_eq!(all.data[0].reversed_by(), None);
        assert_eq!(all.data[1].id(), entry.id());
        assert_eq!(all.data[1].reversed_by(), Some(reversal.id()));
    }
}
