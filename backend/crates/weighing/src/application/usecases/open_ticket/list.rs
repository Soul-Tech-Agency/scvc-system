use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::open_ticket_repository::{
    OpenTicketEntry, OpenTicketRepository,
};
use crate::enterprise::value_objects::open_ticket::OPEN_TICKET_KEPT_FOR;

pub struct ListOpenTicketsRequest {
    pub scale_id: Option<Uuid>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListOpenTicketsResponse {
    pub data: Vec<OpenTicketEntry>,
    pub meta: PageMeta,
    pub last_reported_at: Option<DateTime<Utc>>,
}

pub struct ListOpenTicketsUseCase {
    open_ticket_repository: Arc<dyn OpenTicketRepository>,
}

impl ListOpenTicketsUseCase {
    pub fn new(open_ticket_repository: Arc<dyn OpenTicketRepository>) -> Self {
        Self {
            open_ticket_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListOpenTicketsRequest,
    ) -> Result<ListOpenTicketsResponse, UseCaseError> {
        actor.require("ticket:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;

        let entries = self
            .open_ticket_repository
            .list(
                actor.company_id(),
                request.scale_id,
                Utc::now() - OPEN_TICKET_KEPT_FOR,
                &page,
            )
            .await?;
        let last_reported_at = self
            .open_ticket_repository
            .last_reported_at(actor.company_id(), request.scale_id)
            .await?;
        Ok(ListOpenTicketsResponse {
            data: entries.items,
            meta: PageMeta::new(&page, entries.total),
            last_reported_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::*;
    use crate::application::usecases::fixtures::{World, member, moment, owner};
    use crate::enterprise::value_objects::open_ticket::{OpenTicket, OpenTicketDraft};

    fn all() -> ListOpenTicketsRequest {
        ListOpenTicketsRequest {
            scale_id: None,
            page: None,
            per_page: None,
        }
    }

    fn open(external_id: &str, first_weighing_at: Option<&str>) -> OpenTicket {
        OpenTicket::new(OpenTicketDraft {
            external_id: external_id.to_string(),
            situation: "weighing".to_string(),
            first_weighing_at: first_weighing_at.map(moment),
            ..OpenTicketDraft::default()
        })
        .unwrap()
    }

    #[tokio::test]
    async fn lists_the_oldest_first_without_the_ones_already_registered() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let registered = world.request().external_id;
        world
            .store
            .replace(
                world.company_id,
                world.scale.id(),
                &[
                    open("no-time", None),
                    open("late", Some("2026-10-13T15:00:00-03:00")),
                    open(&registered, Some("2026-10-13T13:00:00-03:00")),
                    open("early", Some("2026-10-13T14:00:00-03:00")),
                ],
                Utc::now(),
            )
            .await
            .unwrap();

        let listed = ListOpenTicketsUseCase::new(world.store.clone())
            .handle(&member(world.company_id, &["ticket:read"]), all())
            .await
            .unwrap();

        let ids: Vec<&str> = listed
            .data
            .iter()
            .map(|entry| entry.ticket.external_id.as_str())
            .collect();
        assert_eq!(ids, ["early", "late", "no-time"]);
        assert_eq!(listed.meta.total, 3);
    }

    #[tokio::test]
    async fn hides_a_list_the_scale_has_not_reported_for_two_days() {
        for (age, shown) in [(TimeDelta::hours(47), 1), (TimeDelta::hours(49), 0)] {
            let world = World::new();
            world
                .store
                .replace(
                    world.company_id,
                    world.scale.id(),
                    &[open("1", None)],
                    Utc::now() - age,
                )
                .await
                .unwrap();

            let listed = ListOpenTicketsUseCase::new(world.store.clone())
                .handle(&owner(world.company_id), all())
                .await
                .unwrap();

            assert_eq!(listed.data.len(), shown);
            assert!(listed.last_reported_at.is_some());
        }
    }

    #[tokio::test]
    async fn tells_a_scale_that_reported_an_empty_list_from_one_that_never_reported() {
        let world = World::new();
        let usecase = ListOpenTicketsUseCase::new(world.store.clone());
        let actor = owner(world.company_id);

        let never = usecase.handle(&actor, all()).await.unwrap();
        assert_eq!(never.last_reported_at, None);

        let at = moment("2026-10-13T15:00:00-03:00");
        world
            .store
            .replace(world.company_id, world.scale.id(), &[], at)
            .await
            .unwrap();
        let empty = usecase.handle(&actor, all()).await.unwrap();
        assert!(empty.data.is_empty());
        assert_eq!(empty.last_reported_at, Some(at));

        let another_scale = ListOpenTicketsRequest {
            scale_id: Some(Uuid::now_v7()),
            ..all()
        };
        let filtered = usecase.handle(&actor, another_scale).await.unwrap();
        assert_eq!(filtered.last_reported_at, None);
    }

    #[tokio::test]
    async fn requires_ticket_read_and_shows_only_the_company() {
        let world = World::new();
        world
            .store
            .replace(
                world.company_id,
                world.scale.id(),
                &[open("1", None)],
                Utc::now(),
            )
            .await
            .unwrap();
        let usecase = ListOpenTicketsUseCase::new(world.store.clone());

        assert!(matches!(
            usecase
                .handle(&member(world.company_id, &["scale:read"]), all())
                .await,
            Err(UseCaseError::Forbidden("ticket:read"))
        ));
        let other = usecase.handle(&owner(Uuid::now_v7()), all()).await.unwrap();
        assert!(other.data.is_empty());
        assert_eq!(other.meta.total, 0);
        assert_eq!(other.last_reported_at, None);
    }
}
