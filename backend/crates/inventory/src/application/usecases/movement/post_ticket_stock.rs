use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{
    EventEnvelope, InboxEntry, TicketNegativeBalance, TicketStockPosted, TicketStockRejected,
};
use shared_kernel::value_objects::{MovementKind, TicketStockKind};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    HARVEST_NOT_FOUND, INSUFFICIENT_STOCK, INVALID, OWNER_NOT_FOUND, Outcome, PRODUCT_NOT_FOUND,
    PRODUCT_UNIT_NOT_KILOGRAM, brasilia_date, movement_action, movement_registered, not_after_now,
    unavailable_code,
};
use crate::application::ports::harvest_closing_directory::{
    CoverSurplusTicket, HarvestClosingDirectory,
};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{
    MovementRecords, MovementRepository, NegativeBalance, Registration,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::repositories::traits::stock_balance_repository::StockBalanceRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::entities::product::Product;
use crate::enterprise::stock_policy;
use crate::enterprise::value_objects::movement::closing_cover::NettedSurplus;
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;
use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;

pub struct PostTicketStockRequest {
    pub ticket_id: Uuid,
    pub kind: TicketStockKind,
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub counterparty_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub quantity_grams: i64,
    pub occurred_at: DateTime<Utc>,
    pub inbox: InboxEntry,
}

pub struct PostTicketStockResponse {
    pub data: Outcome,
}

pub struct PostTicketStockUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    stock_balance_repository: Arc<dyn StockBalanceRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    harvest_closings: Arc<dyn HarvestClosingDirectory>,
}

enum Harvest {
    Chosen(Option<Uuid>),
    NotFound,
    InsufficientStock,
}

impl PostTicketStockUseCase {
    pub fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        stock_balance_repository: Arc<dyn StockBalanceRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        harvest_closings: Arc<dyn HarvestClosingDirectory>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
            harvest_repository,
            stock_balance_repository,
            partner_directory,
            harvest_closings,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PostTicketStockRequest,
    ) -> Result<PostTicketStockResponse, UseCaseError> {
        require_system(actor)?;
        let company_id = actor.company_id();
        if request.quantity_grams <= 0 {
            return self.reject(actor, &request, INVALID).await;
        }

        let Some(product) = self
            .product_repository
            .find_by_id(company_id, request.product_id)
            .await?
        else {
            return self.reject(actor, &request, PRODUCT_NOT_FOUND).await;
        };
        if product.unit() != MeasurementUnit::Kilogram {
            return self
                .reject(actor, &request, PRODUCT_UNIT_NOT_KILOGRAM)
                .await;
        }
        if let Some(owner_id) = request.owner_id
            && !self.partner_directory.exists(company_id, owner_id).await?
        {
            return self.reject(actor, &request, OWNER_NOT_FOUND).await;
        }
        let occurred_at = not_after_now(request.occurred_at);
        let cover = self.cover_surplus(company_id, &product, &request).await?;
        let harvest_id = match self
            .harvest(actor, &product, &request, occurred_at, cover)
            .await?
        {
            Harvest::Chosen(harvest_id) => harvest_id,
            Harvest::NotFound => return self.reject(actor, &request, HARVEST_NOT_FOUND).await,
            Harvest::InsufficientStock => {
                return self.reject(actor, &request, INSUFFICIENT_STOCK).await;
            }
        };

        let (kind, sign, counterparty_id) = match request.kind {
            TicketStockKind::Entry => (MovementKind::Entry, 1, None),
            TicketStockKind::Exit => (MovementKind::Exit, -1, request.counterparty_id),
        };
        let cost = if product.is_grain() || sign > 0 {
            LineCost::Known(0)
        } else {
            LineCost::Average
        };
        let Some(quantity) = request.quantity_grams.checked_mul(sign) else {
            return self.reject(actor, &request, INVALID).await;
        };
        let Ok(movement) = Movement::new(MovementDraft {
            company_id,
            kind,
            origin: MovementOrigin::Ticket(request.ticket_id),
            transfer_purpose: None,
            reason: None,
            counterparty_id,
            used_in_harvest_id: None,
            occurred_at,
            lines: vec![MovementLine::new(
                company_id,
                product.id(),
                request.owner_id,
                harvest_id,
                quantity,
                cost,
            )],
        }) else {
            return self.reject(actor, &request, INVALID).await;
        };
        let movement = movement.netting_surplus(
            cover
                .filter(|cover| harvest_id == Some(cover.harvest_id))
                .map(|cover| NettedSurplus::new(cover.closing_id)),
        );

        let category = product.category().category();
        let records = |saved: &[Movement], negatives: &[NegativeBalance]| MovementRecords {
            actions: saved
                .iter()
                .map(|movement| movement_action(actor, "post_ticket_stock", movement, negatives))
                .collect(),
            events: saved
                .iter()
                .flat_map(|movement| {
                    [
                        movement_registered(actor, movement, category, None),
                        EventEnvelope::new(
                            actor,
                            &TicketStockPosted {
                                residue: None,
                                residue_skipped: None,
                                ticket_id: request.ticket_id,
                                company_id,
                                movement_id: movement.id(),
                                negative_balance: NegativeBalance::of(negatives, movement.id())
                                    .first()
                                    .filter(|_| request.owner_id.is_some())
                                    .map(|negative| TicketNegativeBalance {
                                        harvest_id: negative.harvest_id,
                                        quantity: negative.quantity,
                                    }),
                                harvest_id,
                            },
                        ),
                    ]
                })
                .collect(),
        };
        match self
            .movement_repository
            .register(
                std::slice::from_ref(&movement),
                Some(&request.inbox),
                &records,
            )
            .await?
        {
            Registration::Registered(saved, _) => Ok(PostTicketStockResponse {
                data: Outcome::Registered(saved),
            }),
            Registration::Unavailable(entity) => {
                self.reject(actor, &request, unavailable_code(entity)).await
            }
            Registration::InsufficientStock(_)
            | Registration::NegativeUnconfirmed(_)
            | Registration::CoverRefused(..) => {
                self.reject(actor, &request, INSUFFICIENT_STOCK).await
            }
            Registration::Overflow(..) => self.reject(actor, &request, INVALID).await,
            Registration::AlreadyProcessed => Ok(PostTicketStockResponse {
                data: Outcome::Duplicate,
            }),
        }
    }

    /// ADR 0052 A5, steps 1 and 2: the "Cobrir com entrada" closing that stored
    /// this outbound load of the company's own grain, when the load still fits
    /// the quantity it stored and names its harvest or none.
    async fn cover_surplus(
        &self,
        company_id: Uuid,
        product: &Product,
        request: &PostTicketStockRequest,
    ) -> Result<Option<CoverSurplusTicket>, UseCaseError> {
        if request.kind != TicketStockKind::Exit
            || request.owner_id.is_some()
            || !product.is_grain()
        {
            return Ok(None);
        }
        Ok(self
            .harvest_closings
            .cover_surplus_ticket(company_id, request.ticket_id)
            .await?
            .filter(|cover| {
                cover.product_id == product.id()
                    && request.quantity_grams <= cover.quantity
                    && request
                        .harvest_id
                        .is_none_or(|harvest_id| harvest_id == cover.harvest_id)
            }))
    }

    async fn harvest(
        &self,
        actor: &Actor,
        product: &Product,
        request: &PostTicketStockRequest,
        occurred_at: DateTime<Utc>,
        cover: Option<CoverSurplusTicket>,
    ) -> Result<Harvest, UseCaseError> {
        let Some(crop) = product.category().grain_crop() else {
            return Ok(Harvest::Chosen(None));
        };
        let company_id = actor.company_id();
        if let Some(harvest_id) = request.harvest_id {
            let found = self
                .harvest_repository
                .find_by_id(company_id, harvest_id)
                .await?
                .filter(|harvest| harvest.crop() == crop);
            return Ok(match found {
                Some(harvest) => Harvest::Chosen(Some(harvest.id())),
                None => Harvest::NotFound,
            });
        }

        let date = brasilia_date(occurred_at);
        let harvests = self.harvest_repository.of_crop(company_id, crop).await?;
        if request.kind == TicketStockKind::Entry {
            return Ok(Harvest::Chosen(
                harvests
                    .iter()
                    .find(|harvest| harvest.contains(date))
                    .map(|harvest| harvest.id()),
            ));
        }
        if let Some(cover) = cover
            && harvests
                .iter()
                .any(|harvest| harvest.id() == cover.harvest_id)
        {
            return Ok(Harvest::Chosen(Some(cover.harvest_id)));
        }

        let balances = self
            .stock_balance_repository
            .quantities_by_harvest(company_id, product.id(), request.owner_id)
            .await?;
        let has_enough = |harvest_id: Option<Uuid>| {
            balances.get(&harvest_id).copied().unwrap_or_default() >= request.quantity_grams
        };
        let mut started: Vec<_> = harvests
            .iter()
            .filter(|harvest| harvest.starts_on() <= date)
            .collect();
        started.sort_by_key(|harvest| std::cmp::Reverse((harvest.starts_on(), harvest.id())));
        if let Some(harvest) = started
            .iter()
            .find(|harvest| has_enough(Some(harvest.id())))
        {
            return Ok(Harvest::Chosen(Some(harvest.id())));
        }
        if has_enough(None) {
            return Ok(Harvest::Chosen(None));
        }
        if !stock_policy::balance_may_go_negative(request.owner_id) {
            return Ok(Harvest::InsufficientStock);
        }
        let has_some =
            |harvest_id: Option<Uuid>| balances.get(&harvest_id).copied().unwrap_or_default() > 0;
        if let Some(harvest) = started.iter().find(|harvest| has_some(Some(harvest.id()))) {
            return Ok(Harvest::Chosen(Some(harvest.id())));
        }
        if has_some(None) {
            return Ok(Harvest::Chosen(None));
        }
        Ok(Harvest::Chosen(started.first().map(|harvest| harvest.id())))
    }

    async fn reject(
        &self,
        actor: &Actor,
        request: &PostTicketStockRequest,
        code: &'static str,
    ) -> Result<PostTicketStockResponse, UseCaseError> {
        let event = EventEnvelope::new(
            actor,
            &TicketStockRejected {
                ticket_id: request.ticket_id,
                company_id: actor.company_id(),
                code: code.to_string(),
            },
        );
        let answered = self
            .movement_repository
            .answer(&request.inbox, &[event])
            .await?;
        Ok(PostTicketStockResponse {
            data: if answered {
                Outcome::Rejected(code)
            } else {
                Outcome::Duplicate
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, TimeZone};
    use shared_kernel::events::MovementRegistered;

    use super::*;
    use crate::application::ports::fakes::harvest_closing_directory::FakeHarvestClosingDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::harvest_closing_directory::CoverSurplusTicket;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{
        decode, diesel, harvest, inbox, member, soybean, system, urea,
    };
    use crate::enterprise::entities::harvest::Harvest as HarvestEntity;
    use crate::enterprise::value_objects::crop::Crop;

    struct Scale {
        company_id: Uuid,
        soybean: Product,
        urea: Product,
        diesel: Product,
        old: HarvestEntity,
        current: HarvestEntity,
        corn: HarvestEntity,
        joao: Uuid,
        movements: Arc<FakeMovementRepository>,
        usecase: PostTicketStockUseCase,
    }

    fn scale(balances: &[(Option<&str>, i64)]) -> Scale {
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let urea = urea(company_id);
        let diesel = diesel(company_id);
        let old = harvest(
            company_id,
            "Soja 2024/25",
            Crop::Soybean,
            "2024-09-01",
            "2025-04-30",
        );
        let current = harvest(
            company_id,
            "Soja 2025/26",
            Crop::Soybean,
            "2025-09-01",
            "2026-04-30",
        );
        let corn = harvest(
            company_id,
            "Milho 2026",
            Crop::Corn,
            "2026-01-01",
            "2026-07-31",
        );
        let joao = Uuid::now_v7();
        let mut movements = FakeMovementRepository::default();
        for (name, quantity) in balances {
            let harvest_id = match name {
                Some("old") => Some(old.id()),
                Some("current") => Some(current.id()),
                _ => None,
            };
            movements = movements.with_balance(
                (company_id, soybean.id(), Some(joao), harvest_id),
                *quantity,
                0,
            );
        }
        let movements =
            Arc::new(movements.with_products(&[soybean.clone(), urea.clone(), diesel.clone()]));
        let usecase = PostTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![
                soybean.clone(),
                urea.clone(),
                diesel.clone(),
            ])),
            Arc::new(FakeHarvestRepository::with(vec![
                old.clone(),
                current.clone(),
                corn.clone(),
            ])),
            movements.clone(),
            Arc::new(FakePartnerDirectory::default().with(company_id, joao, "João")),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );
        Scale {
            company_id,
            soybean,
            urea,
            diesel,
            old,
            current,
            corn,
            joao,
            movements,
            usecase,
        }
    }

    fn at(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text)
            .unwrap()
            .with_timezone(&Utc)
    }

    fn request(
        scale: &Scale,
        kind: TicketStockKind,
        quantity: i64,
        occurred_at: DateTime<Utc>,
    ) -> PostTicketStockRequest {
        PostTicketStockRequest {
            ticket_id: Uuid::now_v7(),
            kind,
            product_id: scale.soybean.id(),
            owner_id: Some(scale.joao),
            counterparty_id: None,
            harvest_id: None,
            quantity_grams: quantity,
            occurred_at,
            inbox: inbox("inventory.TicketStockRequested"),
        }
    }

    async fn post(scale: &Scale, request: PostTicketStockRequest) -> Outcome {
        scale
            .usecase
            .handle(&system(scale.company_id), request)
            .await
            .unwrap()
            .data
    }

    fn harvest_of(outcome: &Outcome) -> Option<Uuid> {
        match outcome {
            Outcome::Registered(movements) => movements[0].lines()[0].harvest_id(),
            other => panic!("expected a movement, got {other:?}"),
        }
    }

    fn rejected_code(scale: &Scale) -> String {
        let event: TicketStockRejected = decode(scale.movements.events().last().unwrap());
        event.code
    }

    #[tokio::test]
    async fn an_inbound_ticket_goes_to_the_harvest_whose_period_contains_its_brasilia_date() {
        let scale = scale(&[]);
        let request = request(
            &scale,
            TicketStockKind::Entry,
            32_450_000,
            at("2025-05-01T02:00:00Z"),
        );
        let ticket_id = request.ticket_id;

        let outcome = post(&scale, request).await;

        assert_eq!(harvest_of(&outcome), Some(scale.old.id()));
        let Outcome::Registered(movements) = &outcome else {
            unreachable!()
        };
        let movement = &movements[0];
        assert_eq!(movement.origin(), MovementOrigin::Ticket(ticket_id));
        assert_eq!(movement.lines()[0].quantity(), 32_450_000);
        let events = scale.movements.events();
        let registered: MovementRegistered = decode(&events[0]);
        assert_eq!(registered.source_ticket_id, Some(ticket_id));
        let posted: TicketStockPosted = decode(&events[1]);
        assert_eq!(posted.movement_id, movement.id());
        assert_eq!(posted.ticket_id, ticket_id);
        assert_eq!(
            scale.movements.actions()[0].action,
            "inventory.movement.post_ticket_stock"
        );
    }

    #[tokio::test]
    async fn the_ticket_audit_record_has_the_reason_as_personal_data_and_the_owner_and_buyer_as_subjects()
     {
        let scale = scale(&[(Some("current"), 5_000)]);
        let buyer = Uuid::now_v7();

        post(
            &scale,
            PostTicketStockRequest {
                counterparty_id: Some(buyer),
                ..request(
                    &scale,
                    TicketStockKind::Exit,
                    2_000,
                    at("2026-01-10T12:00:00Z"),
                )
            },
        )
        .await;

        let action = &scale.movements.actions()[0];
        assert_eq!(action.personal_fields, ["/reason"]);
        assert!(action.after.as_ref().unwrap().pointer("/reason").is_some());
        let mut expected = vec![scale.joao, buyer];
        expected.sort();
        assert_eq!(action.subject_ids, expected);
    }

    #[tokio::test]
    async fn an_inbound_ticket_outside_every_harvest_goes_in_without_one() {
        let scale = scale(&[]);

        let outcome = post(
            &scale,
            request(
                &scale,
                TicketStockKind::Entry,
                1_000,
                at("2025-06-15T12:00:00Z"),
            ),
        )
        .await;

        assert_eq!(harvest_of(&outcome), None);
    }

    #[tokio::test]
    async fn an_outbound_ticket_comes_out_of_the_latest_started_harvest_with_enough() {
        let scale = scale(&[
            (Some("old"), 5_000),
            (Some("current"), 2_000),
            (None, 9_000),
        ]);

        let latest = post(
            &scale,
            request(
                &scale,
                TicketStockKind::Exit,
                2_000,
                at("2026-03-01T12:00:00Z"),
            ),
        )
        .await;
        let earlier = post(
            &scale,
            request(
                &scale,
                TicketStockKind::Exit,
                3_000,
                at("2026-03-01T12:00:00Z"),
            ),
        )
        .await;
        let without = post(
            &scale,
            request(
                &scale,
                TicketStockKind::Exit,
                8_000,
                at("2026-03-01T12:00:00Z"),
            ),
        )
        .await;

        assert_eq!(harvest_of(&latest), Some(scale.current.id()));
        assert_eq!(harvest_of(&earlier), Some(scale.old.id()));
        assert_eq!(harvest_of(&without), None);
    }

    #[tokio::test]
    async fn an_outbound_ticket_ignores_harvests_that_start_after_its_date() {
        let scale = scale(&[(Some("current"), 5_000), (Some("old"), 5_000)]);

        let outcome = post(
            &scale,
            request(
                &scale,
                TicketStockKind::Exit,
                1_000,
                at("2025-08-01T12:00:00Z"),
            ),
        )
        .await;

        assert_eq!(harvest_of(&outcome), Some(scale.old.id()));
    }

    fn exit(scale: &Scale, quantity: i64) -> PostTicketStockRequest {
        request(
            scale,
            TicketStockKind::Exit,
            quantity,
            at("2026-03-01T12:00:00Z"),
        )
    }

    fn posted(scale: &Scale) -> TicketStockPosted {
        decode(scale.movements.events().last().unwrap())
    }

    #[tokio::test]
    async fn the_posted_event_names_the_harvest_the_ticket_landed_on() {
        let scale = scale(&[(Some("old"), 500), (None, 500)]);

        let outcome = post(&scale, exit(&scale, 1_000)).await;

        assert_eq!(posted(&scale).harvest_id, harvest_of(&outcome));
        assert_eq!(posted(&scale).harvest_id, Some(scale.old.id()));
    }

    #[tokio::test]
    async fn a_producers_exit_without_enough_anywhere_goes_negative_on_the_latest_harvest_he_has() {
        let scale = scale(&[(Some("old"), 500), (None, 500)]);

        let outcome = post(&scale, exit(&scale, 1_000)).await;

        assert_eq!(harvest_of(&outcome), Some(scale.old.id()));
        assert_eq!(
            scale.movements.balance((
                scale.company_id,
                scale.soybean.id(),
                Some(scale.joao),
                Some(scale.old.id())
            )),
            (-500, 0)
        );
        assert_eq!(
            posted(&scale).negative_balance,
            Some(TicketNegativeBalance {
                harvest_id: Some(scale.old.id()),
                quantity: -500,
            })
        );
        let after = scale.movements.actions()[0].after.clone().unwrap();
        assert_eq!(after["negative_balances"][0]["quantity"], -500);
    }

    #[tokio::test]
    async fn a_producers_exit_falls_back_to_sem_safra_he_has_then_the_latest_started_harvest() {
        let empty = scale(&[]);
        let scale = scale(&[(None, 200)]);
        let without = post(&scale, exit(&scale, 1_000)).await;

        let latest = post(&empty, exit(&empty, 1_000)).await;

        assert_eq!(harvest_of(&without), None);
        assert_eq!(harvest_of(&latest), Some(empty.current.id()));
        assert_eq!(
            posted(&empty).negative_balance,
            Some(TicketNegativeBalance {
                harvest_id: Some(empty.current.id()),
                quantity: -1_000,
            })
        );
    }

    #[tokio::test]
    async fn a_producers_exit_before_every_harvest_goes_negative_without_harvest() {
        let scale = scale(&[]);

        let outcome = post(
            &scale,
            request(
                &scale,
                TicketStockKind::Exit,
                1_000,
                at("2024-01-10T12:00:00Z"),
            ),
        )
        .await;

        assert_eq!(harvest_of(&outcome), None);
        assert_eq!(posted(&scale).negative_balance.unwrap().quantity, -1_000);
    }

    #[tokio::test]
    async fn an_exit_with_enough_carries_no_negative_balance() {
        let scale = scale(&[(Some("current"), 1_000)]);

        post(&scale, exit(&scale, 1_000)).await;

        assert_eq!(posted(&scale).negative_balance, None);
        let after = scale.movements.actions()[0].after.clone().unwrap();
        assert_eq!(after["negative_balances"], serde_json::json!([]));
    }

    #[tokio::test]
    async fn an_own_stock_exit_without_enough_anywhere_is_rejected_with_insufficient_stock() {
        let scale = scale(&[]);

        let outcome = post(
            &scale,
            PostTicketStockRequest {
                owner_id: None,
                ..exit(&scale, 1_000)
            },
        )
        .await;

        assert_eq!(outcome, Outcome::Rejected("insufficient_stock"));
        assert_eq!(rejected_code(&scale), "insufficient_stock");
        assert!(scale.movements.stored().is_empty());
        assert!(scale.movements.actions().is_empty());
    }

    #[tokio::test]
    async fn a_producers_exit_of_a_product_outside_grain_beyond_the_balance_goes_negative() {
        let scale = scale(&[]);

        let outcome = post(
            &scale,
            PostTicketStockRequest {
                product_id: scale.urea.id(),
                ..exit(&scale, 1_000)
            },
        )
        .await;

        assert!(matches!(outcome, Outcome::Registered(_)), "{outcome:?}");
        let negative = posted(&scale).negative_balance.unwrap();
        assert_eq!((negative.harvest_id, negative.quantity), (None, -1_000));
    }

    #[tokio::test]
    async fn the_harvest_a_user_chose_wins_and_an_exit_carries_the_buyer() {
        let scale = scale(&[(Some("old"), 5_000)]);
        let buyer = Uuid::now_v7();

        let outcome = post(
            &scale,
            PostTicketStockRequest {
                harvest_id: Some(scale.old.id()),
                counterparty_id: Some(buyer),
                ..request(
                    &scale,
                    TicketStockKind::Exit,
                    1_000,
                    at("2026-03-01T12:00:00Z"),
                )
            },
        )
        .await;

        assert_eq!(harvest_of(&outcome), Some(scale.old.id()));
        let Outcome::Registered(movements) = outcome else {
            unreachable!()
        };
        assert_eq!(movements[0].counterparty_id(), Some(buyer));
    }

    #[tokio::test]
    async fn a_chosen_exit_without_enough_stock_goes_negative_there() {
        let scale = scale(&[(Some("current"), 5_000), (Some("old"), 500)]);

        let outcome = post(
            &scale,
            PostTicketStockRequest {
                harvest_id: Some(scale.old.id()),
                ..exit(&scale, 1_000)
            },
        )
        .await;

        assert_eq!(harvest_of(&outcome), Some(scale.old.id()));
        assert_eq!(
            posted(&scale).negative_balance,
            Some(TicketNegativeBalance {
                harvest_id: Some(scale.old.id()),
                quantity: -500,
            })
        );
    }

    #[tokio::test]
    async fn a_chosen_own_stock_exit_without_enough_stock_is_rejected() {
        let scale = scale(&[]);

        let outcome = post(
            &scale,
            PostTicketStockRequest {
                owner_id: None,
                harvest_id: Some(scale.old.id()),
                ..exit(&scale, 1_000)
            },
        )
        .await;

        assert_eq!(outcome, Outcome::Rejected("insufficient_stock"));
    }

    #[tokio::test]
    async fn checks_the_product_its_unit_the_owner_and_the_harvest_in_this_order() {
        let scale = scale(&[]);
        let base = || {
            request(
                &scale,
                TicketStockKind::Entry,
                1_000,
                at("2026-03-01T12:00:00Z"),
            )
        };
        let cases = [
            (
                PostTicketStockRequest {
                    product_id: Uuid::now_v7(),
                    owner_id: Some(Uuid::now_v7()),
                    ..base()
                },
                "product_not_found",
            ),
            (
                PostTicketStockRequest {
                    product_id: scale.diesel.id(),
                    owner_id: Some(Uuid::now_v7()),
                    ..base()
                },
                "product_unit_not_kilogram",
            ),
            (
                PostTicketStockRequest {
                    owner_id: Some(Uuid::now_v7()),
                    harvest_id: Some(Uuid::now_v7()),
                    ..base()
                },
                "owner_not_found",
            ),
            (
                PostTicketStockRequest {
                    harvest_id: Some(scale.corn.id()),
                    ..base()
                },
                "harvest_not_found",
            ),
            (
                PostTicketStockRequest {
                    harvest_id: Some(Uuid::now_v7()),
                    ..base()
                },
                "harvest_not_found",
            ),
        ];

        for (request, code) in cases {
            assert_eq!(post(&scale, request).await, Outcome::Rejected(code));
            assert_eq!(rejected_code(&scale), code);
        }
        assert!(scale.movements.stored().is_empty());
    }

    #[tokio::test]
    async fn a_product_that_is_not_grain_is_kept_without_harvest() {
        let scale = scale(&[]);

        let outcome = post(
            &scale,
            PostTicketStockRequest {
                product_id: scale.urea.id(),
                owner_id: None,
                harvest_id: Some(scale.current.id()),
                ..request(
                    &scale,
                    TicketStockKind::Entry,
                    1_000,
                    at("2026-03-01T12:00:00Z"),
                )
            },
        )
        .await;

        assert_eq!(harvest_of(&outcome), None);
    }

    #[tokio::test]
    async fn a_future_time_is_recorded_as_now() {
        let scale = scale(&[]);

        let outcome = post(
            &scale,
            request(
                &scale,
                TicketStockKind::Entry,
                1_000,
                Utc::now() + Duration::hours(2),
            ),
        )
        .await;

        let Outcome::Registered(movements) = outcome else {
            panic!("expected a movement")
        };
        assert!(movements[0].occurred_at() <= Utc::now());
    }

    #[tokio::test]
    async fn the_same_event_twice_writes_once() {
        let scale = scale(&[]);
        let request = request(
            &scale,
            TicketStockKind::Entry,
            1_000,
            Utc.with_ymd_and_hms(2026, 3, 1, 12, 0, 0).unwrap(),
        );
        let again = PostTicketStockRequest {
            ..request_clone(&request)
        };

        post(&scale, request).await;
        assert_eq!(post(&scale, again).await, Outcome::Duplicate);
        assert_eq!(scale.movements.stored().len(), 1);
        assert_eq!(scale.movements.events().len(), 2);
    }

    #[tokio::test]
    async fn a_rejection_is_answered_only_once() {
        let scale = scale(&[]);
        let request = PostTicketStockRequest {
            product_id: Uuid::now_v7(),
            ..request(&scale, TicketStockKind::Entry, 1, Utc::now())
        };
        let again = request_clone(&request);

        post(&scale, request).await;

        assert_eq!(post(&scale, again).await, Outcome::Duplicate);
        assert_eq!(scale.movements.events().len(), 1);
    }

    fn request_clone(request: &PostTicketStockRequest) -> PostTicketStockRequest {
        PostTicketStockRequest {
            ticket_id: request.ticket_id,
            kind: request.kind,
            product_id: request.product_id,
            owner_id: request.owner_id,
            counterparty_id: request.counterparty_id,
            harvest_id: request.harvest_id,
            quantity_grams: request.quantity_grams,
            occurred_at: request.occurred_at,
            inbox: request.inbox,
        }
    }

    #[tokio::test]
    async fn only_the_system_posts_a_ticket() {
        let scale = scale(&[]);

        assert!(matches!(
            scale
                .usecase
                .handle(
                    &member(scale.company_id, &["movement:create"]),
                    request(&scale, TicketStockKind::Entry, 1_000, Utc::now())
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }

    #[tokio::test]
    async fn a_quantity_that_is_not_positive_is_rejected_as_invalid_and_recorded() {
        let scale = scale(&[]);

        for quantity in [0, -1, i64::MIN] {
            let request = request(&scale, TicketStockKind::Exit, quantity, Utc::now());
            let entry = request.inbox;

            assert_eq!(post(&scale, request).await, Outcome::Rejected("invalid"));
            assert_eq!(rejected_code(&scale), "invalid");
            assert!(scale.movements.recorded(&entry));
        }
        assert!(scale.movements.stored().is_empty());
        assert!(scale.movements.actions().is_empty());
    }

    #[tokio::test]
    async fn an_entry_that_would_overflow_the_balance_is_rejected_as_invalid_and_recorded() {
        let scale = scale(&[(None, i64::MAX)]);
        let request = request(
            &scale,
            TicketStockKind::Entry,
            1,
            at("2025-06-01T12:00:00Z"),
        );
        let entry = request.inbox;

        let outcome = post(&scale, request).await;

        assert_eq!(outcome, Outcome::Rejected("invalid"));
        assert_eq!(rejected_code(&scale), "invalid");
        assert!(scale.movements.recorded(&entry));
        assert!(scale.movements.stored().is_empty());
        assert_eq!(
            scale
                .movements
                .balance((scale.company_id, scale.soybean.id(), Some(scale.joao), None)),
            (i64::MAX, 0)
        );
    }

    #[tokio::test]
    async fn a_product_removed_while_the_ticket_is_posted_is_rejected() {
        let scale = scale(&[]);
        let mut removed = scale.soybean.clone();
        removed.remove();
        let movements = Arc::new(FakeMovementRepository::default().with_products(&[removed]));
        let usecase = PostTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![scale.soybean.clone()])),
            Arc::new(FakeHarvestRepository::default()),
            movements.clone(),
            Arc::new(FakePartnerDirectory::default().with(scale.company_id, scale.joao, "João")),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );

        let outcome = usecase
            .handle(
                &system(scale.company_id),
                request(&scale, TicketStockKind::Entry, 1_000, Utc::now()),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(outcome, Outcome::Rejected("product_not_found"));
        assert!(movements.stored().is_empty());
    }

    fn with_stale_references(
        scale: &Scale,
        removed_product: bool,
        removed_harvest: bool,
    ) -> (Arc<FakeMovementRepository>, PostTicketStockUseCase) {
        let mut product = scale.soybean.clone();
        let mut harvest = scale.current.clone();
        if removed_product {
            product.remove();
        }
        if removed_harvest {
            harvest.remove();
        }
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_products(&[product])
                .with_harvests(&[harvest]),
        );
        let usecase = PostTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![scale.soybean.clone()])),
            Arc::new(FakeHarvestRepository::with(vec![scale.current.clone()])),
            movements.clone(),
            Arc::new(FakePartnerDirectory::default().with(scale.company_id, scale.joao, "João")),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );
        (movements, usecase)
    }

    #[tokio::test]
    async fn a_product_removed_meanwhile_answers_the_rejection_and_records_the_event_once() {
        let scale = scale(&[]);
        let (movements, usecase) = with_stale_references(&scale, true, false);
        let request = request(&scale, TicketStockKind::Entry, 1_000, Utc::now());
        let (ticket_id, entry) = (request.ticket_id, request.inbox);
        let again = request_clone(&request);

        let outcome = usecase
            .handle(&system(scale.company_id), request)
            .await
            .unwrap()
            .data;
        let second = usecase
            .handle(&system(scale.company_id), again)
            .await
            .unwrap()
            .data;

        assert_eq!(outcome, Outcome::Rejected("product_not_found"));
        assert_eq!(second, Outcome::Duplicate);
        let events = movements.events();
        assert_eq!(events.len(), 1);
        let rejected: TicketStockRejected = decode(&events[0]);
        assert_eq!(rejected.code, "product_not_found");
        assert_eq!(rejected.ticket_id, ticket_id);
        assert_eq!(rejected.company_id, scale.company_id);
        assert!(movements.recorded(&entry));
        assert!(movements.stored().is_empty());
        assert!(movements.actions().is_empty());
    }

    #[tokio::test]
    async fn a_harvest_removed_meanwhile_answers_harvest_not_found_and_writes_nothing_else() {
        let scale = scale(&[]);
        let (movements, usecase) = with_stale_references(&scale, false, true);
        let request = PostTicketStockRequest {
            harvest_id: Some(scale.current.id()),
            ..request(&scale, TicketStockKind::Entry, 1_000, Utc::now())
        };
        let entry = request.inbox;

        let outcome = usecase
            .handle(&system(scale.company_id), request)
            .await
            .unwrap()
            .data;

        assert_eq!(outcome, Outcome::Rejected("harvest_not_found"));
        let rejected: TicketStockRejected = decode(movements.events().last().unwrap());
        assert_eq!(rejected.code, "harvest_not_found");
        assert!(movements.recorded(&entry));
        assert!(movements.stored().is_empty());
        assert_eq!(
            movements.balance((
                scale.company_id,
                scale.soybean.id(),
                Some(scale.joao),
                Some(scale.current.id())
            )),
            (0, 0)
        );
    }

    #[tokio::test]
    async fn a_product_or_harvest_purged_meanwhile_answers_its_code_and_writes_nothing_else() {
        let scale = scale(&[]);

        for (purged, code) in [
            (scale.soybean.id(), "product_not_found"),
            (scale.current.id(), "harvest_not_found"),
        ] {
            let movements = Arc::new(FakeMovementRepository::default().with_purged(&[purged]));
            let usecase = PostTicketStockUseCase::new(
                movements.clone(),
                Arc::new(FakeProductRepository::with(vec![scale.soybean.clone()])),
                Arc::new(FakeHarvestRepository::with(vec![scale.current.clone()])),
                movements.clone(),
                Arc::new(FakePartnerDirectory::default().with(
                    scale.company_id,
                    scale.joao,
                    "João",
                )),
                Arc::new(FakeHarvestClosingDirectory::default()),
            );
            let request = PostTicketStockRequest {
                harvest_id: Some(scale.current.id()),
                ..request(&scale, TicketStockKind::Entry, 1_000, Utc::now())
            };
            let (ticket_id, entry) = (request.ticket_id, request.inbox);

            let outcome = usecase
                .handle(&system(scale.company_id), request)
                .await
                .unwrap()
                .data;

            assert_eq!(outcome, Outcome::Rejected(code));
            let events = movements.events();
            assert_eq!(events.len(), 1);
            let rejected: TicketStockRejected = decode(&events[0]);
            assert_eq!(rejected.code, code);
            assert_eq!(rejected.ticket_id, ticket_id);
            assert!(movements.recorded(&entry));
            assert!(movements.stored().is_empty());
            assert!(movements.actions().is_empty());
        }
    }

    const NEGATIVE: i64 = 24_414_000;
    const LOAD: i64 = 3_000_000;

    struct Netting {
        company_id: Uuid,
        soybean: Product,
        old: HarvestEntity,
        current: HarvestEntity,
        tickets: [Uuid; 2],
        buyer: Uuid,
        movements: Arc<FakeMovementRepository>,
        usecase: PostTicketStockUseCase,
    }

    struct NettingSetup {
        adjusted: bool,
        stored_quantity: i64,
        posted_before: bool,
        other_product: bool,
        old_balance: Option<i64>,
        unknown_closing_harvest: bool,
    }

    impl Default for NettingSetup {
        fn default() -> Self {
            Self {
                adjusted: true,
                stored_quantity: LOAD,
                posted_before: false,
                other_product: false,
                old_balance: None,
                unknown_closing_harvest: false,
            }
        }
    }

    fn own_movement(
        company_id: Uuid,
        kind: MovementKind,
        origin: MovementOrigin,
        line: MovementLine,
    ) -> Movement {
        Movement::new(MovementDraft {
            company_id,
            kind,
            origin,
            transfer_purpose: None,
            reason: (kind == MovementKind::Adjustment)
                .then(|| "Sobra técnica do fechamento da safra Soja 2025/26".to_string()),
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![line],
        })
        .unwrap()
    }

    fn netting(setup: NettingSetup) -> Netting {
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let old = harvest(
            company_id,
            "Soja 2024/25",
            Crop::Soybean,
            "2024-09-01",
            "2025-04-30",
        );
        let current = harvest(
            company_id,
            "Soja 2025/26",
            Crop::Soybean,
            "2025-09-01",
            "2026-04-30",
        );
        let closing_id = Uuid::now_v7();
        let tickets = [Uuid::now_v7(), Uuid::now_v7()];
        let line = |quantity| {
            MovementLine::new(
                company_id,
                soybean.id(),
                None,
                Some(current.id()),
                quantity,
                LineCost::Known(0),
            )
        };
        let key = (company_id, soybean.id(), None, Some(current.id()));
        let mut movements = FakeMovementRepository::default()
            .with_products(std::slice::from_ref(&soybean))
            .with_harvests(&[old.clone(), current.clone()]);
        if setup.adjusted {
            movements = movements
                .with_balance(key, -NEGATIVE + 2 * LOAD, 0)
                .with_movement(own_movement(
                    company_id,
                    MovementKind::Adjustment,
                    MovementOrigin::HarvestClosing(closing_id),
                    line(2 * LOAD),
                ));
        } else {
            movements = movements.with_balance(key, -NEGATIVE, 0);
        }
        if setup.posted_before {
            movements = movements.with_movement(own_movement(
                company_id,
                MovementKind::Exit,
                MovementOrigin::Ticket(tickets[0]),
                line(-LOAD),
            ));
        }
        if let Some(quantity) = setup.old_balance {
            movements = movements.with_balance(
                (company_id, soybean.id(), None, Some(old.id())),
                quantity,
                0,
            );
        }
        let movements = Arc::new(movements);
        let closing_harvest = if setup.unknown_closing_harvest {
            Uuid::now_v7()
        } else {
            current.id()
        };
        let product_id = if setup.other_product {
            Uuid::now_v7()
        } else {
            soybean.id()
        };
        let closings = tickets.iter().fold(
            FakeHarvestClosingDirectory::default(),
            |closings, ticket_id| {
                closings.with_surplus_ticket(
                    company_id,
                    *ticket_id,
                    CoverSurplusTicket {
                        closing_id,
                        product_id,
                        harvest_id: closing_harvest,
                        quantity: setup.stored_quantity,
                    },
                )
            },
        );
        let usecase = PostTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![soybean.clone()])),
            Arc::new(FakeHarvestRepository::with(vec![
                old.clone(),
                current.clone(),
            ])),
            movements.clone(),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(closings),
        );
        Netting {
            company_id,
            soybean,
            old,
            current,
            tickets,
            buyer: Uuid::now_v7(),
            movements,
            usecase,
        }
    }

    fn repost(
        netting: &Netting,
        ticket_id: Uuid,
        harvest_id: Option<Uuid>,
    ) -> PostTicketStockRequest {
        PostTicketStockRequest {
            ticket_id,
            kind: TicketStockKind::Exit,
            product_id: netting.soybean.id(),
            owner_id: None,
            counterparty_id: Some(netting.buyer),
            harvest_id,
            quantity_grams: LOAD,
            occurred_at: at("2026-03-01T12:00:00Z"),
            inbox: inbox("inventory.TicketStockRequested"),
        }
    }

    async fn post_netted(netting: &Netting, request: PostTicketStockRequest) -> Outcome {
        netting
            .usecase
            .handle(&system(netting.company_id), request)
            .await
            .unwrap()
            .data
    }

    fn company_balance(netting: &Netting) -> i64 {
        netting
            .movements
            .balance((
                netting.company_id,
                netting.soybean.id(),
                None,
                Some(netting.current.id()),
            ))
            .0
    }

    #[tokio::test]
    async fn the_loads_of_a_cover_closing_are_reposted_as_sales_and_the_company_keeps_the_same_negative()
     {
        let netting = netting(NettingSetup::default());

        let named = post_netted(
            &netting,
            repost(&netting, netting.tickets[0], Some(netting.current.id())),
        )
        .await;
        let unnamed = post_netted(&netting, repost(&netting, netting.tickets[1], None)).await;

        for outcome in [named, unnamed] {
            let Outcome::Registered(movements) = outcome else {
                panic!("expected a sale, got {outcome:?}");
            };
            assert_eq!(movements[0].kind(), MovementKind::Exit);
            assert_eq!(movements[0].counterparty_id(), Some(netting.buyer));
            assert_eq!(
                movements[0].lines()[0].harvest_id(),
                Some(netting.current.id())
            );
        }
        assert_eq!(company_balance(&netting), -NEGATIVE);
    }

    #[tokio::test]
    async fn a_netted_repost_carries_no_negative_balance_in_its_answer() {
        let netting = netting(NettingSetup::default());
        post_netted(&netting, repost(&netting, netting.tickets[0], None)).await;
        post_netted(&netting, repost(&netting, netting.tickets[1], None)).await;

        let posted: TicketStockPosted = decode(netting.movements.events().last().unwrap());

        assert_eq!(posted.negative_balance, None);
        assert_eq!(company_balance(&netting), -NEGATIVE);
    }

    async fn assert_refused(netting: &Netting, request: PostTicketStockRequest) {
        let before = company_balance(netting);

        let outcome = post_netted(netting, request).await;

        assert_eq!(outcome, Outcome::Rejected("insufficient_stock"));
        assert_eq!(company_balance(netting), before);
    }

    #[tokio::test]
    async fn a_company_load_outside_every_cover_closing_stays_refused() {
        let netting = netting(NettingSetup::default());
        assert_refused(&netting, repost(&netting, Uuid::now_v7(), None)).await;
    }

    #[tokio::test]
    async fn a_load_the_closing_stored_for_another_product_stays_refused() {
        let netting = netting(NettingSetup {
            other_product: true,
            ..NettingSetup::default()
        });
        assert_refused(&netting, repost(&netting, netting.tickets[0], None)).await;
    }

    #[tokio::test]
    async fn a_load_heavier_than_the_closing_stored_stays_refused() {
        let netting = netting(NettingSetup {
            stored_quantity: LOAD - 1,
            ..NettingSetup::default()
        });
        assert_refused(
            &netting,
            repost(&netting, netting.tickets[0], Some(netting.current.id())),
        )
        .await;
    }

    #[tokio::test]
    async fn a_load_posted_before_never_nets_again() {
        let netting = netting(NettingSetup {
            posted_before: true,
            ..NettingSetup::default()
        });
        assert_refused(
            &netting,
            repost(&netting, netting.tickets[0], Some(netting.current.id())),
        )
        .await;
    }

    #[tokio::test]
    async fn a_load_of_a_closing_whose_adjustment_is_not_in_the_stock_stays_refused() {
        let netting = netting(NettingSetup {
            adjusted: false,
            ..NettingSetup::default()
        });

        assert_refused(
            &netting,
            repost(&netting, netting.tickets[0], Some(netting.current.id())),
        )
        .await;
    }

    #[tokio::test]
    async fn a_load_naming_another_harvest_stays_refused() {
        let netting = netting(NettingSetup::default());

        let outcome = post_netted(
            &netting,
            repost(&netting, netting.tickets[0], Some(netting.old.id())),
        )
        .await;

        assert_eq!(outcome, Outcome::Rejected("insufficient_stock"));
        assert_eq!(company_balance(&netting), -NEGATIVE + 2 * LOAD);
    }

    #[tokio::test]
    async fn a_load_as_heavy_as_the_closing_stored_is_netted_and_a_lighter_one_too() {
        let netting = netting(NettingSetup::default());
        let lighter = PostTicketStockRequest {
            quantity_grams: LOAD - 1,
            ..repost(&netting, netting.tickets[0], Some(netting.current.id()))
        };

        let outcome = post_netted(&netting, lighter).await;

        assert!(matches!(outcome, Outcome::Registered(_)), "{outcome:?}");
        assert_eq!(company_balance(&netting), -NEGATIVE + 2 * LOAD - (LOAD - 1));
    }

    #[tokio::test]
    async fn an_inbound_ticket_is_never_netted_by_a_cover_closing() {
        let netting = netting(NettingSetup::default());
        let entry = PostTicketStockRequest {
            kind: TicketStockKind::Entry,
            counterparty_id: None,
            ..repost(&netting, netting.tickets[0], Some(netting.current.id()))
        };

        let outcome = post_netted(&netting, entry).await;

        let Outcome::Registered(movements) = outcome else {
            panic!("expected an entry, got {outcome:?}");
        };
        assert_eq!(movements[0].kind(), MovementKind::Entry);
        assert_eq!(company_balance(&netting), -NEGATIVE + 2 * LOAD + LOAD);
    }

    #[tokio::test]
    async fn a_third_load_beyond_the_closings_tickets_is_refused_after_both_are_netted() {
        let netting = netting(NettingSetup::default());
        post_netted(&netting, repost(&netting, netting.tickets[0], None)).await;
        post_netted(&netting, repost(&netting, netting.tickets[1], None)).await;

        assert_refused(&netting, repost(&netting, Uuid::now_v7(), None)).await;
    }

    #[tokio::test]
    async fn a_netted_load_records_a_ticket_event_pair_and_a_sale_audit_record() {
        let netting = netting(NettingSetup::default());

        post_netted(&netting, repost(&netting, netting.tickets[0], None)).await;

        let events = netting.movements.events();
        assert_eq!(events.len(), 2);
        let registered: MovementRegistered = decode(&events[0]);
        assert_eq!(registered.kind, MovementKind::Exit);
        assert_eq!(registered.source_ticket_id, Some(netting.tickets[0]));
        assert_eq!(registered.counterparty_id, Some(netting.buyer));
        assert_eq!(registered.changes[0].delta, -LOAD);
        let posted: TicketStockPosted = decode(&events[1]);
        assert_eq!(posted.ticket_id, netting.tickets[0]);
        assert_eq!(posted.harvest_id, Some(netting.current.id()));
        let actions = netting.movements.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].subject_ids, [netting.buyer]);
    }

    #[tokio::test]
    async fn a_netted_repost_without_harvest_takes_the_closings_harvest_before_the_usual_pick() {
        let netting = netting(NettingSetup {
            old_balance: Some(10 * LOAD),
            ..NettingSetup::default()
        });

        let outcome = post_netted(&netting, repost(&netting, netting.tickets[0], None)).await;

        assert_eq!(harvest_of(&outcome), Some(netting.current.id()));
        assert_eq!(company_balance(&netting), -NEGATIVE + LOAD);
        assert_eq!(
            netting
                .movements
                .balance((
                    netting.company_id,
                    netting.soybean.id(),
                    None,
                    Some(netting.old.id())
                ))
                .0,
            10 * LOAD
        );
    }

    #[tokio::test]
    async fn a_closing_harvest_the_product_cannot_take_falls_back_to_the_usual_pick_and_never() {
        let netting = netting(NettingSetup {
            unknown_closing_harvest: true,
            ..NettingSetup::default()
        });

        assert_refused(&netting, repost(&netting, netting.tickets[0], None)).await;
    }

    #[tokio::test]
    async fn a_closing_harvest_the_product_cannot_take_falls_back_to_a_harvest_with_enough() {
        let netting = netting(NettingSetup {
            unknown_closing_harvest: true,
            old_balance: Some(10 * LOAD),
            ..NettingSetup::default()
        });

        let outcome = post_netted(&netting, repost(&netting, netting.tickets[0], None)).await;

        assert_eq!(harvest_of(&outcome), Some(netting.old.id()));
        assert_eq!(company_balance(&netting), -NEGATIVE + 2 * LOAD);
    }
}
