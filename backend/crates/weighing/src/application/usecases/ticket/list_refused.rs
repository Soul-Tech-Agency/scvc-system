use std::sync::Arc;

use shared_kernel::value_objects::TicketStockKind;
use shared_kernel::{Actor, DomainError, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{TicketLabels, TicketSources, sees_balance_quantity};
use crate::application::ports::closed_harvests::HarvestRef;
use crate::application::ports::harvest_catalog::{LoadBalance, TicketLoad};
use crate::application::repositories::traits::ticket_repository::{
    ApprovalFilter, HeldTicket, PossibleDuplicate, TicketFilter, TicketRepository,
};
use crate::enterprise::entities::ticket::{POSSIBLE_DUPLICATE, StockRequest, Ticket};
use crate::enterprise::value_objects::stock_status::StockStatus;

pub struct ListRefusedTicketsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

/// The balance a ticket would move, in grams: today, and once only that ticket is posted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceChange {
    pub today: i64,
    pub after: i64,
    pub harvests: Vec<Option<HarvestRef>>,
}

pub struct RefusedTicket {
    pub ticket: Ticket,
    pub balance: Option<BalanceChange>,
    /// Why sending it again now would not post it, as a code; `None` when it can be posted.
    pub repost_blocker: Option<&'static str>,
}

/// What posting a ticket alone would do to the balance, and why it would not be posted, as a code.
struct Posting {
    balance: Option<BalanceChange>,
    refusal: Option<&'static str>,
}

pub struct ListRefusedTicketsResponse {
    pub data: Vec<RefusedTicket>,
    pub labels: TicketLabels,
    pub possible_duplicates: Vec<PossibleDuplicate>,
    pub held: Vec<HeldTicket>,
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
            scale_excluded: Some(false),
            ..TicketFilter::default()
        };

        let tickets = self
            .ticket_repository
            .list(company_id, &filter, &page)
            .await?;
        let references: Vec<&Ticket> = tickets.items.iter().collect();
        let labels = TicketLabels::load(&self.sources, company_id, &references).await?;
        let ids: Vec<Uuid> = references.iter().map(|ticket| ticket.id()).collect();
        let held = self
            .ticket_repository
            .old_ones_in_review(company_id, &ids)
            .await?;
        let possible_duplicates = self
            .ticket_repository
            .possible_duplicates(company_id, &ids)
            .await?;
        let postings = self.postings(company_id, &references, &labels).await?;
        let shows_balance = sees_balance_quantity(actor);

        let data = tickets
            .items
            .into_iter()
            .zip(postings)
            .map(|(ticket, posting)| {
                let waits = held.iter().any(|held| held.ticket_id == ticket.id());
                let duplicate = possible_duplicates
                    .iter()
                    .any(|found| found.ticket_id == ticket.id());
                RefusedTicket {
                    balance: posting.balance.filter(|_| shows_balance),
                    repost_blocker: match ticket.ensure_repostable() {
                        Err(DomainError::Rule { code, .. }) => Some(code),
                        _ if waits => Some("old_ticket_in_review"),
                        _ if duplicate => Some(POSSIBLE_DUPLICATE),
                        _ => posting.refusal,
                    },
                    ticket,
                }
            })
            .collect();
        Ok(ListRefusedTicketsResponse {
            data,
            labels,
            possible_duplicates,
            held,
            meta: PageMeta::new(&page, tickets.total),
        })
    }

    /// By ticket, in the order given.
    async fn postings(
        &self,
        company_id: Uuid,
        tickets: &[&Ticket],
        labels: &TicketLabels,
    ) -> Result<Vec<Posting>, UseCaseError> {
        let requests: Vec<Result<StockRequest, StockStatus>> = tickets
            .iter()
            .map(|ticket| ticket.stock_request(&labels.aliases().links(ticket)))
            .collect();
        let loads: Vec<TicketLoad> = tickets
            .iter()
            .zip(&requests)
            .filter_map(|(ticket, request)| {
                let request = request.as_ref().ok()?;
                Some(TicketLoad {
                    ticket_id: ticket.id(),
                    kind: request.kind,
                    product_id: request.product_id,
                    owner_id: request.owner_id,
                    counterparty_id: request.counterparty_id,
                    harvest_id: request.harvest_id,
                    without_harvest: ticket.stock().without_harvest(),
                    occurred_at: request.occurred_at,
                })
            })
            .collect();
        let mut balances = self.sources.harvests.balances(company_id, &loads).await?;
        Ok(tickets
            .iter()
            .zip(&requests)
            .map(|(ticket, request)| {
                let request = match request {
                    Ok(request) => request,
                    Err(status) => {
                        return Posting {
                            balance: None,
                            refusal: Some(match status {
                                StockStatus::AwaitingLinks => "awaiting_links",
                                _ => "ticket_not_for_stock",
                            }),
                        };
                    }
                };
                let found = balances.remove(&ticket.id());
                Posting {
                    refusal: stock_refusal(request, labels, found.as_ref()),
                    balance: found.map(|found| BalanceChange {
                        today: found.quantity_grams,
                        after: match request.kind {
                            TicketStockKind::Entry => found.quantity_grams + request.quantity_grams,
                            TicketStockKind::Exit => found.quantity_grams - request.quantity_grams,
                        },
                        harvests: found.harvests,
                    }),
                }
            })
            .collect())
    }
}

/// The code `inventory`'s `PostTicketStockUseCase` would refuse the load with, in its order. A
/// closed month is left out: the ticket waits for it and is sent again by itself.
fn stock_refusal(
    request: &StockRequest,
    labels: &TicketLabels,
    balance: Option<&LoadBalance>,
) -> Option<&'static str> {
    let Some(product) = labels.product(request.product_id) else {
        return Some("product_not_found");
    };
    if !product.measured_in_kilograms {
        return Some("product_unit_not_kilogram");
    }
    if request
        .owner_id
        .is_some_and(|owner_id| labels.partner_name(owner_id).is_none())
    {
        return Some("owner_not_found");
    }
    let Some(balance) = balance else {
        return Some("harvest_not_found");
    };
    if balance.application_required {
        return Some("application_required");
    }
    (request.kind == TicketStockKind::Exit
        && !balance.may_go_negative
        && balance.quantity_grams < request.quantity_grams)
        .then_some("insufficient_stock")
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::PartnerType;

    use super::*;
    use crate::application::ports::fakes::harvest_catalog::FakeHarvestCatalog;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::ports::product_catalog::CatalogProduct;
    use crate::application::usecases::fixtures::{World, member, nothing_linked, owner};
    use crate::application::usecases::ticket::register::{
        ImportedParticipantRequest, RegisterTicketRequest,
    };
    use crate::application::usecases::ticket::repost::{RepostTicketRequest, RepostTicketUseCase};
    use crate::application::usecases::ticket::revert_scale_removal::{
        RevertScaleRemovalRequest, RevertScaleRemovalUseCase,
    };
    use crate::enterprise::value_objects::participant_link::ParticipantLink;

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

    fn own_stock(world: &World) {
        let producer = world.alias_of(PartnerType::Producer, "15");
        world
            .store
            .update_participant_alias(producer.id(), |alias| {
                alias.relink(ParticipantLink::OwnStock).unwrap()
            });
    }

    async fn repost_refusal(world: &World, id: Uuid) -> Option<&'static str> {
        let request = RepostTicketRequest {
            id,
            harvest_id: None,
            post_anyway: false,
            reason: None,
        };
        let answer = RepostTicketUseCase::new(world.store.clone(), world.sources())
            .handle(&owner(world.company_id), request)
            .await;
        match answer {
            Ok(_) => None,
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => Some(code),
            Err(other) => panic!("{other:?}"),
        }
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

        let harvest = HarvestRef {
            id: world.harvest,
            name: "Soja 2025/26".to_string(),
        };
        assert_eq!(listed.meta.total, 2);
        for (id, after) in [(entry, 27_460_000), (exit, -7_460_000)] {
            assert_eq!(
                of(&listed, id).balance,
                Some(BalanceChange {
                    today: 10_000_000,
                    after,
                    harvests: vec![None, Some(harvest.clone())],
                })
            );
        }
        assert!(world.store.actions().is_empty());
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn asks_for_the_balances_once_a_page_and_hides_them_from_who_does_not_read_them() {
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
        assert_eq!(harvests.balance_reads(), 1);

        let shown = usecase
            .handle(&owner(world.company_id), page())
            .await
            .unwrap();
        assert!(shown.data.iter().all(|refused| refused.balance.is_some()));
        assert_eq!(harvests.balance_reads(), 2);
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
        let deleted = refused(
            &world,
            weighed(&world, "9007", "outbound"),
            "insufficient_stock",
        )
        .await;
        world.detect_removal(deleted);
        RevertScaleRemovalUseCase::new(world.store.clone(), world.sources(), nothing_linked())
            .handle(
                &owner(world.company_id),
                RevertScaleRemovalRequest {
                    id: deleted,
                    reason: Some("test".to_string()),
                    note: None,
                    redo_ticket_id: None,
                },
            )
            .await
            .unwrap();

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
        assert_eq!(listed.possible_duplicates.len(), 1);
        assert_eq!(listed.possible_duplicates[0].other_id, marked);
        assert_eq!(
            listed.held,
            [HeldTicket {
                ticket_id: redo,
                old_id: old,
                old_code: "48213".to_string(),
            }]
        );
        for (id, blocker) in [
            (redo, Some("old_ticket_in_review")),
            (deleted, Some("ticket_removed_at_scale")),
            (duplicate, Some("possible_duplicate")),
            (free, None),
        ] {
            assert_eq!(of(&listed, id).repost_blocker, blocker);
            assert_eq!(repost_refusal(&world, id).await, blocker);
        }
    }

    #[tokio::test]
    async fn an_own_exit_is_blocked_only_while_the_balance_does_not_cover_it() {
        for (grams, blocker) in [(17_459_999, Some("insufficient_stock")), (17_460_000, None)] {
            let world = World::new().linked();
            own_stock(&world);
            let exit = refused(
                &world,
                weighed(&world, "9001", "outbound"),
                "insufficient_stock",
            )
            .await;
            let entry = refused(
                &world,
                weighed(&world, "9002", "inbound"),
                "harvest_not_found",
            )
            .await;
            let harvests = world
                .harvests()
                .holding(world.company_id, world.soybean, None, grams);
            let sources = TicketSources {
                harvests: Arc::new(harvests),
                ..world.sources()
            };

            let listed = ListRefusedTicketsUseCase::new(world.store.clone(), sources)
                .handle(&member(world.company_id, &["ticket:read"]), page())
                .await
                .unwrap();

            assert_eq!(of(&listed, exit).repost_blocker, blocker, "{grams}");
            assert!(of(&listed, exit).balance.is_none());
            assert_eq!(of(&listed, entry).repost_blocker, None);
        }
    }

    #[tokio::test]
    async fn what_leaves_only_by_a_field_application_is_blocked_unless_it_has_a_buyer() {
        let world = World::new().linked();
        own_stock(&world);
        let applied = refused(
            &world,
            weighed(&world, "9001", "outbound"),
            "application_required",
        )
        .await;
        let mut to_a_buyer = weighed(&world, "9002", "outbound");
        to_a_buyer.participants.push(ImportedParticipantRequest {
            partner_type: "customer".to_string(),
            external_id: "30".to_string(),
            name: "João".to_string(),
        });
        let sold = refused(&world, to_a_buyer, "application_required").await;
        let buyer = world.alias_of(PartnerType::Customer, "30");
        world.store.update_participant_alias(buyer.id(), |alias| {
            alias.relink(ParticipantLink::Partner(world.joao)).unwrap()
        });
        let harvests = world
            .harvests()
            .holding(world.company_id, world.soybean, None, 17_460_000)
            .applying(world.soybean);
        let sources = TicketSources {
            harvests: Arc::new(harvests),
            ..world.sources()
        };

        let listed = ListRefusedTicketsUseCase::new(world.store.clone(), sources)
            .handle(&owner(world.company_id), page())
            .await
            .unwrap();

        assert_eq!(
            of(&listed, applied).repost_blocker,
            Some("application_required")
        );
        assert_eq!(of(&listed, sold).repost_blocker, None);
    }

    #[tokio::test]
    async fn a_ticket_that_would_not_be_sent_to_the_stock_says_why() {
        for (no_stock, blocker, left_in) in [
            (false, "awaiting_links", StockStatus::AwaitingLinks),
            (true, "ticket_not_for_stock", StockStatus::Skipped),
        ] {
            let world = World::new().linked();
            let id = refused(
                &world,
                weighed(&world, "9001", "inbound"),
                "harvest_not_found",
            )
            .await;
            let product = world.product_alias_of("3");
            world.store.update_product_alias(product.id(), |alias| {
                alias.relink(None).unwrap();
                alias.mark_no_stock(no_stock).unwrap();
            });

            let listed = usecase(&world)
                .handle(&owner(world.company_id), page())
                .await
                .unwrap();

            assert_eq!(of(&listed, id).repost_blocker, Some(blocker));
            assert!(of(&listed, id).balance.is_none());
            assert_eq!(repost_refusal(&world, id).await, None);
            assert_eq!(
                world.store.ticket(id).unwrap().stock().status(),
                left_in,
                "{blocker}"
            );
        }
    }

    #[tokio::test]
    async fn says_what_the_stock_would_no_longer_find() {
        let world = World::new().linked();
        let id = refused(
            &world,
            weighed(&world, "9001", "inbound"),
            "harvest_not_found",
        )
        .await;
        let in_bags = CatalogProduct {
            id: world.soybean,
            name: "Soja".to_string(),
            measured_in_kilograms: false,
            category: "grain".to_string(),
            subcategory: Some("soybean".to_string()),
            unit: "bag".to_string(),
        };
        let in_bags = FakeProductCatalog::default().with(world.company_id, in_bags);
        let cases = [
            (
                TicketSources {
                    products: Arc::new(FakeProductCatalog::default()),
                    ..world.sources()
                },
                "product_not_found",
            ),
            (
                TicketSources {
                    products: Arc::new(in_bags),
                    ..world.sources()
                },
                "product_unit_not_kilogram",
            ),
            (
                TicketSources {
                    partners: Arc::new(FakePartnerDirectory::default()),
                    ..world.sources()
                },
                "owner_not_found",
            ),
            (
                TicketSources {
                    harvests: Arc::new(FakeHarvestCatalog::default()),
                    ..world.sources()
                },
                "harvest_not_found",
            ),
        ];

        for (sources, blocker) in cases {
            let listed = ListRefusedTicketsUseCase::new(world.store.clone(), sources)
                .handle(&owner(world.company_id), page())
                .await
                .unwrap();
            assert_eq!(of(&listed, id).repost_blocker, Some(blocker));
        }
    }
}
