mod company_purged;
mod field_application_reversal_requested;
mod field_application_stock_requested;
mod harvest_closed;
mod input_purchase_registered;
mod partner_purged;
mod purchase_registered;
mod ticket_stock_requested;
mod ticket_stock_reversal_requested;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::application::ports::closed_months::ClosedMonths;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::harvest_closing_directory::HarvestClosingDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::usecases::company_stock::purge::PurgeCompanyStockUseCase;
use crate::application::usecases::grain_debt::forget_reasons::ForgetWaiverReasonsUseCase;
use crate::application::usecases::movement::Outcome;
use crate::application::usecases::movement::post_field_application_stock::PostFieldApplicationStockUseCase;
use crate::application::usecases::movement::post_ticket_stock::PostTicketStockUseCase;
use crate::application::usecases::movement::register_harvest_surplus::RegisterHarvestSurplusUseCase;
use crate::application::usecases::movement::register_input_purchase_entries::RegisterInputPurchaseEntriesUseCase;
use crate::application::usecases::movement::register_purchase_transfer::RegisterPurchaseTransferUseCase;
use crate::application::usecases::movement::reverse_field_application_stock::ReverseFieldApplicationStockUseCase;
use crate::application::usecases::movement::reverse_ticket_stock::ReverseTicketStockUseCase;
use crate::enterprise::outbound_harvest::OutboundHarvest;
use crate::infra::database::company_stock_repository::PgCompanyStockRepository;
use crate::infra::database::grain_debt_repository::PgGrainDebtRepository;
use crate::infra::database::harvest_repository::PgHarvestRepository;
use crate::infra::database::movement_repository::PgMovementRepository;
use crate::infra::database::product_repository::PgProductRepository;
use crate::infra::database::residue_setting_repository::PgResidueSettingRepository;
use crate::infra::database::stock_balance_repository::PgStockBalanceRepository;
use crate::infra::database::undo_guard::UndoGuard;
use company_purged::CompanyPurgedSubscriber;
use field_application_reversal_requested::FieldApplicationReversalRequestedSubscriber;
use field_application_stock_requested::FieldApplicationStockRequestedSubscriber;
use harvest_closed::HarvestClosedSubscriber;
use input_purchase_registered::InputPurchaseRegisteredSubscriber;
use partner_purged::PartnerPurgedSubscriber;
use purchase_registered::PurchaseRegisteredSubscriber;
use ticket_stock_requested::TicketStockRequestedSubscriber;
use ticket_stock_reversal_requested::TicketStockReversalRequestedSubscriber;

fn outcome_name(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Registered(_) => "registered",
        Outcome::Rejected(code) => code,
        Outcome::AlreadyReversed(_) => "already_reversed",
        Outcome::Duplicate => "duplicate",
    }
}

pub fn subscribers(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    companies: Arc<dyn CompanyDirectory>,
    undo_guard: Arc<dyn UndoGuard>,
    closed_months: Arc<dyn ClosedMonths>,
    harvest_closings: Arc<dyn HarvestClosingDirectory>,
) -> Vec<Arc<dyn EventSubscriber>> {
    subscribers_with(
        pool,
        partners,
        companies,
        undo_guard,
        closed_months,
        harvest_closings,
        OutboundHarvest::OldestFirst,
    )
}

/// ADR 0055 D5: `MostRecent` is the order from before 2026-12-29, kept to turn back.
pub fn subscribers_with(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    companies: Arc<dyn CompanyDirectory>,
    undo_guard: Arc<dyn UndoGuard>,
    closed_months: Arc<dyn ClosedMonths>,
    harvest_closings: Arc<dyn HarvestClosingDirectory>,
    outbound_harvest: OutboundHarvest,
) -> Vec<Arc<dyn EventSubscriber>> {
    let grain_debts = Arc::new(PgGrainDebtRepository::new(
        pool.clone(),
        closed_months.clone(),
    ));
    let movements = Arc::new(
        PgMovementRepository::new(pool.clone(), closed_months).with_undo_guard(undo_guard.clone()),
    );
    let products = Arc::new(PgProductRepository::new(pool.clone()));
    let harvests = Arc::new(PgHarvestRepository::new(pool.clone()));
    let balances = Arc::new(PgStockBalanceRepository::new(pool.clone()));
    let residue_settings = Arc::new(PgResidueSettingRepository::new(pool.clone()));
    let company_stock = Arc::new(PgCompanyStockRepository::new(pool));

    vec![
        Arc::new(TicketStockRequestedSubscriber::new(
            PostTicketStockUseCase::new(
                movements.clone(),
                products.clone(),
                harvests.clone(),
                balances.clone(),
                partners.clone(),
                outbound_harvest,
                companies,
                residue_settings,
            ),
        )),
        Arc::new(TicketStockReversalRequestedSubscriber::new(
            ReverseTicketStockUseCase::new(
                movements.clone(),
                products.clone(),
                undo_guard,
                harvest_closings,
            ),
        )),
        Arc::new(InputPurchaseRegisteredSubscriber::new(
            RegisterInputPurchaseEntriesUseCase::new(movements.clone(), products.clone()),
        )),
        Arc::new(PurchaseRegisteredSubscriber::new(
            RegisterPurchaseTransferUseCase::new(
                movements.clone(),
                products.clone(),
                harvests.clone(),
                partners,
            ),
        )),
        Arc::new(FieldApplicationStockRequestedSubscriber::new(
            PostFieldApplicationStockUseCase::new(
                movements.clone(),
                products.clone(),
                harvests.clone(),
                balances,
            ),
        )),
        Arc::new(FieldApplicationReversalRequestedSubscriber::new(
            ReverseFieldApplicationStockUseCase::new(movements.clone(), products.clone()),
        )),
        Arc::new(HarvestClosedSubscriber::new(
            RegisterHarvestSurplusUseCase::new(movements, products, harvests),
        )),
        Arc::new(CompanyPurgedSubscriber::new(PurgeCompanyStockUseCase::new(
            company_stock,
        ))),
        Arc::new(PartnerPurgedSubscriber::new(
            ForgetWaiverReasonsUseCase::new(grain_debts),
        )),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::closed_months::FakeClosedMonths;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::harvest_closing_directory::FakeHarvestClosingDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::undo_check::FakeUndoCheck;

    fn registered() -> Vec<Arc<dyn EventSubscriber>> {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();
        subscribers(
            pool,
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(FakeCompanyDirectory::default()),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeClosedMonths::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
    }

    #[tokio::test]
    async fn registers_one_subscriber_per_event_inventory_consumes() {
        let registered: Vec<(&str, &str)> = registered()
            .iter()
            .map(|subscriber| (subscriber.name(), subscriber.event_type()))
            .collect();

        assert_eq!(
            registered,
            [
                ("inventory.TicketStockRequested", "TicketStockRequested"),
                (
                    "inventory.TicketStockReversalRequested",
                    "TicketStockReversalRequested"
                ),
                (
                    "inventory.InputPurchaseRegistered",
                    "InputPurchaseRegistered"
                ),
                ("inventory.PurchaseRegistered", "PurchaseRegistered"),
                (
                    "inventory.FieldApplicationStockRequested",
                    "FieldApplicationStockRequested"
                ),
                (
                    "inventory.FieldApplicationReversalRequested",
                    "FieldApplicationReversalRequested"
                ),
                ("inventory.HarvestClosed", "HarvestClosed"),
                ("inventory.CompanyPurged", "CompanyPurged"),
                ("inventory.PartnerPurged", "PartnerPurged"),
            ]
        );
    }

    #[tokio::test]
    async fn every_subscriber_is_named_after_the_module_and_its_event() {
        for subscriber in registered() {
            assert_eq!(
                subscriber.name(),
                format!("inventory.{}", subscriber.event_type())
            );
        }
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

    mod accepted_entry;
    mod closed_month;
    mod residue;
    mod delivered {
        use chrono::Utc;
        use shared_kernel::events::{
            EventEnvelope, InputPurchaseItem, InputPurchaseRegistered, InputReceiptRejected,
            MovementRegistered, PurchaseRegistered, PurchaseRejected, TicketStockPosted,
            TicketStockRejected, TicketStockRequested, TicketStockReversalRejected,
            TicketStockReversalRequested, TicketStockReversed,
        };
        use shared_kernel::value_objects::{MovementKind, TicketStockKind, TransferPurpose};
        use shared_kernel::{Caller, Page, PageRequest};
        use uuid::Uuid;

        use super::*;
        use crate::application::repositories::traits::harvest_repository::HarvestRepository;
        use crate::application::repositories::traits::movement_repository::{
            MovementFilter, MovementRecords, MovementRepository, NegativeBalance, Registration,
        };
        use crate::application::repositories::traits::product_repository::ProductRepository;
        use crate::application::usecases::fixtures::{diesel, harvest, soybean};
        use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
        use crate::enterprise::entities::product::Product;
        use crate::enterprise::value_objects::crop::Crop;
        use crate::enterprise::value_objects::movement::line_cost::LineCost;
        use crate::enterprise::value_objects::movement::origin::MovementOrigin;
        use crate::infra::database::testing::{action, migrate};

        fn unrecorded(_: &[Movement], _: &[NegativeBalance]) -> MovementRecords {
            MovementRecords {
                actions: Vec::new(),
                events: Vec::new(),
            }
        }

        pub(super) struct World {
            pub(super) pool: PgPool,
            pub(super) company_id: Uuid,
            pub(super) joao: Uuid,
            pub(super) soybean: Product,
            pub(super) diesel: Product,
            pub(super) closed_months: Arc<FakeClosedMonths>,
            pub(super) subscribers: Vec<Arc<dyn EventSubscriber>>,
        }

        pub(super) async fn world(pool: PgPool) -> World {
            migrate(&pool).await;
            let company_id = Uuid::now_v7();
            let joao = Uuid::now_v7();
            let (soybean, diesel) = (soybean(company_id), diesel(company_id));
            let products = PgProductRepository::new(pool.clone());
            for product in [&soybean, &diesel] {
                products
                    .register(product, &action(product.id()))
                    .await
                    .unwrap();
            }
            let partners = FakePartnerDirectory::default().with(company_id, joao, "João da Silva");
            let closed_months = Arc::new(FakeClosedMonths::default());
            World {
                subscribers: subscribers(
                    pool.clone(),
                    Arc::new(partners),
                    Arc::new(FakeCompanyDirectory::default()),
                    Arc::new(FakeUndoCheck::default()),
                    closed_months.clone(),
                    Arc::new(FakeHarvestClosingDirectory::default()),
                ),
                closed_months,
                pool,
                company_id,
                joao,
                soybean,
                diesel,
            }
        }

        impl World {
            pub(super) async fn deliver<E: shared_kernel::events::Event>(&self, event: &E) {
                let envelope = EventEnvelope::new(&Caller::system(None), event);
                self.deliver_envelope(&envelope).await;
                self.deliver_envelope(&envelope).await;
            }

            pub(super) async fn deliver_envelope(&self, envelope: &EventEnvelope) {
                let subscriber = self
                    .subscribers
                    .iter()
                    .find(|subscriber| subscriber.event_type() == envelope.event_type)
                    .unwrap();
                subscriber.handle(envelope).await.unwrap();
            }

            /// The harvest of the year, from 01/09/2025 to 30/04/2026.
            async fn with_harvest(&self) -> Uuid {
                let current = harvest(
                    self.company_id,
                    "Soja 2025/26",
                    Crop::Soybean,
                    "2025-09-01",
                    "2026-04-30",
                );
                PgHarvestRepository::new(self.pool.clone())
                    .register(&current, &action(current.id()))
                    .await
                    .unwrap();
                current.id()
            }

            /// What each harvest holds, whoever the owner; the empty ones are left out.
            async fn held(&self) -> Vec<(Option<Uuid>, i64)> {
                sqlx::query_as(
                    "SELECT harvest_id, quantity FROM inventory.stock_balances
                     WHERE company_id = $1 AND quantity <> 0 ORDER BY quantity",
                )
                .bind(self.company_id)
                .fetch_all(&self.pool)
                .await
                .unwrap()
            }

            fn in_the_harvest(&self, kind: TicketStockKind, grams: i64) -> TicketStockRequested {
                TicketStockRequested {
                    occurred_at: "2026-01-10T12:00:00Z".parse().unwrap(),
                    ..self.ticket(kind, grams)
                }
            }

            /// João's grain of this ticket's entry, moved by a correction that names the entry.
            async fn move_entry(
                &self,
                entry_id: Uuid,
                grams: i64,
                from: Option<Uuid>,
                to: Option<Uuid>,
            ) -> Movement {
                let line = |harvest_id, quantity| {
                    MovementLine::new(
                        self.company_id,
                        self.soybean.id(),
                        Some(self.joao),
                        harvest_id,
                        quantity,
                        LineCost::Known(0),
                    )
                };
                let correction = Movement::new(MovementDraft {
                    company_id: self.company_id,
                    kind: MovementKind::Transfer,
                    origin: MovementOrigin::Manual,
                    transfer_purpose: Some(TransferPurpose::Correction),
                    reason: None,
                    counterparty_id: None,
                    used_in_harvest_id: None,
                    occurred_at: Utc::now(),
                    lines: vec![line(from, -grams), line(to, grams)],
                })
                .unwrap();
                let registration = PgMovementRepository::with_open_months(self.pool.clone())
                    .register(std::slice::from_ref(&correction), None, &unrecorded)
                    .await
                    .unwrap();
                assert!(matches!(registration, Registration::Registered(..)));
                sqlx::query("UPDATE inventory.movements SET moved_entry_id = $1 WHERE id = $2")
                    .bind(entry_id)
                    .bind(correction.id())
                    .execute(&self.pool)
                    .await
                    .unwrap();
                correction
            }

            pub(super) async fn published<E: shared_kernel::events::Event>(&self) -> Vec<E> {
                let rows: Vec<serde_json::Value> = sqlx::query_scalar(
                    "SELECT payload FROM outbox.events WHERE event_type = $1 ORDER BY created_at, id",
                )
                .bind(E::TYPE)
                .fetch_all(&self.pool)
                .await
                .unwrap();
                rows.into_iter()
                    .map(|row| {
                        serde_json::from_value::<EventEnvelope>(row)
                            .unwrap()
                            .decode()
                            .unwrap()
                    })
                    .collect()
            }

            pub(super) async fn balance(
                &self,
                product: &Product,
                owner_id: Option<Uuid>,
            ) -> (i64, i64) {
                sqlx::query_as(
                    "SELECT quantity, value FROM inventory.stock_balances
                     WHERE company_id = $1 AND product_id = $2
                       AND owner_id IS NOT DISTINCT FROM $3 AND harvest_id IS NULL",
                )
                .bind(self.company_id)
                .bind(product.id())
                .bind(owner_id)
                .fetch_optional(&self.pool)
                .await
                .unwrap()
                .unwrap_or_default()
            }

            pub(super) async fn movements(&self) -> Page<Movement> {
                PgMovementRepository::with_open_months(self.pool.clone())
                    .list(
                        self.company_id,
                        &MovementFilter::default(),
                        &PageRequest::new(None, Some(100)).unwrap(),
                    )
                    .await
                    .unwrap()
            }

            pub(super) fn ticket(&self, kind: TicketStockKind, grams: i64) -> TicketStockRequested {
                TicketStockRequested {
                    impurity_grams: None,
                    without_harvest: false,
                    ticket_id: Uuid::now_v7(),
                    company_id: self.company_id,
                    kind,
                    product_id: self.soybean.id(),
                    owner_id: Some(self.joao),
                    counterparty_id: None,
                    harvest_id: None,
                    quantity_grams: grams,
                    occurred_at: Utc::now(),
                }
            }
        }

        #[sqlx::test(migrations = false)]
        async fn a_ticket_event_delivered_twice_posts_the_stock_and_answers_once(pool: PgPool) {
            let world = world(pool).await;
            let entry = world.ticket(TicketStockKind::Entry, 5_000);

            world.deliver(&entry).await;

            assert_eq!(
                world.balance(&world.soybean, Some(world.joao)).await,
                (5_000, 0)
            );
            assert_eq!(world.movements().await.total, 1);
            let posted = world.published::<TicketStockPosted>().await;
            let registered = world.published::<MovementRegistered>().await;
            assert_eq!(posted.len(), 1);
            assert_eq!(posted[0].ticket_id, entry.ticket_id);
            assert_eq!(posted[0].company_id, world.company_id);
            assert_eq!(registered.len(), 1);
            assert_eq!(registered[0].movement_id, posted[0].movement_id);
            assert_eq!(registered[0].source_ticket_id, Some(entry.ticket_id));
            assert_eq!(registered[0].changes[0].delta, 5_000);
        }

        #[sqlx::test(migrations = false)]
        async fn a_producers_exit_beyond_his_balance_is_posted_with_the_negative_balance(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            world
                .deliver(&world.ticket(TicketStockKind::Entry, 1_000))
                .await;
            let exit = world.ticket(TicketStockKind::Exit, 1_600);

            world.deliver(&exit).await;

            assert_eq!(
                world.balance(&world.soybean, Some(world.joao)).await,
                (-600, 0)
            );
            let posted = world.published::<TicketStockPosted>().await;
            let answer = posted
                .iter()
                .find(|event| event.ticket_id == exit.ticket_id)
                .unwrap();
            assert_eq!(
                answer.negative_balance,
                Some(shared_kernel::events::TicketNegativeBalance {
                    harvest_id: None,
                    quantity: -600,
                })
            );
            assert_eq!(posted.len(), 2);
            assert!(world.published::<TicketStockRejected>().await.is_empty());
        }

        #[sqlx::test(migrations = false)]
        async fn two_withdrawals_at_once_never_count_the_same_grain_as_covered_twice(pool: PgPool) {
            let world = world(pool).await;
            world
                .deliver(&world.ticket(TicketStockKind::Entry, 1_000))
                .await;
            let [one, other] = [(); 2].map(|()| {
                EventEnvelope::new(
                    &Caller::system(None),
                    &world.ticket(TicketStockKind::Exit, 800),
                )
            });

            tokio::join!(world.deliver_envelope(&one), world.deliver_envelope(&other),);

            let mut covered: Vec<_> = world
                .published::<MovementRegistered>()
                .await
                .iter()
                .map(|event| event.covered_quantity)
                .collect();
            covered.sort();
            assert_eq!(covered, [None, Some(200), Some(800)]);
            assert_eq!(
                world.balance(&world.soybean, Some(world.joao)).await,
                (-600, 0)
            );
        }

        #[sqlx::test(migrations = false)]
        async fn an_own_load_past_the_stock_is_posted_whole_below_zero(pool: PgPool) {
            let world = world(pool).await;
            let current = world.with_harvest().await;
            let own = |kind, grams| TicketStockRequested {
                owner_id: None,
                harvest_id: None,
                ..world.in_the_harvest(kind, grams)
            };
            world.deliver(&own(TicketStockKind::Entry, 1_000)).await;

            world.deliver(&own(TicketStockKind::Exit, 1_500)).await;

            assert!(world.published::<TicketStockRejected>().await.is_empty());
            assert_eq!(world.held().await, [(Some(current), -500)]);
        }

        #[sqlx::test(migrations = false)]
        async fn an_entry_ticket_that_covers_a_hidden_negative_balance_ends_the_hiding(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            world
                .deliver(&world.ticket(TicketStockKind::Exit, 600))
                .await;
            sqlx::query(
                "INSERT INTO inventory.negative_balance_dismissals
                   (id, company_id, user_id, product_id, owner_id, quantity, dismissed_at)
                 VALUES ($1, $2, $1, $3, $4, -600, now())",
            )
            .bind(Uuid::now_v7())
            .bind(world.company_id)
            .bind(world.soybean.id())
            .bind(world.joao)
            .execute(&world.pool)
            .await
            .unwrap();
            let hidden = || async {
                sqlx::query_scalar::<_, i64>(
                    "SELECT count(*) FROM inventory.negative_balance_dismissals
                     WHERE company_id = $1 AND covered_at IS NULL",
                )
                .bind(world.company_id)
                .fetch_one(&world.pool)
                .await
                .unwrap()
            };

            world
                .deliver(&world.ticket(TicketStockKind::Entry, 599))
                .await;
            assert_eq!(hidden().await, 1);
            world
                .deliver(&world.ticket(TicketStockKind::Entry, 1))
                .await;

            assert_eq!(hidden().await, 0);
            assert_eq!(
                world.balance(&world.soybean, Some(world.joao)).await,
                (0, 0)
            );
        }

        #[sqlx::test(migrations = false)]
        async fn a_refused_ticket_is_answered_once_and_writes_no_movement(pool: PgPool) {
            let world = world(pool).await;
            world
                .deliver(&world.ticket(TicketStockKind::Entry, 1_000))
                .await;
            let urea = crate::application::usecases::fixtures::urea(world.company_id);
            PgProductRepository::new(world.pool.clone())
                .register(&urea, &action(urea.id()))
                .await
                .unwrap();
            let too_much = TicketStockRequested {
                owner_id: None,
                product_id: urea.id(),
                ..world.ticket(TicketStockKind::Exit, 1_001)
            };
            let unknown = TicketStockRequested {
                product_id: Uuid::now_v7(),
                ..world.ticket(TicketStockKind::Entry, 10)
            };
            let stranger = TicketStockRequested {
                owner_id: Some(Uuid::now_v7()),
                ..world.ticket(TicketStockKind::Entry, 10)
            };

            for refused in [&too_much, &unknown, &stranger] {
                world.deliver(refused).await;
            }

            let rejected = world.published::<TicketStockRejected>().await;
            let codes: Vec<&str> = rejected.iter().map(|event| event.code.as_str()).collect();
            assert_eq!(
                codes,
                ["insufficient_stock", "product_not_found", "owner_not_found"]
            );
            assert_eq!(rejected[0].ticket_id, too_much.ticket_id);
            assert_eq!(world.movements().await.total, 1);
            assert_eq!(
                world.balance(&world.soybean, Some(world.joao)).await,
                (1_000, 0)
            );
            let actions: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'
                   AND payload->'payload'->>'action' LIKE 'inventory.movement.%'",
            )
            .fetch_one(&world.pool)
            .await
            .unwrap();
            assert_eq!(actions, 1);
        }

        #[sqlx::test(migrations = false)]
        async fn a_ticket_reversal_delivered_twice_reverses_once_and_a_second_request_finds_it_reversed(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            let entry = world.ticket(TicketStockKind::Entry, 5_000);
            world.deliver(&entry).await;
            let posted = world.published::<TicketStockPosted>().await.remove(0);
            let reverse = TicketStockReversalRequested {
                residue_movement_id: None,
                ticket_id: entry.ticket_id,
                company_id: world.company_id,
                movement_id: posted.movement_id,
            };

            world.deliver(&reverse).await;
            world.deliver(&reverse).await;

            assert_eq!(
                world.balance(&world.soybean, Some(world.joao)).await,
                (0, 0)
            );
            assert_eq!(world.movements().await.total, 2);
            let reversed = world.published::<TicketStockReversed>().await;
            assert_eq!(reversed.len(), 2);
            assert_eq!(reversed[0].movement_id, reversed[1].movement_id);
            assert_eq!(reversed[0].ticket_id, entry.ticket_id);
            let registered = world.published::<MovementRegistered>().await;
            assert_eq!(registered.len(), 2);
            assert_eq!(registered[1].reverses_id, Some(posted.movement_id));
            assert_eq!(registered[1].source_ticket_id, Some(entry.ticket_id));
            assert_eq!(registered[1].changes[0].delta, -5_000);
        }

        #[sqlx::test(migrations = false)]
        async fn a_moved_entry_is_undone_where_its_grain_is_and_no_other_balance_changes(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            let harvest = world.with_harvest().await;
            let entry = world.in_the_harvest(TicketStockKind::Entry, 500);
            world.deliver(&entry).await;
            world
                .deliver(&world.in_the_harvest(TicketStockKind::Entry, 300))
                .await;
            let posted = world.published::<TicketStockPosted>().await.remove(0);
            for (from, to) in [
                (Some(harvest), None),
                (None, Some(harvest)),
                (Some(harvest), None),
            ] {
                world.move_entry(posted.movement_id, 500, from, to).await;
            }
            assert_eq!(world.held().await, [(Some(harvest), 300), (None, 500)]);

            world
                .deliver(&TicketStockReversalRequested {
                    residue_movement_id: None,
                    ticket_id: entry.ticket_id,
                    company_id: world.company_id,
                    movement_id: posted.movement_id,
                })
                .await;

            assert_eq!(world.held().await, [(Some(harvest), 300)]);
            assert!(
                world
                    .published::<TicketStockReversalRejected>()
                    .await
                    .is_empty()
            );
            let movements = world.movements().await;
            assert_eq!(movements.total, 9);
            let reversal = movements
                .items
                .iter()
                .find(|movement| movement.origin() == MovementOrigin::Reversal(posted.movement_id))
                .unwrap();
            let reversed = world.published::<TicketStockReversed>().await.remove(0);
            assert_eq!(reversed.movement_id, reversal.id());
        }

        #[sqlx::test(migrations = false)]
        async fn the_moves_of_an_entry_are_only_its_own_in_force_and_of_its_company(pool: PgPool) {
            let world = world(pool).await;
            let harvest = world.with_harvest().await;
            for _ in 0..2 {
                world
                    .deliver(&world.in_the_harvest(TicketStockKind::Entry, 500))
                    .await;
            }
            let posted = world.published::<TicketStockPosted>().await;
            let [entry, other] = [posted[0].movement_id, posted[1].movement_id];
            let first = world.move_entry(entry, 500, Some(harvest), None).await;
            world.move_entry(other, 500, Some(harvest), None).await;
            let last = world.move_entry(entry, 500, None, Some(harvest)).await;
            let undone = world.move_entry(entry, 500, Some(harvest), None).await;
            let repository = PgMovementRepository::with_open_months(world.pool.clone());
            repository
                .register(
                    &[Movement::reversal(&undone, undone.occurred_at()).unwrap()],
                    None,
                    &unrecorded,
                )
                .await
                .unwrap();
            let moves = |company_id, entry_id| repository.find_moves_of(company_id, entry_id);

            let found: Vec<Uuid> = moves(world.company_id, entry)
                .await
                .unwrap()
                .iter()
                .map(Movement::id)
                .collect();

            assert_eq!(found, [last.id(), first.id()]);
            assert!(moves(Uuid::now_v7(), entry).await.unwrap().is_empty());
        }

        #[sqlx::test(migrations = false)]
        async fn a_ticket_over_three_harvests_makes_one_exit_each_and_its_reversal_undoes_them_all(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            let harvests = PgHarvestRepository::new(world.pool.clone());
            let [oldest, middle, current] = [
                ("Soja 2023/24", "2023-09-01", "2024-04-30"),
                ("Soja 2024/25", "2024-09-01", "2025-04-30"),
                ("Soja 2025/26", "2025-09-01", "2026-04-30"),
            ]
            .map(|(name, from, to)| harvest(world.company_id, name, Crop::Soybean, from, to));
            for harvest in [&oldest, &middle, &current] {
                harvests
                    .register(harvest, &action(harvest.id()))
                    .await
                    .unwrap();
            }
            let entry = |harvest_id, grams| TicketStockRequested {
                harvest_id: Some(harvest_id),
                ..world.ticket(TicketStockKind::Entry, grams)
            };
            for entry in [
                entry(oldest.id(), 100),
                entry(middle.id(), 200),
                entry(current.id(), 50),
            ] {
                world.deliver(&entry).await;
            }
            let left = || async {
                sqlx::query_as::<_, (Option<Uuid>, i64)>(
                    "SELECT harvest_id, quantity FROM inventory.stock_balances
                     WHERE company_id = $1 AND quantity <> 0 ORDER BY quantity",
                )
                .bind(world.company_id)
                .fetch_all(&world.pool)
                .await
                .unwrap()
            };
            let exit = world.ticket(TicketStockKind::Exit, 400);

            world.deliver(&exit).await;

            assert_eq!(left().await, [(Some(current.id()), -50)]);
            let posted = world.published::<TicketStockPosted>().await.pop().unwrap();
            assert_eq!(posted.ticket_id, exit.ticket_id);
            assert_eq!(posted.harvest_id, None);
            let negative = posted.negative_balance.unwrap();
            assert_eq!(
                (negative.harvest_id, negative.quantity),
                (Some(current.id()), -50)
            );
            let changes: Vec<_> = world
                .published::<MovementRegistered>()
                .await
                .into_iter()
                .filter(|event| event.source_ticket_id == Some(exit.ticket_id))
                .map(|event| (event.changes[0].harvest_id, event.changes[0].delta))
                .collect();
            assert_eq!(
                changes,
                [
                    (Some(oldest.id()), -100),
                    (Some(middle.id()), -200),
                    (Some(current.id()), -100),
                ]
            );

            world
                .deliver(&TicketStockReversalRequested {
                    residue_movement_id: None,
                    ticket_id: exit.ticket_id,
                    company_id: world.company_id,
                    movement_id: posted.movement_id,
                })
                .await;

            assert_eq!(
                left().await,
                [
                    (Some(current.id()), 50),
                    (Some(oldest.id()), 100),
                    (Some(middle.id()), 200),
                ]
            );
            assert_eq!(world.published::<TicketStockReversed>().await.len(), 1);
            assert_eq!(world.movements().await.total, 9);

            let without_harvest = TicketStockRequested {
                occurred_at: "2020-01-10T12:00:00Z".parse().unwrap(),
                ..world.ticket(TicketStockKind::Entry, 30)
            };
            world.deliver(&without_harvest).await;
            world
                .deliver(&TicketStockRequested {
                    quantity_grams: 310,
                    ..exit
                })
                .await;

            assert_eq!(
                left().await,
                [(None, 30), (Some(current.id()), 40)],
                "the split ticket keeps its three harvests, without the grain that came later"
            );
        }

        #[sqlx::test(migrations = false)]
        async fn an_event_without_the_sem_safra_field_picks_the_harvest_as_before(pool: PgPool) {
            let world = world(pool).await;
            let current = world.with_harvest().await;
            let mut older = EventEnvelope::new(
                &Caller::system(None),
                &world.in_the_harvest(TicketStockKind::Entry, 500),
            );
            older
                .payload
                .as_object_mut()
                .unwrap()
                .remove("without_harvest")
                .unwrap();

            world.deliver_envelope(&older).await;
            assert_eq!(world.held().await, [(Some(current), 500)]);
            world
                .deliver(&TicketStockRequested {
                    without_harvest: true,
                    ..world.in_the_harvest(TicketStockKind::Entry, 70)
                })
                .await;

            assert_eq!(world.held().await, [(None, 70), (Some(current), 500)]);
        }

        #[sqlx::test(migrations = false)]
        async fn a_sem_safra_ticket_is_undone_and_relaunched_with_and_without_the_choice(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            let current = world.with_harvest().await;
            for (without_harvest, grams) in [(true, 100), (false, 300)] {
                world
                    .deliver(&TicketStockRequested {
                        without_harvest,
                        ..world.in_the_harvest(TicketStockKind::Entry, grams)
                    })
                    .await;
            }
            let before = [(None, 100), (Some(current), 300)];
            assert_eq!(world.held().await, before);
            let exit = world.in_the_harvest(TicketStockKind::Exit, 250);

            for (without_harvest, after) in [
                (false, vec![(Some(current), 150)]),
                (true, vec![(None, -150), (Some(current), 300)]),
                (false, vec![(Some(current), 150)]),
            ] {
                world
                    .deliver(&TicketStockRequested {
                        without_harvest,
                        ..exit.clone()
                    })
                    .await;
                assert_eq!(world.held().await, after);

                let posted = world.published::<TicketStockPosted>().await.pop().unwrap();
                assert_eq!(posted.ticket_id, exit.ticket_id);
                assert_eq!(posted.negative_balance.is_some(), without_harvest);
                world
                    .deliver(&TicketStockReversalRequested {
                        residue_movement_id: None,
                        ticket_id: exit.ticket_id,
                        company_id: world.company_id,
                        movement_id: posted.movement_id,
                    })
                    .await;
                assert_eq!(world.held().await, before);
            }
            assert_eq!(world.published::<TicketStockReversed>().await.len(), 3);
        }

        #[sqlx::test(migrations = false)]
        async fn two_sem_safra_exits_at_once_never_take_the_grain_of_a_harvest(pool: PgPool) {
            let world = world(pool).await;
            let current = world.with_harvest().await;
            let own = |kind, grams, without_harvest| TicketStockRequested {
                owner_id: None,
                without_harvest,
                ..world.in_the_harvest(kind, grams)
            };
            world
                .deliver(&own(TicketStockKind::Entry, 1_000, true))
                .await;
            world
                .deliver(&own(TicketStockKind::Entry, 5_000, false))
                .await;
            let [one, other] = [800, 800].map(|grams| {
                EventEnvelope::new(
                    &Caller::system(None),
                    &own(TicketStockKind::Exit, grams, true),
                )
            });

            tokio::join!(world.deliver_envelope(&one), world.deliver_envelope(&other),);

            assert!(world.published::<TicketStockRejected>().await.is_empty());
            assert_eq!(world.held().await, [(None, -600), (Some(current), 5_000)]);
        }

        #[sqlx::test(migrations = false)]
        async fn a_ticket_reversal_without_the_stock_is_refused_and_changes_nothing(pool: PgPool) {
            let world = world(pool).await;
            let entry = world.ticket(TicketStockKind::Entry, 5_000);
            world.deliver(&entry).await;
            let posted = world.published::<TicketStockPosted>().await.remove(0);
            world
                .deliver(&world.ticket(TicketStockKind::Exit, 4_000))
                .await;

            world
                .deliver(&TicketStockReversalRequested {
                    residue_movement_id: None,
                    ticket_id: entry.ticket_id,
                    company_id: world.company_id,
                    movement_id: posted.movement_id,
                })
                .await;

            let rejected = world.published::<TicketStockReversalRejected>().await;
            assert_eq!(rejected.len(), 1);
            assert_eq!(rejected[0].code, "insufficient_stock");
            assert_eq!(
                world.balance(&world.soybean, Some(world.joao)).await,
                (1_000, 0)
            );
            assert_eq!(world.movements().await.total, 2);
        }

        #[sqlx::test(migrations = false)]
        async fn an_input_purchase_delivered_twice_enters_each_item_once_with_its_cost(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            let purchase = InputPurchaseRegistered {
                input_purchase_id: Uuid::now_v7(),
                input_receipt_id: None,
                company_id: world.company_id,
                occurred_at: Utc::now(),
                items: vec![
                    InputPurchaseItem {
                        product_id: world.diesel.id(),
                        quantity: 2_000_000,
                        cost: 1_200_000,
                    },
                    InputPurchaseItem {
                        product_id: world.diesel.id(),
                        quantity: 1_000_000,
                        cost: 630_000,
                    },
                ],
            };

            world.deliver(&purchase).await;

            assert_eq!(
                world.balance(&world.diesel, None).await,
                (3_000_000, 1_830_000)
            );
            let movements = world.movements().await;
            assert_eq!(movements.total, 2);
            let registered = world.published::<MovementRegistered>().await;
            assert_eq!(registered.len(), 2);
            assert!(
                registered
                    .iter()
                    .all(|event| event.input_purchase_id == Some(purchase.input_purchase_id))
            );
        }

        #[sqlx::test(migrations = false)]
        async fn a_receipt_enters_once_with_its_id_and_an_older_message_without_one(pool: PgPool) {
            let world = world(pool).await;
            let receipt = InputPurchaseRegistered {
                input_purchase_id: Uuid::now_v7(),
                input_receipt_id: Some(Uuid::now_v7()),
                company_id: world.company_id,
                occurred_at: Utc::now(),
                items: vec![InputPurchaseItem {
                    product_id: world.diesel.id(),
                    quantity: 2_000,
                    cost: 1_200,
                }],
            };
            let mut older = EventEnvelope::new(&Caller::system(None), &receipt);
            let payload = older.payload.as_object_mut().unwrap();
            payload.remove("input_receipt_id").unwrap();

            world.deliver(&receipt).await;
            world.deliver_envelope(&older).await;

            assert_eq!(world.balance(&world.diesel, None).await, (4_000, 2_400));
            let mut receipts: Vec<Option<Uuid>> = world
                .movements()
                .await
                .items
                .iter()
                .map(Movement::input_receipt_id)
                .collect();
            receipts.sort();
            assert_eq!(receipts, [None, receipt.input_receipt_id]);
        }

        #[sqlx::test(migrations = false)]
        async fn a_receipt_with_a_product_deleted_for_good_is_refused_once_and_never_enters(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            PgProductRepository::new(world.pool.clone())
                .purge(&world.diesel, &action(world.diesel.id()), &[])
                .await
                .unwrap();
            let (input_purchase_id, input_receipt_id) = (Uuid::now_v7(), Uuid::now_v7());
            let item = |product: &Product| InputPurchaseItem {
                product_id: product.id(),
                quantity: 5,
                cost: 0,
            };

            world
                .deliver(&InputPurchaseRegistered {
                    input_purchase_id,
                    input_receipt_id: Some(input_receipt_id),
                    company_id: world.company_id,
                    occurred_at: Utc::now(),
                    items: vec![item(&world.soybean), item(&world.diesel)],
                })
                .await;

            assert_eq!(
                world.published::<InputReceiptRejected>().await,
                [InputReceiptRejected {
                    company_id: world.company_id,
                    input_purchase_id,
                    input_receipt_id,
                    code: "product_not_found".to_string(),
                }]
            );
            assert_eq!(world.movements().await.total, 0);
            assert!(world.published::<MovementRegistered>().await.is_empty());
            assert_eq!(inbox_entries(&world).await, 1);
        }

        #[sqlx::test(migrations = false)]
        async fn a_purchase_delivered_twice_moves_the_grain_once_and_a_refused_one_answers_once(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            world
                .deliver(&world.ticket(TicketStockKind::Entry, 5_000))
                .await;
            let purchase = |producer_id: Uuid, quantity: i64| PurchaseRegistered {
                purchase_id: Uuid::now_v7(),
                company_id: world.company_id,
                producer_id,
                product_id: world.soybean.id(),
                harvest_id: None,
                quantity,
                occurred_at: Utc::now(),
                fiscal_invoice_id: None,
            };
            let bought = purchase(world.joao, 3_000);
            let too_much = PurchaseRegistered {
                product_id: Uuid::now_v7(),
                ..purchase(world.joao, 3_000)
            };
            let stranger = purchase(Uuid::now_v7(), 1);

            world.deliver(&bought).await;
            world.deliver(&too_much).await;
            world.deliver(&stranger).await;

            assert_eq!(
                world.balance(&world.soybean, Some(world.joao)).await,
                (2_000, 0)
            );
            assert_eq!(world.balance(&world.soybean, None).await, (3_000, 0));
            let rejected = world.published::<PurchaseRejected>().await;
            let answers: Vec<(Uuid, &str)> = rejected
                .iter()
                .map(|event| (event.purchase_id, event.code.as_str()))
                .collect();
            assert_eq!(
                answers,
                [
                    (too_much.purchase_id, "product_not_found"),
                    (stranger.purchase_id, "owner_not_found")
                ]
            );
            let registered = world.published::<MovementRegistered>().await;
            assert_eq!(
                registered
                    .iter()
                    .filter(|event| event.purchase_id == Some(bought.purchase_id))
                    .count(),
                1
            );
        }

        fn purchase_of(world: &World, quantity: i64) -> PurchaseRegistered {
            PurchaseRegistered {
                purchase_id: Uuid::now_v7(),
                company_id: world.company_id,
                producer_id: world.joao,
                product_id: world.soybean.id(),
                harvest_id: None,
                quantity,
                occurred_at: Utc::now(),
                fiscal_invoice_id: None,
            }
        }

        #[sqlx::test(migrations = false)]
        async fn a_grain_purchase_beyond_the_producers_balance_leaves_him_negative_and_fills_the_company_stock(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            world
                .deliver(&world.ticket(TicketStockKind::Entry, 1_000))
                .await;
            let bought = purchase_of(&world, 3_000);

            world.deliver(&bought).await;

            assert_eq!(
                world.balance(&world.soybean, Some(world.joao)).await,
                (-2_000, 0)
            );
            assert_eq!(world.balance(&world.soybean, None).await, (3_000, 0));
            assert!(world.published::<PurchaseRejected>().await.is_empty());
            let registered: Vec<MovementRegistered> = world
                .published::<MovementRegistered>()
                .await
                .into_iter()
                .filter(|event| event.purchase_id == Some(bought.purchase_id))
                .collect();
            assert_eq!(registered.len(), 1);
            let mut changes: Vec<(Option<Uuid>, i64)> = registered[0]
                .changes
                .iter()
                .map(|change| {
                    assert_eq!(change.company_id, world.company_id);
                    assert_eq!(change.product_id, world.soybean.id());
                    assert_eq!(change.harvest_id, None);
                    (change.owner_id, change.delta)
                })
                .collect();
            changes.sort();
            assert_eq!(changes, [(None, 3_000), (Some(world.joao), -3_000)]);
            let afters: Vec<serde_json::Value> = sqlx::query_scalar(
                "SELECT payload->'payload'->'after' FROM outbox.events
                 WHERE event_type = 'ActionPerformed'
                   AND payload->'payload'->>'action' LIKE 'inventory.movement.%'
                   AND jsonb_array_length(payload->'payload'->'after'->'negative_balances') > 0",
            )
            .fetch_all(&world.pool)
            .await
            .unwrap();
            assert_eq!(afters.len(), 1);
            assert_eq!(afters[0]["id"], registered[0].movement_id.to_string());
            let negatives = afters[0]["negative_balances"].as_array().unwrap();
            assert_eq!(negatives.len(), 1);
            assert_eq!(negatives[0]["quantity"], -2_000);
            assert_eq!(negatives[0]["owner_id"], world.joao.to_string());
            assert_eq!(negatives[0]["company_id"], world.company_id.to_string());
        }

        #[sqlx::test(migrations = false)]
        async fn a_purchase_of_a_product_outside_grain_beyond_the_balance_leaves_the_producer_negative(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            let bought = PurchaseRegistered {
                product_id: world.diesel.id(),
                ..purchase_of(&world, 3_000)
            };

            world.deliver(&bought).await;

            assert_eq!(
                world.balance(&world.diesel, Some(world.joao)).await,
                (-3_000, 0)
            );
            assert_eq!(world.balance(&world.diesel, None).await, (3_000, 0));
            assert!(world.published::<PurchaseRejected>().await.is_empty());
        }

        #[sqlx::test(migrations = false)]
        async fn a_grain_purchase_and_a_sale_that_covers_the_producer_at_the_same_time_never_deadlock(
            pool: PgPool,
        ) {
            use crate::enterprise::entities::movement::{MovementDraft, MovementLine};
            use crate::enterprise::value_objects::movement::line_cost::LineCost;
            use crate::enterprise::value_objects::movement::origin::MovementOrigin;
            use shared_kernel::value_objects::{MovementKind, TransferPurpose};

            let world = world(pool).await;
            world
                .deliver(&TicketStockRequested {
                    owner_id: None,
                    ..world.ticket(TicketStockKind::Entry, 100_000)
                })
                .await;
            let repository = PgMovementRepository::with_open_months(world.pool.clone());
            let records = |saved: &[Movement], _: &[_]| {
                crate::application::repositories::traits::movement_repository::MovementRecords {
                    actions: saved.iter().map(|movement| action(movement.id())).collect(),
                    events: Vec::new(),
                }
            };
            let rounds = 10;
            for _ in 0..rounds {
                let sale = Movement::new(MovementDraft {
                    company_id: world.company_id,
                    kind: MovementKind::Transfer,
                    origin: MovementOrigin::Manual,
                    transfer_purpose: Some(TransferPurpose::Sale),
                    reason: None,
                    counterparty_id: None,
                    used_in_harvest_id: None,
                    occurred_at: shared_kernel::now(),
                    lines: vec![
                        MovementLine::new(
                            world.company_id,
                            world.soybean.id(),
                            None,
                            None,
                            -1_500,
                            LineCost::Average,
                        ),
                        MovementLine::new(
                            world.company_id,
                            world.soybean.id(),
                            Some(world.joao),
                            None,
                            1_500,
                            LineCost::FromOrigin,
                        ),
                    ],
                })
                .unwrap();
                let bought = purchase_of(&world, 2_000);

                let (_, sold) = tokio::join!(
                    world.deliver(&bought),
                    repository.register(std::slice::from_ref(&sale), None, &records)
                );

                assert!(
                    matches!(sold.unwrap(), crate::application::repositories::traits::movement_repository::Registration::Registered(..)),
                    "the sale must register"
                );
            }

            assert_eq!(
                world.balance(&world.soybean, Some(world.joao)).await,
                (-500 * rounds, 0)
            );
            assert_eq!(
                world.balance(&world.soybean, None).await,
                (100_000 + 500 * rounds, 0)
            );
            assert!(world.published::<PurchaseRejected>().await.is_empty());
        }

        #[sqlx::test(migrations = false)]
        async fn a_company_purge_delivered_twice_erases_the_company_once(pool: PgPool) {
            let world = world(pool).await;
            world
                .deliver(&world.ticket(TicketStockKind::Entry, 5_000))
                .await;
            let other = soybean(Uuid::now_v7());
            PgProductRepository::new(world.pool.clone())
                .register(&other, &action(other.id()))
                .await
                .unwrap();

            sqlx::query(
                "INSERT INTO inventory.negative_balance_dismissals
                   (id, company_id, user_id, product_id, quantity, dismissed_at)
                 VALUES ($1, $2, $1, $1, -1, now())",
            )
            .bind(Uuid::now_v7())
            .bind(world.company_id)
            .execute(&world.pool)
            .await
            .unwrap();
            let accepted = sqlx::query(
                "INSERT INTO inventory.entry_reversal_acceptances
                   (movement_id, accepted_by, company_id, balance_after, accepted_at)
                 SELECT id, id, company_id, -1, now() FROM inventory.movements",
            )
            .execute(&world.pool)
            .await
            .unwrap();
            assert_eq!(accepted.rows_affected(), 1);

            world
                .deliver(&shared_kernel::events::CompanyPurged {
                    company_id: world.company_id,
                })
                .await;

            let remaining = |table: &'static str| {
                let pool = world.pool.clone();
                async move {
                    sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
                        "SELECT count(*) FROM inventory.{table} WHERE company_id = $1"
                    )))
                    .bind(world.company_id)
                    .fetch_one(&pool)
                    .await
                    .unwrap()
                }
            };
            assert_eq!(remaining("products").await, 0);
            assert_eq!(remaining("stock_balances").await, 0);
            assert_eq!(remaining("negative_balance_dismissals").await, 0);
            assert_eq!(remaining("entry_reversal_acceptances").await, 0);
            assert_eq!(remaining("movements").await, 0);
            let others: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory.products")
                .fetch_one(&world.pool)
                .await
                .unwrap();
            assert_eq!(others, 1);
            let purges: Vec<serde_json::Value> = sqlx::query_scalar(
                "SELECT payload FROM outbox.events WHERE event_type = 'ActionPerformed'
                   AND payload->'payload'->>'action' = 'inventory.company_purged'",
            )
            .fetch_all(&world.pool)
            .await
            .unwrap();
            assert_eq!(purges.len(), 1);
            assert_eq!(purges[0]["payload"]["after"]["movements"], 1);
            assert_eq!(purges[0]["payload"]["after"]["products"], 2);
        }

        #[sqlx::test(migrations = false)]
        async fn quantities_that_are_not_positive_are_answered_invalid_once_and_write_nothing(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            let tickets: Vec<TicketStockRequested> = [0, -1, i64::MIN]
                .into_iter()
                .map(|grams| world.ticket(TicketStockKind::Entry, grams))
                .collect();
            let purchases: Vec<PurchaseRegistered> = [0, -5, i64::MIN]
                .into_iter()
                .map(|quantity| PurchaseRegistered {
                    purchase_id: Uuid::now_v7(),
                    company_id: world.company_id,
                    producer_id: world.joao,
                    product_id: world.soybean.id(),
                    harvest_id: None,
                    quantity,
                    occurred_at: Utc::now(),
                    fiscal_invoice_id: None,
                })
                .collect();

            for ticket in &tickets {
                world.deliver(ticket).await;
            }
            for purchase in &purchases {
                world.deliver(purchase).await;
            }

            let rejected = world.published::<TicketStockRejected>().await;
            assert_eq!(
                rejected
                    .iter()
                    .map(|event| (event.ticket_id, event.code.as_str()))
                    .collect::<Vec<_>>(),
                tickets
                    .iter()
                    .map(|ticket| (ticket.ticket_id, "invalid"))
                    .collect::<Vec<_>>()
            );
            let refused = world.published::<PurchaseRejected>().await;
            assert_eq!(
                refused
                    .iter()
                    .map(|event| (event.purchase_id, event.code.as_str()))
                    .collect::<Vec<_>>(),
                purchases
                    .iter()
                    .map(|purchase| (purchase.purchase_id, "invalid"))
                    .collect::<Vec<_>>()
            );
            assert_eq!(world.movements().await.total, 0);
            assert_eq!(
                world.balance(&world.soybean, Some(world.joao)).await,
                (0, 0)
            );
            let inbox: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory.inbox")
                .fetch_one(&world.pool)
                .await
                .unwrap();
            assert_eq!(inbox, 6);
        }

        #[sqlx::test(migrations = false)]
        async fn an_input_purchase_with_an_invalid_item_fails_every_time_and_enters_nothing(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            let subscriber = world
                .subscribers
                .iter()
                .find(|subscriber| {
                    subscriber.event_type()
                        == <InputPurchaseRegistered as shared_kernel::events::Event>::TYPE
                })
                .unwrap();

            for (quantity, cost) in [(0, 10), (-3, 10), (i64::MIN, 0), (5, -1)] {
                let purchase = InputPurchaseRegistered {
                    input_purchase_id: Uuid::now_v7(),
                    input_receipt_id: None,
                    company_id: world.company_id,
                    occurred_at: Utc::now(),
                    items: vec![
                        InputPurchaseItem {
                            product_id: world.diesel.id(),
                            quantity: 100,
                            cost: 50,
                        },
                        InputPurchaseItem {
                            product_id: world.diesel.id(),
                            quantity,
                            cost,
                        },
                    ],
                };
                let envelope = EventEnvelope::new(&Caller::system(None), &purchase);

                for _ in 0..2 {
                    let error = subscriber.handle(&envelope).await.unwrap_err().to_string();
                    assert!(
                        error.ends_with(
                            "Um item da compra de insumos tem quantidade ou custo inválido."
                        ),
                        "{error}"
                    );
                }
            }

            assert_eq!(world.movements().await.total, 0);
            assert_eq!(world.balance(&world.diesel, None).await, (0, 0));
            let inbox: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory.inbox")
                .fetch_one(&world.pool)
                .await
                .unwrap();
            assert_eq!(inbox, 0);
            assert!(world.published::<MovementRegistered>().await.is_empty());
        }

        #[sqlx::test(migrations = false)]
        async fn a_removed_product_refuses_a_ticket_and_a_purchase_but_takes_an_input_purchase(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            let mut soybean = world.soybean.clone();
            let mut diesel = world.diesel.clone();
            soybean.remove();
            diesel.remove();
            let products = PgProductRepository::new(world.pool.clone());
            products
                .save(&soybean, &action(soybean.id()))
                .await
                .unwrap();
            products.save(&diesel, &action(diesel.id())).await.unwrap();
            let ticket = world.ticket(TicketStockKind::Entry, 1_000);
            let purchase = PurchaseRegistered {
                purchase_id: Uuid::now_v7(),
                company_id: world.company_id,
                producer_id: world.joao,
                product_id: world.soybean.id(),
                harvest_id: None,
                quantity: 10,
                occurred_at: Utc::now(),
                fiscal_invoice_id: None,
            };
            let input = InputPurchaseRegistered {
                input_purchase_id: Uuid::now_v7(),
                input_receipt_id: None,
                company_id: world.company_id,
                occurred_at: Utc::now(),
                items: vec![InputPurchaseItem {
                    product_id: world.diesel.id(),
                    quantity: 100,
                    cost: 50,
                }],
            };

            world.deliver(&ticket).await;
            world.deliver(&purchase).await;
            world.deliver(&input).await;

            let rejected = world.published::<TicketStockRejected>().await;
            assert_eq!(rejected.len(), 1);
            assert_eq!(rejected[0].code, "product_not_found");
            let refused = world.published::<PurchaseRejected>().await;
            assert_eq!(refused.len(), 1);
            assert_eq!(refused[0].code, "product_not_found");
            assert_eq!(world.movements().await.total, 1);
            assert_eq!(world.balance(&world.diesel, None).await, (100, 50));
            assert_eq!(
                world.balance(&world.soybean, Some(world.joao)).await,
                (0, 0)
            );
        }

        async fn inbox_entries(world: &World) -> i64 {
            sqlx::query_scalar("SELECT count(*) FROM inventory.inbox")
                .fetch_one(&world.pool)
                .await
                .unwrap()
        }

        #[sqlx::test(migrations = false)]
        async fn a_ticket_that_would_overflow_the_balance_is_answered_invalid_once_and_writes_nothing(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            world
                .deliver(&world.ticket(TicketStockKind::Entry, i64::MAX))
                .await;
            let overflowing = world.ticket(TicketStockKind::Entry, 1);

            world.deliver(&overflowing).await;

            let rejected = world.published::<TicketStockRejected>().await;
            assert_eq!(rejected.len(), 1);
            assert_eq!(rejected[0].ticket_id, overflowing.ticket_id);
            assert_eq!(rejected[0].company_id, world.company_id);
            assert_eq!(rejected[0].code, "invalid");
            assert_eq!(world.movements().await.total, 1);
            assert_eq!(
                world.balance(&world.soybean, Some(world.joao)).await,
                (i64::MAX, 0)
            );
            assert_eq!(world.published::<MovementRegistered>().await.len(), 1);
            assert_eq!(inbox_entries(&world).await, 2);
        }

        #[sqlx::test(migrations = false)]
        async fn a_purchase_that_would_overflow_the_company_stock_is_answered_invalid_once_and_moves_nothing(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            world
                .deliver(&world.ticket(TicketStockKind::Entry, 10))
                .await;
            world
                .deliver(&TicketStockRequested {
                    owner_id: None,
                    ..world.ticket(TicketStockKind::Entry, i64::MAX)
                })
                .await;
            let purchase = PurchaseRegistered {
                purchase_id: Uuid::now_v7(),
                company_id: world.company_id,
                producer_id: world.joao,
                product_id: world.soybean.id(),
                harvest_id: None,
                quantity: 10,
                occurred_at: Utc::now(),
                fiscal_invoice_id: None,
            };

            world.deliver(&purchase).await;

            let refused = world.published::<PurchaseRejected>().await;
            assert_eq!(refused.len(), 1);
            assert_eq!(refused[0].purchase_id, purchase.purchase_id);
            assert_eq!(refused[0].code, "invalid");
            assert_eq!(world.movements().await.total, 2);
            assert_eq!(
                world.balance(&world.soybean, Some(world.joao)).await,
                (10, 0)
            );
            assert_eq!(world.balance(&world.soybean, None).await, (i64::MAX, 0));
            assert_eq!(world.published::<MovementRegistered>().await.len(), 2);
            assert_eq!(inbox_entries(&world).await, 3);
        }

        #[sqlx::test(migrations = false)]
        async fn a_ticket_reversal_that_would_overflow_the_balance_is_answered_invalid_once_and_changes_nothing(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            world
                .deliver(&world.ticket(TicketStockKind::Entry, 5_000))
                .await;
            let exit = world.ticket(TicketStockKind::Exit, 4_000);
            world.deliver(&exit).await;
            world
                .deliver(&world.ticket(TicketStockKind::Entry, i64::MAX - 1_000))
                .await;
            let posted = world.published::<TicketStockPosted>().await;
            let reverse = TicketStockReversalRequested {
                residue_movement_id: None,
                ticket_id: exit.ticket_id,
                company_id: world.company_id,
                movement_id: posted
                    .iter()
                    .find(|posted| posted.ticket_id == exit.ticket_id)
                    .unwrap()
                    .movement_id,
            };

            world.deliver(&reverse).await;

            let rejected = world.published::<TicketStockReversalRejected>().await;
            assert_eq!(rejected.len(), 1);
            assert_eq!(rejected[0].ticket_id, exit.ticket_id);
            assert_eq!(rejected[0].code, "invalid");
            assert!(world.published::<TicketStockReversed>().await.is_empty());
            assert_eq!(
                world.balance(&world.soybean, Some(world.joao)).await,
                (i64::MAX, 0)
            );
            assert_eq!(world.movements().await.total, 3);
            assert_eq!(inbox_entries(&world).await, 4);
        }

        #[sqlx::test(migrations = false)]
        async fn an_input_purchase_that_would_overflow_a_balance_fails_every_time_and_enters_nothing(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            let item = |quantity: i64| InputPurchaseItem {
                product_id: world.diesel.id(),
                quantity,
                cost: 50,
            };
            let purchase = |items: Vec<InputPurchaseItem>| InputPurchaseRegistered {
                input_purchase_id: Uuid::now_v7(),
                input_receipt_id: None,
                company_id: world.company_id,
                occurred_at: Utc::now(),
                items,
            };
            world.deliver(&purchase(vec![item(i64::MAX)])).await;
            let subscriber = world
                .subscribers
                .iter()
                .find(|subscriber| {
                    subscriber.event_type()
                        == <InputPurchaseRegistered as shared_kernel::events::Event>::TYPE
                })
                .unwrap();

            for overflowing in [vec![item(1)], vec![item(2), item(i64::MAX)]] {
                let envelope = EventEnvelope::new(&Caller::system(None), &purchase(overflowing));
                for _ in 0..2 {
                    let error = subscriber.handle(&envelope).await.unwrap_err().to_string();
                    assert!(
                        error.ends_with(
                            "Um item da compra de insumos tem quantidade ou custo inválido."
                        ),
                        "{error}"
                    );
                }
            }

            assert_eq!(world.movements().await.total, 1);
            assert_eq!(world.balance(&world.diesel, None).await, (i64::MAX, 50));
            assert_eq!(world.published::<MovementRegistered>().await.len(), 1);
            assert_eq!(inbox_entries(&world).await, 1);
        }

        #[sqlx::test(migrations = false)]
        async fn an_input_purchase_with_a_purged_product_fails_every_time_and_enters_nothing(
            pool: PgPool,
        ) {
            let world = world(pool).await;
            PgProductRepository::new(world.pool.clone())
                .purge(&world.diesel, &action(world.diesel.id()), &[])
                .await
                .unwrap();
            let purchase = InputPurchaseRegistered {
                input_purchase_id: Uuid::now_v7(),
                input_receipt_id: None,
                company_id: world.company_id,
                occurred_at: Utc::now(),
                items: vec![
                    InputPurchaseItem {
                        product_id: world.soybean.id(),
                        quantity: 5,
                        cost: 0,
                    },
                    InputPurchaseItem {
                        product_id: world.diesel.id(),
                        quantity: 100,
                        cost: 50,
                    },
                ],
            };
            let envelope = EventEnvelope::new(&Caller::system(None), &purchase);
            let subscriber = world
                .subscribers
                .iter()
                .find(|subscriber| {
                    subscriber.event_type()
                        == <InputPurchaseRegistered as shared_kernel::events::Event>::TYPE
                })
                .unwrap();

            for _ in 0..2 {
                assert!(subscriber.handle(&envelope).await.is_err());
            }

            assert_eq!(world.movements().await.total, 0);
            assert_eq!(world.balance(&world.soybean, None).await, (0, 0));
            assert!(world.published::<MovementRegistered>().await.is_empty());
            assert_eq!(inbox_entries(&world).await, 0);
        }

        #[sqlx::test(migrations = false)]
        async fn a_field_application_leaves_the_own_stock_counts_in_its_harvest_and_comes_back_on_its_reversal(
            pool: PgPool,
        ) {
            use shared_kernel::events::{
                FieldApplicationItem, FieldApplicationReversalRequested,
                FieldApplicationStockPosted, FieldApplicationStockRequested,
                FieldApplicationStockReversed,
            };

            use crate::application::repositories::traits::harvest_repository::HarvestRepository;
            use crate::application::usecases::fixtures::soybean_harvest;
            use crate::enterprise::value_objects::movement::origin::MovementOrigin;
            use crate::infra::database::harvest_repository::PgHarvestRepository;

            let world = world(pool).await;
            let harvest = soybean_harvest(world.company_id);
            PgHarvestRepository::new(world.pool.clone())
                .register(&harvest, &action(harvest.id()))
                .await
                .unwrap();
            world
                .deliver(&InputPurchaseRegistered {
                    input_purchase_id: Uuid::now_v7(),
                    input_receipt_id: None,
                    company_id: world.company_id,
                    occurred_at: Utc::now(),
                    items: vec![InputPurchaseItem {
                        product_id: world.diesel.id(),
                        quantity: 30_000,
                        cost: 150_000,
                    }],
                })
                .await;
            let application_id = Uuid::now_v7();

            world
                .deliver(&FieldApplicationStockRequested {
                    application_id,
                    company_id: world.company_id,
                    harvest_id: harvest.id(),
                    occurred_at: Utc::now(),
                    items: vec![FieldApplicationItem {
                        product_id: world.diesel.id(),
                        quantity: 10_000,
                    }],
                })
                .await;

            let posted = world.published::<FieldApplicationStockPosted>().await;
            assert_eq!(posted.len(), 1);
            assert_eq!(posted[0].items[0].cost, 50_000);
            assert_eq!(world.balance(&world.diesel, None).await, (20_000, 100_000));
            let repository = PgMovementRepository::with_open_months(world.pool.clone());
            let exits = repository
                .find_by_origin(
                    world.company_id,
                    MovementOrigin::FieldApplication(application_id),
                )
                .await
                .unwrap();
            assert_eq!(exits.len(), 1);
            assert_eq!(exits[0].used_in_harvest_id(), Some(harvest.id()));
            let used = repository
                .used_in(world.company_id, harvest.id())
                .await
                .unwrap();
            assert_eq!((used[0].quantity, used[0].cost), (10_000, 50_000));

            world
                .deliver(&FieldApplicationReversalRequested {
                    application_id,
                    company_id: world.company_id,
                })
                .await;

            assert_eq!(
                world
                    .published::<FieldApplicationStockReversed>()
                    .await
                    .len(),
                1
            );
            assert_eq!(world.balance(&world.diesel, None).await, (30_000, 150_000));
            assert!(
                repository
                    .used_in(world.company_id, harvest.id())
                    .await
                    .unwrap()
                    .is_empty()
            );
        }

        #[sqlx::test(migrations = false)]
        async fn two_field_applications_at_once_for_the_same_stock_post_one_and_reject_the_other_whole(
            pool: PgPool,
        ) {
            use shared_kernel::events::{
                FieldApplicationItem, FieldApplicationStockPosted, FieldApplicationStockRejected,
                FieldApplicationStockRequested,
            };

            use crate::application::repositories::traits::harvest_repository::HarvestRepository;
            use crate::application::usecases::fixtures::{soybean_harvest, urea};
            use crate::infra::database::harvest_repository::PgHarvestRepository;

            let world = world(pool).await;
            let urea = urea(world.company_id);
            PgProductRepository::new(world.pool.clone())
                .register(&urea, &action(urea.id()))
                .await
                .unwrap();
            let harvest = soybean_harvest(world.company_id);
            PgHarvestRepository::new(world.pool.clone())
                .register(&harvest, &action(harvest.id()))
                .await
                .unwrap();
            world
                .deliver(&InputPurchaseRegistered {
                    input_purchase_id: Uuid::now_v7(),
                    input_receipt_id: None,
                    company_id: world.company_id,
                    occurred_at: Utc::now(),
                    items: vec![
                        InputPurchaseItem {
                            product_id: world.diesel.id(),
                            quantity: 30_000,
                            cost: 150_000,
                        },
                        InputPurchaseItem {
                            product_id: urea.id(),
                            quantity: 5_000,
                            cost: 40_000,
                        },
                    ],
                })
                .await;
            let request = |items: Vec<FieldApplicationItem>| {
                EventEnvelope::new(
                    &Caller::system(None),
                    &FieldApplicationStockRequested {
                        application_id: Uuid::now_v7(),
                        company_id: world.company_id,
                        harvest_id: harvest.id(),
                        occurred_at: Utc::now(),
                        items,
                    },
                )
            };
            let diesel_only = request(vec![FieldApplicationItem {
                product_id: world.diesel.id(),
                quantity: 20_000,
            }]);
            let urea_and_diesel = request(vec![
                FieldApplicationItem {
                    product_id: urea.id(),
                    quantity: 1_000,
                },
                FieldApplicationItem {
                    product_id: world.diesel.id(),
                    quantity: 20_000,
                },
            ]);

            tokio::join!(
                world.deliver_envelope(&diesel_only),
                world.deliver_envelope(&urea_and_diesel),
            );

            let posted = world.published::<FieldApplicationStockPosted>().await;
            let rejected = world.published::<FieldApplicationStockRejected>().await;
            assert_eq!((posted.len(), rejected.len()), (1, 1));
            assert_eq!(rejected[0].code, "insufficient_stock");
            assert_eq!(rejected[0].product_id, Some(world.diesel.id()));
            assert_eq!(world.balance(&world.diesel, None).await, (10_000, 50_000));
            let urea_left = world.balance(&urea, None).await;
            if posted[0].items.len() == 2 {
                assert_eq!(urea_left, (4_000, 32_000));
            } else {
                assert_eq!(urea_left, (5_000, 40_000));
            }
            assert!(posted[0].items.iter().any(|item| item.cost == 100_000));
        }
    }
}
