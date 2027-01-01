mod company_purged;
mod harvest_surplus_recorded;
mod partner_purged;
mod product_purged;
mod ticket_stock_posted;
mod ticket_stock_rejected;
mod ticket_stock_reversal_rejected;
mod ticket_stock_reversed;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::application::ports::closed_months::ClosedMonths;
use crate::application::ports::note_supplies::NoteSupplies;

use crate::application::usecases::company_data::purge::PurgeCompanyDataUseCase;
use crate::application::usecases::participant_alias::unlink_partner::UnlinkPurgedPartnerUseCase;
use crate::application::usecases::product_alias::unlink_product::UnlinkPurgedProductUseCase;
use crate::application::usecases::ticket::apply_stock_result::ApplyStockResultUseCase;
use crate::application::usecases::ticket::repost_surplus::RepostSurplusTicketsUseCase;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::participant_alias_repository::PgParticipantAliasRepository;
use crate::infra::database::product_alias_repository::PgProductAliasRepository;
use crate::infra::database::scale_repository::PgScaleRepository;
use crate::infra::database::ticket_repository::PgTicketRepository;
use company_purged::CompanyPurgedSubscriber;
use harvest_surplus_recorded::HarvestSurplusRecordedSubscriber;
use partner_purged::PartnerPurgedSubscriber;
use product_purged::ProductPurgedSubscriber;
use ticket_stock_posted::TicketStockPostedSubscriber;
use ticket_stock_rejected::TicketStockRejectedSubscriber;
use ticket_stock_reversal_rejected::TicketStockReversalRejectedSubscriber;
use ticket_stock_reversed::TicketStockReversedSubscriber;

pub fn subscribers(
    pool: PgPool,
    closed_months: Arc<dyn ClosedMonths>,
    note_supplies: Arc<dyn NoteSupplies>,
) -> Vec<Arc<dyn EventSubscriber>> {
    let tickets = Arc::new(PgTicketRepository::new(pool.clone()).with_note_supplies(note_supplies));
    let participant_aliases = Arc::new(PgParticipantAliasRepository::new(pool.clone()));
    let product_aliases = Arc::new(PgProductAliasRepository::new(pool.clone()));
    let aliases = super::alias_readers(&pool, closed_months);
    let scales = Arc::new(PgScaleRepository::new(pool.clone()));
    let company_data = Arc::new(PgCompanyDataRepository::new(pool));

    vec![
        Arc::new(TicketStockPostedSubscriber::new(
            ApplyStockResultUseCase::new(tickets.clone(), aliases.clone(), scales.clone()),
        )),
        Arc::new(TicketStockRejectedSubscriber::new(
            ApplyStockResultUseCase::new(tickets.clone(), aliases.clone(), scales.clone()),
        )),
        Arc::new(TicketStockReversedSubscriber::new(
            ApplyStockResultUseCase::new(tickets.clone(), aliases.clone(), scales.clone()),
        )),
        Arc::new(TicketStockReversalRejectedSubscriber::new(
            ApplyStockResultUseCase::new(tickets.clone(), aliases.clone(), scales.clone()),
        )),
        Arc::new(HarvestSurplusRecordedSubscriber::new(
            RepostSurplusTicketsUseCase::new(tickets, aliases),
        )),
        Arc::new(PartnerPurgedSubscriber::new(
            UnlinkPurgedPartnerUseCase::new(participant_aliases),
        )),
        Arc::new(ProductPurgedSubscriber::new(
            UnlinkPurgedProductUseCase::new(product_aliases),
        )),
        Arc::new(CompanyPurgedSubscriber::new(PurgeCompanyDataUseCase::new(
            company_data,
        ))),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registered() -> Vec<Arc<dyn EventSubscriber>> {
        subscribers(
            PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap(),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
        )
    }

    #[tokio::test]
    async fn registers_one_subscriber_per_event_weighing_consumes() {
        let registered: Vec<(&str, &str)> = registered()
            .iter()
            .map(|subscriber| (subscriber.name(), subscriber.event_type()))
            .collect();

        assert_eq!(
            registered,
            [
                ("weighing.TicketStockPosted", "TicketStockPosted"),
                ("weighing.TicketStockRejected", "TicketStockRejected"),
                ("weighing.TicketStockReversed", "TicketStockReversed"),
                (
                    "weighing.TicketStockReversalRejected",
                    "TicketStockReversalRejected"
                ),
                ("weighing.HarvestSurplusRecorded", "HarvestSurplusRecorded"),
                ("weighing.PartnerPurged", "PartnerPurged"),
                ("weighing.ProductPurged", "ProductPurged"),
                ("weighing.CompanyPurged", "CompanyPurged"),
            ]
        );
    }

    #[tokio::test]
    async fn a_payload_that_does_not_decode_fails_with_a_fixed_text() {
        use shared_kernel::events::{EventEnvelope, UserPurged};

        for subscriber in registered() {
            let envelope = EventEnvelope {
                event_type: subscriber.event_type().to_string(),
                ..EventEnvelope::new(
                    &shared_kernel::Caller::system(None),
                    &UserPurged {
                        user_id: uuid::Uuid::now_v7(),
                    },
                )
            };

            let error = subscriber.handle(&envelope).await.unwrap_err().to_string();

            assert_eq!(
                error,
                format!("could not decode the {} payload", subscriber.event_type())
            );
        }
    }

    mod delivered {
        use shared_kernel::Caller;
        use shared_kernel::events::{
            CompanyPurged, Event, EventEnvelope, HarvestSurplusRecorded, PartnerPurged,
            ProductPurged, ResidueSkipped, TicketNegativeBalance, TicketStockPosted,
            TicketStockRejected, TicketStockRequested, TicketStockResidue,
            TicketStockReversalRejected, TicketStockReversalRequested, TicketStockReversed,
        };
        use uuid::Uuid;

        use super::*;
        use crate::application::usecases::fixtures::{member, nothing_linked};
        use crate::application::usecases::ticket::repost::{
            RepostTicketRequest, RepostTicketUseCase,
        };
        use crate::application::usecases::ticket::revert::{
            RevertTicketRequest, RevertTicketUseCase,
        };
        use crate::application::usecases::ticket::update::{
            UpdateTicketRequest, UpdateTicketUseCase,
        };
        use crate::enterprise::entities::ticket::Ticket;
        use crate::enterprise::value_objects::residue::ResidueAnswer;
        use crate::enterprise::value_objects::stock_status::StockStatus;
        use crate::infra::database::testing::{PgWorld, actions, published};

        struct Delivery {
            pg: PgWorld,
            subscribers: Vec<Arc<dyn EventSubscriber>>,
        }

        impl Delivery {
            async fn new(pool: PgPool) -> Self {
                let pg = PgWorld::new(pool.clone()).await;
                Self {
                    subscribers: subscribers(
                        pool,
                        crate::infra::database::testing::open_months(),
                        crate::infra::database::testing::no_supplies(),
                    ),
                    pg,
                }
            }

            async fn deliver<E: Event>(&self, event: &E) {
                let envelope = EventEnvelope::new(&Caller::system(None), event);
                for _ in 0..2 {
                    self.subscribers
                        .iter()
                        .find(|subscriber| subscriber.event_type() == envelope.event_type)
                        .unwrap()
                        .handle(&envelope)
                        .await
                        .unwrap();
                }
            }

            async fn requested(&self) -> Ticket {
                let ticket = self.pg.import(self.pg.request()).await;
                self.pg.link().await;
                crate::infra::jobs::request_ticket_stock(
                    self.pg.pool.clone(),
                    crate::infra::database::testing::open_months(),
                    self.pg.supplies.clone(),
                    None,
                )
                .await
                .unwrap();
                let ticket = self.pg.stored(ticket.id()).await;
                assert_eq!(ticket.stock().status(), StockStatus::Requested);
                ticket
            }

            async fn posted(&self) -> (Ticket, Uuid) {
                let ticket = self.requested().await;
                let movement_id = Uuid::now_v7();
                self.deliver(&TicketStockPosted {
                    residue: None,
                    residue_skipped: None,
                    ticket_id: ticket.id(),
                    company_id: self.pg.company_id(),
                    movement_id,
                    negative_balance: None,
                    harvest_id: None,
                })
                .await;
                (ticket, movement_id)
            }

            async fn reverting(&self) -> (Ticket, Uuid) {
                let (ticket, movement_id) = self.posted().await;
                RevertTicketUseCase::new(self.pg.tickets(), self.pg.sources(), nothing_linked())
                    .handle(
                        &member(self.pg.company_id(), &["ticket:update"]),
                        RevertTicketRequest {
                            id: ticket.id(),
                            reason: "Peso errado".to_string(),
                        },
                    )
                    .await
                    .unwrap();
                (ticket, movement_id)
            }
        }

        #[sqlx::test(migrations = false)]
        async fn a_posted_answer_delivered_twice_posts_the_ticket_once(pool: PgPool) {
            let delivery = Delivery::new(pool).await;

            let (ticket, movement_id) = delivery.posted().await;

            let stored = delivery.pg.stored(ticket.id()).await;
            assert_eq!(stored.stock().status(), StockStatus::Posted);
            assert_eq!(stored.stock().movement_id(), Some(movement_id));
            assert_eq!(
                actions(&delivery.pg.pool, "weighing.ticket.apply_stock_result")
                    .await
                    .len(),
                1
            );
        }

        #[sqlx::test(migrations = false)]
        async fn a_posting_that_left_the_producer_negative_keeps_the_fact_until_reverted(
            pool: PgPool,
        ) {
            let delivery = Delivery::new(pool).await;
            let ticket = delivery.requested().await;
            let harvest_id = delivery.pg.world.harvest;
            let movement_id = Uuid::now_v7();

            delivery
                .deliver(&TicketStockPosted {
                    residue: None,
                    residue_skipped: None,
                    ticket_id: ticket.id(),
                    company_id: delivery.pg.company_id(),
                    movement_id,
                    negative_balance: Some(TicketNegativeBalance {
                        harvest_id: Some(harvest_id),
                        quantity: -2_540_500,
                    }),
                    harvest_id: Some(harvest_id),
                })
                .await;

            let stored = delivery.pg.stored(ticket.id()).await;
            assert_eq!(stored.stock().status(), StockStatus::Posted);
            let balance = stored.stock().negative_balance().unwrap();
            assert_eq!(
                (balance.harvest_id(), balance.grams()),
                (Some(harvest_id), -2_540_500)
            );
            let applied = actions(&delivery.pg.pool, "weighing.ticket.apply_stock_result").await;
            assert_eq!(applied[0]["after"]["negative_balance"], true);
            assert!(applied[0]["after"].get("negative_balance_kg").is_none());

            RevertTicketUseCase::new(
                delivery.pg.tickets(),
                delivery.pg.sources(),
                nothing_linked(),
            )
            .handle(
                &member(delivery.pg.company_id(), &["ticket:update"]),
                RevertTicketRequest {
                    id: ticket.id(),
                    reason: "Peso errado".to_string(),
                },
            )
            .await
            .unwrap();
            assert!(
                delivery
                    .pg
                    .stored(ticket.id())
                    .await
                    .stock()
                    .negative_balance()
                    .is_some()
            );
            delivery
                .deliver(&TicketStockReversed {
                    residue_reversal_id: None,
                    ticket_id: ticket.id(),
                    company_id: delivery.pg.company_id(),
                    movement_id,
                })
                .await;

            let reverted = delivery.pg.stored(ticket.id()).await;
            assert_eq!(reverted.stock().status(), StockStatus::Reverted);
            assert_eq!(reverted.stock().negative_balance(), None);
        }

        #[sqlx::test(migrations = false)]
        async fn a_reported_balance_not_below_zero_posts_the_ticket_without_the_fact(pool: PgPool) {
            let delivery = Delivery::new(pool).await;
            let ticket = delivery.requested().await;

            delivery
                .deliver(&TicketStockPosted {
                    residue: None,
                    residue_skipped: None,
                    ticket_id: ticket.id(),
                    company_id: delivery.pg.company_id(),
                    movement_id: Uuid::now_v7(),
                    negative_balance: Some(TicketNegativeBalance {
                        harvest_id: None,
                        quantity: 0,
                    }),
                    harvest_id: None,
                })
                .await;

            let stored = delivery.pg.stored(ticket.id()).await;
            assert_eq!(stored.stock().status(), StockStatus::Posted);
            assert_eq!(stored.stock().negative_balance(), None);
        }

        #[sqlx::test(migrations = false)]
        async fn a_rejection_keeps_its_code_even_invalid(pool: PgPool) {
            let delivery = Delivery::new(pool).await;
            let ticket = delivery.requested().await;

            delivery
                .deliver(&TicketStockRejected {
                    ticket_id: ticket.id(),
                    company_id: delivery.pg.company_id(),
                    code: "invalid".to_string(),
                })
                .await;

            let stored = delivery.pg.stored(ticket.id()).await;
            assert_eq!(stored.stock().status(), StockStatus::Rejected);
            assert_eq!(stored.stock().rejection(), Some("invalid"));
        }

        #[sqlx::test(migrations = false)]
        async fn a_recorded_surplus_delivered_twice_reposts_its_tickets_in_the_harvest_once(
            pool: PgPool,
        ) {
            let delivery = Delivery::new(pool).await;
            let ticket = delivery.requested().await;
            delivery
                .deliver(&TicketStockRejected {
                    ticket_id: ticket.id(),
                    company_id: delivery.pg.company_id(),
                    code: "insufficient_stock".to_string(),
                })
                .await;
            let harvest_id = Uuid::now_v7();

            delivery
                .deliver(&HarvestSurplusRecorded {
                    closing_id: Uuid::now_v7(),
                    company_id: delivery.pg.company_id(),
                    harvest_id,
                    movements: vec![],
                    ticket_ids: vec![ticket.id()],
                })
                .await;

            let stored = delivery.pg.stored(ticket.id()).await;
            assert_eq!(stored.stock().status(), StockStatus::Requested);
            assert_eq!(stored.stock().harvest_id(), Some(harvest_id));
            let requested = published::<TicketStockRequested>(&delivery.pg.pool).await;
            assert_eq!(requested.len(), 2);
            assert_eq!(requested[1].harvest_id, Some(harvest_id));
            assert_eq!(
                actions(&delivery.pg.pool, "weighing.ticket.repost")
                    .await
                    .len(),
                1
            );
        }

        #[sqlx::test(migrations = false)]
        async fn a_reversal_asked_by_revert_ends_reverted_once(pool: PgPool) {
            let delivery = Delivery::new(pool).await;
            let (ticket, movement_id) = delivery.reverting().await;

            delivery
                .deliver(&TicketStockReversed {
                    residue_reversal_id: None,
                    ticket_id: ticket.id(),
                    company_id: delivery.pg.company_id(),
                    movement_id,
                })
                .await;

            let asked = published::<TicketStockReversalRequested>(&delivery.pg.pool).await;
            assert_eq!(asked.len(), 1);
            assert_eq!(asked[0].movement_id, movement_id);
            let stored = delivery.pg.stored(ticket.id()).await;
            assert_eq!(stored.stock().status(), StockStatus::Reverted);
            assert_eq!(stored.stock().movement_id(), None);
        }

        #[sqlx::test(migrations = false)]
        async fn the_residue_is_stored_with_the_posting_and_leaves_with_the_reversal(pool: PgPool) {
            let delivery = Delivery::new(pool).await;
            let ticket = delivery.requested().await;
            let (movement_id, residue_id) = (Uuid::now_v7(), Uuid::now_v7());
            delivery
                .deliver(&TicketStockPosted {
                    residue: Some(TicketStockResidue {
                        movement_id: residue_id,
                        product_id: Uuid::now_v7(),
                        quantity_grams: 600_000,
                    }),
                    residue_skipped: None,
                    ticket_id: ticket.id(),
                    company_id: delivery.pg.company_id(),
                    movement_id,
                    negative_balance: None,
                    harvest_id: None,
                })
                .await;
            let posted = delivery.pg.stored(ticket.id()).await;
            assert_eq!(posted.stock().residue().unwrap().grams(), 600_000);

            RevertTicketUseCase::new(
                delivery.pg.tickets(),
                delivery.pg.sources(),
                nothing_linked(),
            )
            .handle(
                &member(delivery.pg.company_id(), &["ticket:update"]),
                RevertTicketRequest {
                    id: ticket.id(),
                    reason: "Peso errado".to_string(),
                },
            )
            .await
            .unwrap();
            let asked = published::<TicketStockReversalRequested>(&delivery.pg.pool).await;
            assert_eq!(asked[0].residue_movement_id, Some(residue_id));

            delivery
                .deliver(&TicketStockReversed {
                    residue_reversal_id: Some(Uuid::now_v7()),
                    ticket_id: ticket.id(),
                    company_id: delivery.pg.company_id(),
                    movement_id,
                })
                .await;
            let reverted = delivery.pg.stored(ticket.id()).await;
            assert_eq!(reverted.stock().status(), StockStatus::Reverted);
            assert_eq!(reverted.stock().residue_answer(), None);
        }

        #[sqlx::test(migrations = false)]
        async fn an_undo_answered_without_the_residue_still_undoes_the_ticket(pool: PgPool) {
            let delivery = Delivery::new(pool).await;
            let (ticket, movement_id) = delivery.reverting().await;
            sqlx::query(
                "UPDATE weighing.ticket_stock
                 SET residue_movement_id = $2, residue_product_id = $2, residue_grams = 600000
                 WHERE ticket_id = $1",
            )
            .bind(ticket.id())
            .bind(Uuid::now_v7())
            .execute(&delivery.pg.pool)
            .await
            .unwrap();

            delivery
                .deliver(&TicketStockReversed {
                    residue_reversal_id: None,
                    ticket_id: ticket.id(),
                    company_id: delivery.pg.company_id(),
                    movement_id,
                })
                .await;

            let reverted = delivery.pg.stored(ticket.id()).await;
            assert_eq!(reverted.stock().status(), StockStatus::Reverted);
            assert_eq!(reverted.stock().residue_answer(), None);
        }

        #[sqlx::test(migrations = false)]
        async fn a_load_with_no_residue_product_is_posted_and_keeps_the_reason(pool: PgPool) {
            let delivery = Delivery::new(pool).await;
            let ticket = delivery.requested().await;
            delivery
                .deliver(&TicketStockPosted {
                    residue: None,
                    residue_skipped: Some(ResidueSkipped::NoResidueProduct),
                    ticket_id: ticket.id(),
                    company_id: delivery.pg.company_id(),
                    movement_id: Uuid::now_v7(),
                    negative_balance: None,
                    harvest_id: None,
                })
                .await;

            let stored = delivery.pg.stored(ticket.id()).await;
            assert_eq!(stored.stock().status(), StockStatus::Posted);
            assert_eq!(
                stored.stock().residue_answer(),
                Some(ResidueAnswer::Skipped(ResidueSkipped::NoResidueProduct))
            );
        }

        #[sqlx::test(migrations = false)]
        async fn a_refused_reversal_puts_the_ticket_back_in_the_stock_with_the_code(pool: PgPool) {
            let delivery = Delivery::new(pool).await;
            let (ticket, movement_id) = delivery.reverting().await;

            delivery
                .deliver(&TicketStockReversalRejected {
                    ticket_id: ticket.id(),
                    company_id: delivery.pg.company_id(),
                    code: "insufficient_stock".to_string(),
                    title_id: None,
                })
                .await;

            let stored = delivery.pg.stored(ticket.id()).await;
            assert_eq!(stored.stock().status(), StockStatus::Posted);
            assert_eq!(stored.stock().movement_id(), Some(movement_id));
            assert_eq!(stored.stock().rejection(), Some("insufficient_stock"));
        }

        #[sqlx::test(migrations = false)]
        async fn purged_partners_and_products_are_unlinked_once(pool: PgPool) {
            let delivery = Delivery::new(pool).await;
            delivery.requested().await;
            let company_id = delivery.pg.company_id();

            delivery
                .deliver(&PartnerPurged {
                    partner_id: delivery.pg.world.magno,
                    company_id,
                })
                .await;
            delivery
                .deliver(&ProductPurged {
                    product_id: delivery.pg.world.soybean,
                    company_id,
                })
                .await;

            let linked: (i64, i64) = sqlx::query_as(
                "SELECT
                   (SELECT count(*) FROM weighing.participant_aliases WHERE partner_id IS NOT NULL),
                   (SELECT count(*) FROM weighing.product_aliases WHERE product_id IS NOT NULL)",
            )
            .fetch_one(&delivery.pg.pool)
            .await
            .unwrap();
            assert_eq!(linked, (0, 0));
            assert_eq!(
                actions(&delivery.pg.pool, "weighing.partner_purged")
                    .await
                    .len(),
                1
            );
            assert_eq!(
                actions(&delivery.pg.pool, "weighing.product_purged")
                    .await
                    .len(),
                1
            );
        }

        #[sqlx::test(migrations = false)]
        async fn a_posted_ticket_is_reversed_after_a_refusal_corrected_and_reposted_with_its_new_weight(
            pool: PgPool,
        ) {
            let delivery = Delivery::new(pool.clone()).await;
            let company_id = delivery.pg.company_id();
            let clerk = member(company_id, &["ticket:update"]);
            let (ticket, first_movement) = delivery.posted().await;
            let ticket_id = ticket.id();
            let revert = || async {
                RevertTicketUseCase::new(
                    delivery.pg.tickets(),
                    delivery.pg.sources(),
                    nothing_linked(),
                )
                .handle(
                    &clerk,
                    RevertTicketRequest {
                        id: ticket_id,
                        reason: "Peso errado".to_string(),
                    },
                )
                .await
                .unwrap();
            };

            revert().await;
            delivery
                .deliver(&TicketStockReversalRejected {
                    ticket_id,
                    company_id,
                    code: "insufficient_stock".to_string(),
                    title_id: None,
                })
                .await;
            let refused = delivery.pg.stored(ticket_id).await;
            revert().await;
            delivery
                .deliver(&TicketStockReversed {
                    residue_reversal_id: None,
                    ticket_id,
                    company_id,
                    movement_id: first_movement,
                })
                .await;
            let reverted = delivery.pg.stored(ticket_id).await;
            let corrected = UpdateTicketUseCase::new(delivery.pg.tickets(), delivery.pg.sources())
                .handle(
                    &clerk,
                    UpdateTicketRequest {
                        gross_weight_kg: Some(34_000),
                        ..UpdateTicketRequest::new(ticket_id, "Peso digitado errado")
                    },
                )
                .await
                .unwrap()
                .data;
            let reposted = RepostTicketUseCase::new(delivery.pg.tickets(), delivery.pg.sources())
                .handle(
                    &clerk,
                    RepostTicketRequest {
                        id: ticket_id,
                        harvest_id: Some(Some(delivery.pg.world.harvest)),
                        post_anyway: false,
                        reason: None,
                    },
                )
                .await
                .unwrap()
                .data;
            let second_movement = Uuid::now_v7();
            delivery
                .deliver(&TicketStockPosted {
                    residue: None,
                    residue_skipped: None,
                    ticket_id,
                    company_id,
                    movement_id: second_movement,
                    negative_balance: None,
                    harvest_id: None,
                })
                .await;

            assert_eq!(refused.stock().status(), StockStatus::Posted);
            assert_eq!(refused.stock().movement_id(), Some(first_movement));
            assert_eq!(refused.stock().rejection(), Some("insufficient_stock"));
            assert_eq!(reverted.stock().status(), StockStatus::Reverted);
            assert_eq!(reverted.stock().movement_id(), None);
            assert_eq!(corrected.stock().status(), StockStatus::Reverted);
            assert_eq!(corrected.net_weight_kg(), 19_000);
            assert_eq!(reposted.stock().status(), StockStatus::Requested);
            assert_eq!(reposted.stock().rejection(), None);
            let requested = published::<TicketStockRequested>(&pool).await;
            assert_eq!(
                requested
                    .iter()
                    .map(|event| event.quantity_grams)
                    .collect::<Vec<_>>(),
                [17_460_000, 18_460_000]
            );
            assert_eq!(requested[1].harvest_id, Some(delivery.pg.world.harvest));
            assert_eq!(requested[1].owner_id, Some(delivery.pg.world.magno));
            let asked = published::<TicketStockReversalRequested>(&pool).await;
            assert_eq!(asked.len(), 2);
            assert!(
                asked
                    .iter()
                    .all(|event| event.movement_id == first_movement)
            );
            let stored = delivery.pg.stored(ticket_id).await;
            assert_eq!(stored.stock().status(), StockStatus::Posted);
            assert_eq!(stored.stock().movement_id(), Some(second_movement));
            assert_eq!(stored.stock().rejection(), None);
            assert_eq!(stored.stock().harvest_id(), Some(delivery.pg.world.harvest));
            assert_eq!(stored.corrections().len(), 1);
            assert_eq!(stored.corrections()[0].fields(), ["gross_weight_kg"]);
            let trail: Vec<String> = sqlx::query_scalar(
                "SELECT payload->'payload'->>'action' FROM outbox.events
                 WHERE event_type = 'ActionPerformed' ORDER BY created_at, id",
            )
            .fetch_all(&pool)
            .await
            .unwrap();
            let trail: Vec<&str> = trail
                .iter()
                .map(String::as_str)
                .filter(|action| action.starts_with("weighing.ticket."))
                .collect();
            assert_eq!(
                trail,
                [
                    "weighing.ticket.register",
                    "weighing.ticket.request_stock",
                    "weighing.ticket.apply_stock_result",
                    "weighing.ticket.revert",
                    "weighing.ticket.apply_stock_result",
                    "weighing.ticket.revert",
                    "weighing.ticket.apply_stock_result",
                    "weighing.ticket.update",
                    "weighing.ticket.repost",
                    "weighing.ticket.apply_stock_result",
                ]
            );
        }

        #[sqlx::test(migrations = false)]
        async fn a_company_purge_delivered_twice_erases_the_company_once(pool: PgPool) {
            let delivery = Delivery::new(pool).await;
            delivery.posted().await;
            let other = PgWorld::new(delivery.pg.pool.clone()).await;
            other.import(other.request()).await;
            sqlx::query(
                "INSERT INTO weighing.discount_moisture_changes (alias_id, changed_at, moisture_before)
                 SELECT id, created_at, false FROM weighing.discount_aliases",
            )
            .execute(&delivery.pg.pool)
            .await
            .unwrap();

            delivery
                .deliver(&CompanyPurged {
                    company_id: delivery.pg.company_id(),
                })
                .await;

            for table in [
                "scales",
                "tickets",
                "participant_aliases",
                "product_aliases",
                "discount_aliases",
            ] {
                let (mine, theirs): (i64, i64) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
                    "SELECT count(*) FILTER (WHERE company_id = $1),
                            count(*) FILTER (WHERE company_id = $2)
                     FROM weighing.{table}"
                )))
                .bind(delivery.pg.company_id())
                .bind(other.company_id())
                .fetch_one(&delivery.pg.pool)
                .await
                .unwrap();
                assert_eq!(mine, 0, "{table}");
                assert!(theirs > 0, "{table}");
            }
            let purges = actions(&delivery.pg.pool, "weighing.company_purged").await;
            assert_eq!(purges.len(), 1);
            assert_eq!(purges[0]["after"]["tickets"], 1);
            let orphans: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM weighing.ticket_stock k
                 WHERE NOT EXISTS (SELECT 1 FROM weighing.tickets t WHERE t.id = k.ticket_id)",
            )
            .fetch_one(&delivery.pg.pool)
            .await
            .unwrap();
            assert_eq!(orphans, 0);
        }
    }
}
