use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use shared_kernel::value_objects::TicketStockKind;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{TicketLabels, TicketSources, sees_balance_quantity};
use crate::application::ports::harvest_catalog::TicketLoad;
use crate::application::repositories::traits::ticket_repository::{
    ApprovalFilter, PossibleDuplicate, TicketFilter, TicketRepository,
};
use crate::enterprise::entities::ticket::{StockRequest, Ticket};
use crate::enterprise::value_objects::stock_status::StockStatus;

pub struct ListRefusedTicketsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

/// The balance a ticket would move, in grams: today, and once only that ticket is posted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BalanceChange {
    pub today: i64,
    pub after: i64,
}

pub struct RefusedTicket {
    pub ticket: Ticket,
    pub balance: Option<BalanceChange>,
    pub can_repost: bool,
}

pub struct ListRefusedTicketsResponse {
    pub data: Vec<RefusedTicket>,
    pub labels: TicketLabels,
    pub possible_duplicates: Vec<PossibleDuplicate>,
    pub meta: PageMeta,
}

/// The tickets the stock refused, for a person to decide which ones to send again. It only reads.
pub struct ListRefusedTicketsUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

impl ListRefusedTicketsUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRefusedTicketsRequest,
    ) -> Result<ListRefusedTicketsResponse, UseCaseError> {
        actor.require("ticket:read")?;
        let company_id = actor.company_id();
        let page = PageRequest::new(request.page, request.per_page)?;
        let filter = TicketFilter {
            stock_status: Some(StockStatus::Rejected),
            possible_duplicate: Some(false),
            manual_approval: Some(ApprovalFilter::Clear),
            ..TicketFilter::default()
        };

        let tickets = self
            .ticket_repository
            .list(company_id, &filter, &page)
            .await?;
        let references: Vec<&Ticket> = tickets.items.iter().collect();
        let labels = TicketLabels::load(&self.sources, company_id, &references).await?;
        let ids: Vec<Uuid> = references.iter().map(|ticket| ticket.id()).collect();
        let held: HashSet<Uuid> = self
            .ticket_repository
            .old_ones_in_review(company_id, &ids)
            .await?
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        let possible_duplicates = self
            .ticket_repository
            .possible_duplicates(company_id, &ids)
            .await?;
        let balances = if sees_balance_quantity(actor) {
            self.balances(company_id, &references, &labels).await?
        } else {
            HashMap::new()
        };

        let data = tickets
            .items
            .into_iter()
            .map(|ticket| RefusedTicket {
                balance: balances.get(&ticket.id()).copied(),
                can_repost: ticket.ensure_repostable().is_ok()
                    && !held.contains(&ticket.id())
                    && !possible_duplicates
                        .iter()
                        .any(|found| found.ticket_id == ticket.id()),
                ticket,
            })
            .collect();
        Ok(ListRefusedTicketsResponse {
            data,
            labels,
            possible_duplicates,
            meta: PageMeta::new(&page, tickets.total),
        })
    }

    async fn balances(
        &self,
        company_id: Uuid,
        tickets: &[&Ticket],
        labels: &TicketLabels,
    ) -> Result<HashMap<Uuid, BalanceChange>, UseCaseError> {
        let requests: Vec<(&Ticket, StockRequest)> = tickets
            .iter()
            .filter_map(|ticket| {
                let request = ticket.stock_request(&labels.aliases().links(ticket))?;
                Some((*ticket, request))
            })
            .collect();
        let loads: Vec<TicketLoad> = requests
            .iter()
            .map(|(ticket, request)| TicketLoad {
                ticket_id: ticket.id(),
                kind: request.kind,
                product_id: request.product_id,
                owner_id: request.owner_id,
                harvest_id: request.harvest_id,
                without_harvest: ticket.stock().without_harvest(),
                occurred_at: request.occurred_at,
            })
            .collect();
        let today = self.sources.harvests.balances(company_id, &loads).await?;
        Ok(requests
            .iter()
            .filter_map(|(ticket, request)| {
                let today = *today.get(&ticket.id())?;
                let after = match request.kind {
                    TicketStockKind::Entry => today + request.quantity_grams,
                    TicketStockKind::Exit => today - request.quantity_grams,
                };
                Some((ticket.id(), BalanceChange { today, after }))
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};
    use crate::application::usecases::ticket::register::RegisterTicketRequest;

    fn usecase(world: &World) -> ListRefusedTicketsUseCase {
        ListRefusedTicketsUseCase::new(world.store.clone(), world.sources())
    }

    fn page() -> ListRefusedTicketsRequest {
        ListRefusedTicketsRequest {
            page: None,
            per_page: None,
        }
    }

    fn weighed(world: &World, external_id: &str, direction: &str) -> RegisterTicketRequest {
        RegisterTicketRequest {
            external_id: external_id.to_string(),
            direction: direction.to_string(),
            ..world.request()
        }
    }

    async fn refused(world: &World, request: RegisterTicketRequest, code: &str) -> Uuid {
        let id = world.import_request(request).await.id();
        world.store.update_ticket(id, |ticket| {
            assert!(ticket.record_rejected(code));
        });
        id
    }

    fn of(listed: &ListRefusedTicketsResponse, id: Uuid) -> &RefusedTicket {
        listed
            .data
            .iter()
            .find(|refused| refused.ticket.id() == id)
            .unwrap()
    }

    #[tokio::test]
    async fn shows_the_balance_today_and_after_each_ticket_alone_and_posts_nothing() {
        let world = World::new().linked();
        let entry = refused(
            &world,
            weighed(&world, "9001", "inbound"),
            "harvest_not_found",
        )
        .await;
        let exit = refused(
            &world,
            weighed(&world, "9002", "outbound"),
            "insufficient_stock",
        )
        .await;
        world.store.forget_writes();

        let listed = usecase(&world)
            .handle(
                &member(world.company_id, &["ticket:read", "stock_balance:read"]),
                page(),
            )
            .await
            .unwrap();

        assert_eq!(listed.meta.total, 2);
        assert_eq!(
            of(&listed, entry).balance,
            Some(BalanceChange {
                today: 10_000_000,
                after: 27_460_000,
            })
        );
        assert_eq!(
            of(&listed, exit).balance,
            Some(BalanceChange {
                today: 10_000_000,
                after: -7_460_000,
            })
        );
        assert!(world.store.actions().is_empty());
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn asks_for_the_balances_once_a_page_and_never_for_who_does_not_read_them() {
        let world = World::new().linked();
        for external_id in ["9001", "9002", "9003"] {
            refused(
                &world,
                weighed(&world, external_id, "outbound"),
                "insufficient_stock",
            )
            .await;
        }
        let harvests = Arc::new(world.harvests());
        let usecase = ListRefusedTicketsUseCase::new(
            world.store.clone(),
            TicketSources {
                harvests: harvests.clone(),
                ..world.sources()
            },
        );

        let hidden = usecase
            .handle(&member(world.company_id, &["ticket:read"]), page())
            .await
            .unwrap();
        assert_eq!(hidden.data.len(), 3);
        assert!(hidden.data.iter().all(|refused| refused.balance.is_none()));
        assert_eq!(harvests.balance_reads(), 0);

        let shown = usecase
            .handle(&owner(world.company_id), page())
            .await
            .unwrap();
        assert!(shown.data.iter().all(|refused| refused.balance.is_some()));
        assert_eq!(harvests.balance_reads(), 1);
    }

    #[tokio::test]
    async fn leaves_out_the_removed_ones_and_what_waits_for_a_person_before_the_stock() {
        let world = World::new().linked();
        let kept = refused(
            &world,
            weighed(&world, "9001", "outbound"),
            "insufficient_stock",
        )
        .await;
        let removed = refused(
            &world,
            weighed(&world, "9002", "outbound"),
            "insufficient_stock",
        )
        .await;
        world
            .store
            .update_ticket(removed, |ticket| ticket.remove_for_test());
        for (external_id, code) in [
            ("9003", "possible_duplicate"),
            ("9004", "awaiting_approval"),
            ("9005", "approval_refused"),
        ] {
            refused(&world, weighed(&world, external_id, "outbound"), code).await;
        }
        world
            .import_request(weighed(&world, "9006", "outbound"))
            .await;

        let listed = usecase(&world)
            .handle(&owner(world.company_id), page())
            .await
            .unwrap();
        let elsewhere = usecase(&world)
            .handle(&owner(Uuid::now_v7()), page())
            .await
            .unwrap();
        let denied = usecase(&world)
            .handle(&member(world.company_id, &["stock_balance:read"]), page())
            .await;

        assert_eq!(listed.meta.total, 1);
        assert_eq!(listed.data[0].ticket.id(), kept);
        assert_eq!(elsewhere.meta.total, 0);
        assert!(elsewhere.data.is_empty());
        assert!(matches!(
            denied,
            Err(UseCaseError::Forbidden("ticket:read"))
        ));
    }

    #[tokio::test]
    async fn says_which_ones_a_repost_would_refuse() {
        let world = World::new().linked();
        let old = world
            .import_request(weighed(&world, "9000", "inbound"))
            .await
            .id();
        world.store.update_ticket(old, |ticket| {
            ticket.record_posted(Uuid::now_v7(), None);
        });
        world.detect_removal(old);
        let redo = refused(&world, weighed(&world, "9001", "inbound"), "period_closed").await;
        let deleted = refused(
            &world,
            weighed(&world, "9002", "outbound"),
            "insufficient_stock",
        )
        .await;
        world.detect_removal(deleted);
        let same_truck = |external_id: &str| RegisterTicketRequest {
            tractor_plate: Some("QWE4R56".to_string()),
            ..weighed(&world, external_id, "outbound")
        };
        let duplicate = refused(&world, same_truck("9003"), "insufficient_stock").await;
        let marked = world.import_request(same_truck("9004")).await.id();
        world
            .store
            .update_ticket(marked, |ticket| ticket.mark_for_test());
        let free = refused(
            &world,
            weighed(&world, "9005", "outbound"),
            "insufficient_stock",
        )
        .await;

        let listed = usecase(&world)
            .handle(&owner(world.company_id), page())
            .await
            .unwrap();

        assert_eq!(listed.meta.total, 4);
        for id in [redo, deleted, duplicate] {
            assert!(!of(&listed, id).can_repost);
        }
        assert!(of(&listed, free).can_repost);
        assert_eq!(listed.possible_duplicates.len(), 1);
        assert_eq!(listed.possible_duplicates[0].other_id, marked);
    }
}
