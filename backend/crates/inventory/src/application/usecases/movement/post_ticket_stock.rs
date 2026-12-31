use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{
    EventEnvelope, InboxEntry, ResidueSkipped, TicketNegativeBalance, TicketStockPosted,
    TicketStockRejected, TicketStockResidue,
};
use shared_kernel::value_objects::{MovementKind, TicketStockKind};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    APPLICATION_REQUIRED, HARVEST_NOT_FOUND, INSUFFICIENT_STOCK, INVALID, OWNER_NOT_FOUND, Outcome,
    PERIOD_CLOSED, PRODUCT_NOT_FOUND, PRODUCT_UNIT_NOT_KILOGRAM, brasilia_date, movement_action,
    movement_registered_with_coverage, not_after_now, unavailable_code, unexpected,
};
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{
    BatchLimits, Checked, MovementRecords, MovementRepository, NegativeBalance, Registration,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::repositories::traits::residue_setting_repository::ResidueSettingRepository;
use crate::application::repositories::traits::stock_balance_repository::StockBalanceRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::entities::product::Product;
use crate::enterprise::entities::residue_setting::ResidueSetting;
use crate::enterprise::outbound_harvest::{self, OutboundHarvest, Portion};
use crate::enterprise::stock_policy;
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
    pub without_harvest: bool,
    pub quantity_grams: i64,
    pub impurity_grams: Option<i64>,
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
    outbound_harvest: OutboundHarvest,
    company_directory: Arc<dyn CompanyDirectory>,
    residue_setting_repository: Arc<dyn ResidueSettingRepository>,
}

/// Tries of a split whose balances changed between the read and the write; past
/// them the event fails and the outbox delivers it again.
const SPLIT_TRIES: usize = 3;

enum Harvest {
    Chosen(Vec<Portion>),
    NotFound,
}

/// ADR 0046 D7.3: what an inbound ticket's impurity becomes. It never stops the grain.
enum Residue {
    Nothing,
    Entry(Product, i64),
    Skipped(ResidueSkipped),
}

impl PostTicketStockUseCase {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        stock_balance_repository: Arc<dyn StockBalanceRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        outbound_harvest: OutboundHarvest,
        company_directory: Arc<dyn CompanyDirectory>,
        residue_setting_repository: Arc<dyn ResidueSettingRepository>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
            harvest_repository,
            stock_balance_repository,
            partner_directory,
            outbound_harvest,
            company_directory,
            residue_setting_repository,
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
        if let Some(refusing) = stock_policy::application_required_in(
            request.kind,
            product.category().category(),
            request.owner_id,
            request.counterparty_id,
        ) && self.company_directory.kind(company_id).await? == Some(refusing)
        {
            let code = if self.month_is_closed(company_id, &product, &request).await? {
                PERIOD_CLOSED
            } else {
                APPLICATION_REQUIRED
            };
            return self.reject(actor, &request, code).await;
        }
        let occurred_at = not_after_now(request.occurred_at);
        let mut residue = self.residue(company_id, &product, &request).await?;
        for _ in 0..SPLIT_TRIES {
            let portions = match self.harvest(actor, &product, &request, occurred_at).await? {
                Harvest::Chosen(portions) => portions,
                Harvest::NotFound => return self.reject(actor, &request, HARVEST_NOT_FOUND).await,
            };
            let Some(movements) = movements(
                company_id,
                &product,
                &request,
                occurred_at,
                &portions,
                &residue,
            ) else {
                return self.reject(actor, &request, INVALID).await;
            };
            match self
                .register(actor, &product, &request, &movements, &residue)
                .await?
            {
                Registration::Registered(saved, _) => {
                    return Ok(PostTicketStockResponse {
                        data: Outcome::Registered(saved),
                    });
                }
                Registration::Unavailable("product") | Registration::Overflow(..)
                    if matches!(residue, Residue::Entry(..)) =>
                {
                    residue = Residue::Skipped(ResidueSkipped::ResidueProductUnavailable);
                }
                Registration::Unavailable(entity) => {
                    return self.reject(actor, &request, unavailable_code(entity)).await;
                }
                Registration::InsufficientStock(shortfall)
                    if movements[shortfall.index].within_balance() => {}
                Registration::InsufficientStock(_) | Registration::NegativeUnconfirmed(_) => {
                    return self.reject(actor, &request, INSUFFICIENT_STOCK).await;
                }
                Registration::Overflow(..) => return self.reject(actor, &request, INVALID).await,
                Registration::PeriodClosed(_) => {
                    return self.reject(actor, &request, PERIOD_CLOSED).await;
                }
                Registration::AlreadyProcessed => {
                    return Ok(PostTicketStockResponse {
                        data: Outcome::Duplicate,
                    });
                }
            }
        }
        Err(unexpected(
            "the balances kept changing while the ticket was split over the harvests",
        ))
    }

    async fn month_is_closed(
        &self,
        company_id: Uuid,
        product: &Product,
        request: &PostTicketStockRequest,
    ) -> Result<bool, UseCaseError> {
        let whole = [Portion {
            harvest_id: None,
            quantity: request.quantity_grams,
            covered: false,
        }];
        let occurred_at = not_after_now(request.occurred_at);
        let Some(movements) = movements(
            company_id,
            product,
            request,
            occurred_at,
            &whole,
            &Residue::Nothing,
        ) else {
            return Ok(false);
        };
        let nothing = |_: &[Movement], _: &[NegativeBalance]| MovementRecords {
            actions: Vec::new(),
            events: Vec::new(),
        };
        let checked = self
            .movement_repository
            .check_register(&movements, &nothing, BatchLimits::default())
            .await?;
        Ok(matches!(
            checked,
            Checked::Refused(Registration::PeriodClosed(_))
        ))
    }

    async fn residue(
        &self,
        company_id: Uuid,
        product: &Product,
        request: &PostTicketStockRequest,
    ) -> Result<Residue, UseCaseError> {
        let Some(grams) = request.impurity_grams.filter(|grams| {
            *grams > 0 && request.kind == TicketStockKind::Entry && product.is_grain()
        }) else {
            return Ok(Residue::Nothing);
        };
        let settings = self.residue_setting_repository.list(company_id).await?;
        let Some(residue_id) = settings
            .iter()
            .find(|setting| setting.grain_product_id() == product.id())
            .and_then(ResidueSetting::residue_product_id)
        else {
            return Ok(Residue::Skipped(ResidueSkipped::NoResidueProduct));
        };
        Ok(self
            .product_repository
            .find_by_id(company_id, residue_id)
            .await?
            .filter(|residue| residue.unit() == MeasurementUnit::Kilogram)
            .map_or(
                Residue::Skipped(ResidueSkipped::ResidueProductUnavailable),
                |residue| Residue::Entry(residue, grams),
            ))
    }

    async fn register(
        &self,
        actor: &Actor,
        product: &Product,
        request: &PostTicketStockRequest,
        movements: &[Movement],
        residue: &Residue,
    ) -> Result<Registration, UseCaseError> {
        let category = |movement: &Movement| {
            match (movement.origin(), residue) {
                (MovementOrigin::TicketResidue(_), Residue::Entry(residue, _)) => residue,
                _ => product,
            }
            .category()
            .category()
        };
        let records = |saved: &[Movement], negatives: &[NegativeBalance]| {
            let (residues, posted): (Vec<&Movement>, Vec<&Movement>) =
                saved.iter().partition(|movement| {
                    matches!(movement.origin(), MovementOrigin::TicketResidue(_))
                });
            MovementRecords {
                actions: saved
                    .iter()
                    .map(|movement| {
                        movement_action(actor, "post_ticket_stock", movement, negatives)
                    })
                    .collect(),
                events: saved
                    .iter()
                    .map(|movement| {
                        movement_registered_with_coverage(
                            actor,
                            movement,
                            category(movement),
                            negatives,
                        )
                    })
                    .chain(posted.last().map(|movement| {
                        EventEnvelope::new(
                            actor,
                            &TicketStockPosted {
                                residue: residues.first().map(|entry| TicketStockResidue {
                                    movement_id: entry.id(),
                                    product_id: entry.first_line().product_id(),
                                    quantity_grams: entry.first_line().quantity(),
                                }),
                                residue_skipped: match residue {
                                    Residue::Skipped(why) => Some(*why),
                                    Residue::Nothing | Residue::Entry(..) => None,
                                },
                                ticket_id: request.ticket_id,
                                company_id: actor.company_id(),
                                movement_id: movement.id(),
                                negative_balance: NegativeBalance::of(negatives, movement.id())
                                    .first()
                                    .map(|negative| TicketNegativeBalance {
                                        harvest_id: negative.harvest_id,
                                        quantity: negative.quantity,
                                    }),
                                harvest_id: posted
                                    .first()
                                    .filter(|_| posted.len() == 1)
                                    .and_then(|only| only.first_line().harvest_id()),
                            },
                        )
                    }))
                    .collect(),
            }
        };
        Ok(self
            .movement_repository
            .register(movements, Some(&request.inbox), &records)
            .await?)
    }

    async fn harvest(
        &self,
        actor: &Actor,
        product: &Product,
        request: &PostTicketStockRequest,
        occurred_at: DateTime<Utc>,
    ) -> Result<Harvest, UseCaseError> {
        let whole = |harvest_id| {
            Harvest::Chosen(vec![Portion {
                harvest_id,
                quantity: request.quantity_grams,
                covered: false,
            }])
        };
        let Some(crop) = product.category().grain_crop() else {
            return Ok(whole(None));
        };
        let company_id = actor.company_id();
        if let Some(harvest_id) = request.harvest_id {
            let found = self
                .harvest_repository
                .find_by_id(company_id, harvest_id)
                .await?
                .filter(|harvest| harvest.crop() == crop);
            return Ok(match found {
                Some(harvest) => whole(Some(harvest.id())),
                None => Harvest::NotFound,
            });
        }
        if request.without_harvest {
            return Ok(whole(None));
        }

        let date = brasilia_date(occurred_at);
        let harvests = self.harvest_repository.of_crop(company_id, crop).await?;
        if request.kind == TicketStockKind::Entry {
            return Ok(whole(
                harvests
                    .iter()
                    .find(|harvest| harvest.contains(date))
                    .map(|harvest| harvest.id()),
            ));
        }

        let balances = self
            .stock_balance_repository
            .quantities_by_harvest(company_id, product.id(), request.owner_id)
            .await?;
        let may_go_negative = stock_policy::grain_ticket_may_go_negative(request.owner_id);
        let has_enough = |harvest_id: Option<Uuid>| {
            balances.get(&harvest_id).copied().unwrap_or_default() >= request.quantity_grams
        };
        let mut started: Vec<_> = harvests
            .iter()
            .filter(|harvest| harvest.starts_on() <= date)
            .collect();
        started.sort_by_key(|harvest| std::cmp::Reverse((harvest.starts_on(), harvest.id())));
        if self.outbound_harvest == OutboundHarvest::OldestFirst {
            let split = |order: &[Option<Uuid>], current| {
                let in_order: Vec<_> = order
                    .iter()
                    .map(|harvest_id| {
                        let balance = balances.get(harvest_id).copied().unwrap_or_default();
                        (*harvest_id, balance)
                    })
                    .collect();
                outbound_harvest::oldest_first(
                    request.quantity_grams,
                    &in_order,
                    current,
                    may_go_negative,
                )
            };
            let split_before = self.harvests_of_last_split(company_id, request).await?;
            let mut by_age: Vec<_> = harvests.iter().collect();
            by_age.sort_by_key(|harvest| (harvest.starts_on(), harvest.id()));
            let kept: Vec<Option<Uuid>> = std::iter::once(None)
                .chain(by_age.iter().map(|harvest| Some(harvest.id())))
                .filter(|harvest_id| split_before.contains(harvest_id))
                .collect();
            if !kept.is_empty()
                && kept.len() == split_before.len()
                && let Some(portions) = split(&kept, kept.last().copied().flatten())
            {
                return Ok(Harvest::Chosen(portions));
            }
            let in_order: Vec<Option<Uuid>> = std::iter::once(None)
                .chain(started.iter().rev().map(|harvest| Some(harvest.id())))
                .collect();
            let current = started.first().map(|harvest| harvest.id());
            return Ok(split(&in_order, current).map_or_else(|| whole(current), Harvest::Chosen));
        }
        if let Some(harvest) = started
            .iter()
            .find(|harvest| has_enough(Some(harvest.id())))
        {
            return Ok(whole(Some(harvest.id())));
        }
        if has_enough(None) {
            return Ok(whole(None));
        }
        let has_some =
            |harvest_id: Option<Uuid>| balances.get(&harvest_id).copied().unwrap_or_default() > 0;
        if let Some(harvest) = started.iter().find(|harvest| has_some(Some(harvest.id()))) {
            return Ok(whole(Some(harvest.id())));
        }
        if has_some(None) {
            return Ok(whole(None));
        }
        Ok(whole(started.first().map(|harvest| harvest.id())))
    }

    /// ADR 0055 D6: the harvests of the ticket's last posting, when it was split
    /// and took out the same product of the same owner; empty otherwise.
    async fn harvests_of_last_split(
        &self,
        company_id: Uuid,
        request: &PostTicketStockRequest,
    ) -> Result<Vec<Option<Uuid>>, UseCaseError> {
        let posted = self
            .movement_repository
            .find_by_origin(company_id, MovementOrigin::Ticket(request.ticket_id))
            .await?;
        let last_posting = posted.last().map(Movement::created_at);
        let exits: Vec<&Movement> = posted
            .iter()
            .filter(|movement| Some(movement.created_at()) == last_posting)
            .collect();
        let same_grain = exits.iter().all(|exit| {
            exit.kind() == MovementKind::Exit
                && exit.first_line().product_id() == request.product_id
                && exit.first_line().owner_id() == request.owner_id
        });
        if exits.len() < 2 || !same_grain {
            return Ok(Vec::new());
        }
        Ok(exits
            .iter()
            .map(|exit| exit.first_line().harvest_id())
            .collect())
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

fn movements(
    company_id: Uuid,
    product: &Product,
    request: &PostTicketStockRequest,
    occurred_at: DateTime<Utc>,
    portions: &[Portion],
    residue: &Residue,
) -> Option<Vec<Movement>> {
    let (kind, sign, counterparty_id) = match request.kind {
        TicketStockKind::Entry => (MovementKind::Entry, 1, None),
        TicketStockKind::Exit => (MovementKind::Exit, -1, request.counterparty_id),
    };
    let cost = if product.is_grain() || sign > 0 {
        LineCost::Known(0)
    } else {
        LineCost::Average
    };
    let residue = match residue {
        Residue::Entry(residue, grams) => Some(MovementDraft {
            company_id,
            kind: MovementKind::Entry,
            origin: MovementOrigin::TicketResidue(request.ticket_id),
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at,
            lines: vec![MovementLine::new(
                company_id,
                residue.id(),
                None,
                None,
                *grams,
                LineCost::Known(0),
            )],
        }),
        Residue::Nothing | Residue::Skipped(_) => None,
    };
    portions
        .iter()
        .map(|portion| {
            Movement::new(MovementDraft {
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
                    portion.harvest_id,
                    portion.quantity.checked_mul(sign)?,
                    cost,
                )],
            })
            .ok()
            .map(|movement| movement.keeping_within_balance(portion.covered))
        })
        .chain(residue.map(|draft| Movement::new(draft).ok()))
        .collect::<Option<Vec<_>>>()
        .map(Movement::posted_together)
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, TimeZone};
    use shared_kernel::events::MovementRegistered;
    use shared_kernel::{Page, PageRequest, RepositoryError};

    use super::*;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::repositories::fakes::residue_setting_repository::FakeResidueSettingRepository;
    use crate::application::repositories::traits::stock_balance_repository::StockBalanceFilter;
    use crate::application::usecases::fixtures::{
        decode, diesel, harvest, inbox, member, soybean, soybean_residue, system, urea,
    };
    use crate::enterprise::entities::harvest::Harvest as HarvestEntity;
    use crate::enterprise::entities::stock_balance::StockBalance;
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
        scale_with(balances, OutboundHarvest::MostRecent)
    }

    fn scale_with(balances: &[(Option<&str>, i64)], outbound_harvest: OutboundHarvest) -> Scale {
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
            outbound_harvest,
            Arc::new(FakeCompanyDirectory::default()),
            Arc::new(FakeResidueSettingRepository::default()),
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
            without_harvest: false,
            quantity_grams: quantity,
            impurity_grams: None,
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
    async fn a_ticket_left_sem_safra_moves_whole_without_a_harvest_whatever_the_balances() {
        for order in [OutboundHarvest::MostRecent, OutboundHarvest::OldestFirst] {
            for kind in [TicketStockKind::Entry, TicketStockKind::Exit] {
                let scale = scale_with(
                    &[
                        (Some("old"), 5_000),
                        (Some("current"), 5_000),
                        (None, 1_000),
                    ],
                    order,
                );
                let sent = |without_harvest| PostTicketStockRequest {
                    without_harvest,
                    ..request(&scale, kind, 2_000, at("2026-03-01T12:00:00Z"))
                };

                let left = post(&scale, sent(true)).await;
                let picked = post(&scale, sent(false)).await;

                assert_eq!(harvest_of(&left), None);
                let Outcome::Registered(movements) = &left else {
                    unreachable!()
                };
                assert_eq!(movements.len(), 1);
                assert_eq!(movements[0].lines()[0].quantity().abs(), 2_000);
                assert!(harvest_of(&picked).is_some());
            }
        }
    }

    #[tokio::test]
    async fn a_harvest_named_in_the_event_wins_over_sem_safra() {
        let scale = scale(&[]);

        let outcome = post(
            &scale,
            PostTicketStockRequest {
                harvest_id: Some(scale.old.id()),
                without_harvest: true,
                ..request(
                    &scale,
                    TicketStockKind::Entry,
                    1_000,
                    at("2026-03-01T12:00:00Z"),
                )
            },
        )
        .await;

        assert_eq!(harvest_of(&outcome), Some(scale.old.id()));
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

    fn portions(outcome: &Outcome) -> Vec<(Option<Uuid>, i64)> {
        let Outcome::Registered(movements) = outcome else {
            panic!("expected the exits, got {outcome:?}")
        };
        movements
            .iter()
            .map(|movement| {
                assert_eq!(movement.lines().len(), 1);
                let line = movement.first_line();
                (line.harvest_id(), -line.quantity())
            })
            .collect()
    }

    fn own(scale: &Scale, quantity: i64) -> PostTicketStockRequest {
        PostTicketStockRequest {
            owner_id: None,
            ..exit(scale, quantity)
        }
    }

    fn with_own_stock(old: i64, current: i64) -> Scale {
        let mut scale = scale_with(&[], OutboundHarvest::OldestFirst);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_balance(
                    (
                        scale.company_id,
                        scale.soybean.id(),
                        None,
                        Some(scale.old.id()),
                    ),
                    old,
                    0,
                )
                .with_balance(
                    (
                        scale.company_id,
                        scale.soybean.id(),
                        None,
                        Some(scale.current.id()),
                    ),
                    current,
                    0,
                )
                .with_products(std::slice::from_ref(&scale.soybean)),
        );
        scale.usecase.movement_repository = movements.clone();
        scale.usecase.stock_balance_repository = movements.clone();
        scale.movements = movements;
        scale
    }

    #[tokio::test]
    async fn the_oldest_harvest_goes_out_first_and_the_next_one_gives_the_rest() {
        let scale = scale_with(
            &[(Some("old"), 100), (Some("current"), 300)],
            OutboundHarvest::OldestFirst,
        );
        let request = exit(&scale, 250);
        let ticket_id = request.ticket_id;

        let outcome = post(&scale, request).await;

        let (old, current) = (Some(scale.old.id()), Some(scale.current.id()));
        assert_eq!(portions(&outcome), [(old, 100), (current, 150)]);
        let Outcome::Registered(movements) = &outcome else {
            unreachable!()
        };
        assert_eq!(movements[0].created_at(), movements[1].created_at());
        let events = scale.movements.events();
        assert_eq!(events.len(), 3);
        for (event, movement) in events.iter().zip(movements) {
            let registered: MovementRegistered = decode(event);
            assert_eq!(registered.movement_id, movement.id());
            assert_eq!(registered.source_ticket_id, Some(ticket_id));
            assert_eq!(registered.changes.len(), 1);
        }
        let posted = posted(&scale);
        assert_eq!(posted.movement_id, movements[1].id());
        assert_eq!(posted.harvest_id, None);
        assert_eq!(posted.negative_balance, None);
        assert_eq!(scale.movements.actions().len(), 2);
    }

    #[tokio::test]
    async fn what_no_harvest_covers_leaves_the_current_one_below_zero() {
        let scale = scale_with(
            &[(Some("old"), 100), (Some("current"), 50)],
            OutboundHarvest::OldestFirst,
        );

        let outcome = post(&scale, exit(&scale, 200)).await;

        let current = Some(scale.current.id());
        assert_eq!(
            portions(&outcome),
            [(Some(scale.old.id()), 100), (current, 100)]
        );
        assert_eq!(
            posted(&scale).negative_balance,
            Some(TicketNegativeBalance {
                harvest_id: current,
                quantity: -50,
            })
        );
    }

    #[tokio::test]
    async fn grain_without_harvest_goes_out_before_the_oldest_harvest() {
        let scale = scale_with(
            &[(None, 30), (Some("old"), 100)],
            OutboundHarvest::OldestFirst,
        );

        let outcome = post(&scale, exit(&scale, 50)).await;

        assert_eq!(portions(&outcome), [(None, 30), (Some(scale.old.id()), 20)]);
    }

    #[tokio::test]
    async fn every_exit_of_a_split_ticket_has_exactly_one_line() {
        let scale = scale_with(
            &[(None, 30), (Some("old"), 100), (Some("current"), 50)],
            OutboundHarvest::OldestFirst,
        );

        let outcome = post(&scale, exit(&scale, 200)).await;

        let Outcome::Registered(movements) = outcome else {
            panic!("expected the exits, got {outcome:?}")
        };
        let lines: Vec<_> = movements.iter().map(|exit| exit.lines().len()).collect();
        assert_eq!(lines, [1, 1, 1]);
        let changes: Vec<_> = scale.movements.events()[..3]
            .iter()
            .map(|event| decode::<MovementRegistered>(event).changes.len())
            .collect();
        assert_eq!(changes, [1, 1, 1]);
    }

    #[tokio::test]
    async fn oldest_first_leaves_out_a_harvest_that_starts_after_the_ticket() {
        let scale = scale_with(
            &[(Some("old"), 100), (Some("current"), 300)],
            OutboundHarvest::OldestFirst,
        );

        let outcome = post(
            &scale,
            request(
                &scale,
                TicketStockKind::Exit,
                150,
                at("2025-08-01T12:00:00Z"),
            ),
        )
        .await;

        assert_eq!(portions(&outcome), [(Some(scale.old.id()), 150)]);
        assert_eq!(posted(&scale).negative_balance.unwrap().quantity, -50);
    }

    #[tokio::test]
    async fn the_companys_own_stock_goes_oldest_first_and_only_the_current_harvest_below_zero() {
        let scale = with_own_stock(40, 200);
        let current = Some(scale.current.id());

        let outcome = post(&scale, own(&scale, 100)).await;
        let beyond = post(&scale, own(&scale, 141)).await;

        assert_eq!(
            portions(&outcome),
            [(Some(scale.old.id()), 40), (current, 60)]
        );
        assert_eq!(portions(&beyond), [(current, 141)]);
        assert_eq!(
            posted(&scale).negative_balance,
            Some(TicketNegativeBalance {
                harvest_id: current,
                quantity: -1,
            })
        );
    }

    #[tokio::test]
    async fn a_harvest_the_request_names_is_kept_under_oldest_first() {
        let scale = scale_with(
            &[(Some("old"), 100), (Some("current"), 300)],
            OutboundHarvest::OldestFirst,
        );

        let outcome = post(
            &scale,
            PostTicketStockRequest {
                harvest_id: Some(scale.current.id()),
                ..exit(&scale, 250)
            },
        )
        .await;

        assert_eq!(portions(&outcome), [(Some(scale.current.id()), 250)]);
    }

    /// The ticket was posted over the old and the current harvest and undone.
    fn split_and_undone(old: i64, current: i64, without_harvest: i64) -> (Scale, Uuid) {
        let mut scale = scale_with(&[], OutboundHarvest::OldestFirst);
        let ticket_id = Uuid::now_v7();
        let (soybean, joao) = (scale.soybean.id(), scale.joao);
        let exit = |harvest_id, quantity: i64| {
            Movement::new(MovementDraft {
                company_id: scale.company_id,
                kind: MovementKind::Exit,
                origin: MovementOrigin::Ticket(ticket_id),
                transfer_purpose: None,
                reason: None,
                counterparty_id: None,
                used_in_harvest_id: None,
                occurred_at: at("2026-03-10T12:00:00Z"),
                lines: vec![MovementLine::new(
                    scale.company_id,
                    soybean,
                    Some(joao),
                    harvest_id,
                    -quantity,
                    LineCost::Known(0),
                )],
            })
            .unwrap()
        };
        let (old_id, current_id) = (Some(scale.old.id()), Some(scale.current.id()));
        let mut movements =
            Movement::posted_together(vec![exit(old_id, 100), exit(current_id, 150)])
                .into_iter()
                .fold(
                    FakeMovementRepository::default(),
                    FakeMovementRepository::with_movement,
                );
        for (harvest_id, quantity) in [
            (old_id, old),
            (current_id, current),
            (None, without_harvest),
        ] {
            movements = movements.with_balance(
                (scale.company_id, soybean, Some(joao), harvest_id),
                quantity,
                0,
            );
        }
        let movements = Arc::new(movements);
        scale.usecase.movement_repository = movements.clone();
        scale.usecase.stock_balance_repository = movements.clone();
        scale.movements = movements;
        (scale, ticket_id)
    }

    fn again(scale: &Scale, ticket_id: Uuid, quantity: i64) -> PostTicketStockRequest {
        PostTicketStockRequest {
            ticket_id,
            ..exit(scale, quantity)
        }
    }

    #[tokio::test]
    async fn a_split_ticket_posted_again_keeps_its_harvests_and_other_tickets_do_not() {
        let (scale, ticket_id) = split_and_undone(100, 300, 70);
        let (old, current) = (Some(scale.old.id()), Some(scale.current.id()));

        let less = post(&scale, again(&scale, ticket_id, 220)).await;

        assert_eq!(portions(&less), [(old, 100), (current, 120)]);

        let (scale, _) = split_and_undone(100, 300, 70);
        let other = post(&scale, exit(&scale, 220)).await;

        assert_eq!(
            portions(&other),
            [
                (None, 70),
                (Some(scale.old.id()), 100),
                (Some(scale.current.id()), 50)
            ]
        );
    }

    #[tokio::test]
    async fn a_split_ticket_posted_again_heavier_leaves_the_excess_on_its_last_harvest() {
        let (scale, ticket_id) = split_and_undone(100, 150, 70);

        let outcome = post(&scale, again(&scale, ticket_id, 260)).await;

        let current = Some(scale.current.id());
        assert_eq!(
            portions(&outcome),
            [(Some(scale.old.id()), 100), (current, 160)]
        );
        assert_eq!(
            posted(&scale).negative_balance,
            Some(TicketNegativeBalance {
                harvest_id: current,
                quantity: -10,
            })
        );
    }

    #[tokio::test]
    async fn a_harvest_picked_by_hand_wins_over_those_of_a_split_ticket() {
        let (scale, ticket_id) = split_and_undone(100, 300, 0);
        let current = Some(scale.current.id());

        let outcome = post(
            &scale,
            PostTicketStockRequest {
                harvest_id: current,
                ..again(&scale, ticket_id, 220)
            },
        )
        .await;

        assert_eq!(portions(&outcome), [(current, 220)]);
        assert_eq!(posted(&scale).harvest_id, current);
    }

    #[tokio::test]
    async fn a_split_ticket_whose_owner_changed_takes_the_oldest_harvest_first_again() {
        let (mut scale, ticket_id) = split_and_undone(100, 300, 70);
        let maria = Uuid::now_v7();
        scale.usecase.partner_directory =
            Arc::new(FakePartnerDirectory::default().with(scale.company_id, maria, "Maria"));

        let outcome = post(
            &scale,
            PostTicketStockRequest {
                owner_id: Some(maria),
                occurred_at: at("2025-08-01T12:00:00Z"),
                ..again(&scale, ticket_id, 220)
            },
        )
        .await;

        assert_eq!(portions(&outcome), [(Some(scale.old.id()), 220)]);
    }

    struct StaleBalances {
        fresh: Arc<FakeMovementRepository>,
        stale: std::sync::Mutex<Vec<std::collections::HashMap<Option<Uuid>, i64>>>,
    }

    #[async_trait::async_trait]
    impl StockBalanceRepository for StaleBalances {
        async fn list(
            &self,
            company_id: Uuid,
            filter: &StockBalanceFilter,
            page: &PageRequest,
        ) -> Result<Page<StockBalance>, RepositoryError> {
            StockBalanceRepository::list(&*self.fresh, company_id, filter, page).await
        }

        async fn quantities_by_harvest(
            &self,
            company_id: Uuid,
            product_id: Uuid,
            owner_id: Option<Uuid>,
        ) -> Result<std::collections::HashMap<Option<Uuid>, i64>, RepositoryError> {
            let stale = self.stale.lock().unwrap().pop();
            match stale {
                Some(balances) => Ok(balances),
                None => {
                    self.fresh
                        .quantities_by_harvest(company_id, product_id, owner_id)
                        .await
                }
            }
        }

        async fn dismiss_negative(
            &self,
            company_id: Uuid,
            user_id: Uuid,
            without_harvests: &[Uuid],
            seen: &[crate::application::repositories::traits::stock_balance_repository::SeenBalance],
            action: shared_kernel::events::ActionPerformed,
        ) -> Result<i64, RepositoryError> {
            self.fresh
                .dismiss_negative(company_id, user_id, without_harvests, seen, action)
                .await
        }

        async fn partner_grain_by_harvest(
            &self,
            company_id: Uuid,
            owner_id: Uuid,
            crop: Crop,
            harvest_ids: &[Uuid],
        ) -> Result<std::collections::HashMap<Uuid, i64>, RepositoryError> {
            self.fresh
                .partner_grain_by_harvest(company_id, owner_id, crop, harvest_ids)
                .await
        }
    }

    fn reading_stale(scale: &mut Scale, times: usize) {
        let stale = std::collections::HashMap::from([(Some(scale.old.id()), 500)]);
        scale.usecase.stock_balance_repository = Arc::new(StaleBalances {
            fresh: scale.movements.clone(),
            stale: std::sync::Mutex::new(vec![stale; times]),
        });
    }

    #[tokio::test]
    async fn a_balance_taken_meanwhile_splits_the_ticket_again() {
        let mut scale = scale_with(
            &[(Some("old"), 100), (Some("current"), 300)],
            OutboundHarvest::OldestFirst,
        );
        reading_stale(&mut scale, 2);

        let outcome = post(&scale, exit(&scale, 250)).await;

        assert_eq!(
            portions(&outcome),
            [(Some(scale.old.id()), 100), (Some(scale.current.id()), 150)]
        );
        assert_eq!(scale.movements.events().len(), 3);
    }

    #[tokio::test]
    async fn balances_that_keep_changing_fail_the_event_and_write_nothing() {
        let mut scale = scale_with(&[(Some("old"), 100)], OutboundHarvest::OldestFirst);
        reading_stale(&mut scale, 3);
        let request = exit(&scale, 250);
        let entry = request.inbox;

        let result = scale
            .usecase
            .handle(&system(scale.company_id), request)
            .await;

        assert!(matches!(result, Err(UseCaseError::Repository(_))));
        assert!(!scale.movements.recorded(&entry));
        assert!(scale.movements.stored().is_empty());
        assert!(scale.movements.events().is_empty());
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

    fn covered(scale: &Scale) -> Vec<Option<i64>> {
        scale
            .movements
            .events()
            .iter()
            .filter(|event| event.event_type == "MovementRegistered")
            .map(|event| decode::<MovementRegistered>(event).covered_quantity)
            .collect()
    }

    #[tokio::test]
    async fn a_partners_exit_says_how_much_of_it_his_balance_covered() {
        for (balance, covered_part) in [
            (30_000, 30_000),
            (24_000, 24_000),
            (0, 0),
            (-6_000, 0),
            (90_000, 30_000),
        ] {
            let scale = scale(&[(Some("current"), balance)]);

            post(&scale, exit(&scale, 30_000)).await;

            assert_eq!(covered(&scale), [Some(covered_part)], "balance {balance}");
        }
    }

    #[tokio::test]
    async fn a_ticket_split_over_harvests_counts_each_covered_part_once() {
        let scale = scale_with(
            &[(Some("old"), 100), (Some("current"), 50)],
            OutboundHarvest::OldestFirst,
        );

        post(&scale, exit(&scale, 200)).await;

        assert_eq!(covered(&scale), [Some(100), Some(50)]);
    }

    #[tokio::test]
    async fn an_entry_and_an_own_exit_carry_no_covered_quantity() {
        let partner = scale(&[]);
        let company = with_own_stock(0, 500);

        post(
            &partner,
            PostTicketStockRequest {
                kind: TicketStockKind::Entry,
                ..exit(&partner, 200)
            },
        )
        .await;
        post(&company, own(&company, 200)).await;

        assert_eq!(covered(&partner), [None]);
        assert_eq!(covered(&company), [None]);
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
    async fn an_own_stock_exit_without_enough_anywhere_leaves_the_latest_started_harvest_below_zero()
     {
        let scale = scale(&[]);

        let outcome = post(&scale, own(&scale, 1_000)).await;

        let latest = Some(scale.current.id());
        assert_eq!(harvest_of(&outcome), latest);
        assert_eq!(
            posted(&scale).negative_balance,
            Some(TicketNegativeBalance {
                harvest_id: latest,
                quantity: -1_000,
            })
        );
    }

    #[tokio::test]
    async fn an_own_exit_of_a_product_outside_grain_beyond_the_balance_is_rejected() {
        let scale = scale(&[]);

        let outcome = post(
            &scale,
            PostTicketStockRequest {
                product_id: scale.urea.id(),
                ..own(&scale, 1_000)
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
    async fn a_chosen_own_stock_exit_without_enough_stock_goes_negative_there() {
        let scale = scale(&[]);
        let old = Some(scale.old.id());

        let outcome = post(
            &scale,
            PostTicketStockRequest {
                harvest_id: old,
                ..own(&scale, 1_000)
            },
        )
        .await;

        assert_eq!(harvest_of(&outcome), old);
        assert_eq!(
            posted(&scale).negative_balance,
            Some(TicketNegativeBalance {
                harvest_id: old,
                quantity: -1_000,
            })
        );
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
            without_harvest: request.without_harvest,
            quantity_grams: request.quantity_grams,
            impurity_grams: request.impurity_grams,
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
            OutboundHarvest::MostRecent,
            Arc::new(FakeCompanyDirectory::default()),
            Arc::new(FakeResidueSettingRepository::default()),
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
            OutboundHarvest::MostRecent,
            Arc::new(FakeCompanyDirectory::default()),
            Arc::new(FakeResidueSettingRepository::default()),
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
                OutboundHarvest::MostRecent,
                Arc::new(FakeCompanyDirectory::default()),
                Arc::new(FakeResidueSettingRepository::default()),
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

    #[tokio::test]
    async fn a_farm_ticket_takes_its_own_fertilizer_out_only_to_a_buyer() {
        let scale = scale(&[]);
        let movements = Arc::new(
            FakeMovementRepository::default().with_products(std::slice::from_ref(&scale.urea)),
        );
        let usecase = PostTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![scale.urea.clone()])),
            Arc::new(FakeHarvestRepository::default()),
            movements.clone(),
            Arc::new(FakePartnerDirectory::default().with(scale.company_id, scale.joao, "João")),
            OutboundHarvest::MostRecent,
            Arc::new(FakeCompanyDirectory::default().farm(scale.company_id)),
            Arc::new(FakeResidueSettingRepository::default()),
        );
        let exit = |owner_id, counterparty_id| PostTicketStockRequest {
            product_id: scale.urea.id(),
            owner_id,
            counterparty_id,
            ..request(&scale, TicketStockKind::Exit, 1_000, Utc::now())
        };
        let actor = system(scale.company_id);

        let refused = usecase.handle(&actor, exit(None, None)).await.unwrap().data;
        assert_eq!(refused, Outcome::Rejected("application_required"));
        assert!(movements.stored().is_empty());
        let rejected: TicketStockRejected = decode(&movements.events()[0]);
        assert_eq!(rejected.code, "application_required");

        let third_party = usecase
            .handle(&actor, exit(Some(scale.joao), None))
            .await
            .unwrap()
            .data;
        assert!(matches!(third_party, Outcome::Registered(_)));
        let to_a_buyer = usecase
            .handle(&actor, exit(None, Some(scale.joao)))
            .await
            .unwrap()
            .data;
        assert_ne!(to_a_buyer, Outcome::Rejected("application_required"));
    }

    /// The soybean's residue goes into the product answered.
    fn cleaning() -> (Scale, Product) {
        let mut scale = scale(&[]);
        let residue = soybean_residue(scale.company_id);
        scale.usecase.product_repository = Arc::new(FakeProductRepository::with(vec![
            scale.soybean.clone(),
            scale.urea.clone(),
            scale.diesel.clone(),
            residue.clone(),
        ]));
        choose(&mut scale, Some(residue.id()));
        (scale, residue)
    }

    fn choose(scale: &mut Scale, residue_id: Option<Uuid>) {
        let settings = FakeResidueSettingRepository::default().with(
            scale.company_id,
            scale.soybean.id(),
            residue_id,
        );
        scale.usecase.residue_setting_repository = Arc::new(settings);
    }

    fn holding(scale: &mut Scale, movements: FakeMovementRepository) {
        scale.movements = Arc::new(movements);
        scale.usecase.movement_repository = scale.movements.clone();
    }

    fn with_impurity(scale: &Scale, grams: i64) -> PostTicketStockRequest {
        PostTicketStockRequest {
            impurity_grams: Some(grams),
            ..request(
                scale,
                TicketStockKind::Entry,
                33_700_000,
                at("2026-03-01T12:00:00Z"),
            )
        }
    }

    #[tokio::test]
    async fn the_impurity_enters_the_own_stock_as_residue_together_with_the_partners_grain() {
        let (scale, residue) = cleaning();
        let request = with_impurity(&scale, 600_000);
        let ticket_id = request.ticket_id;

        let outcome = post(&scale, request).await;

        let Outcome::Registered(movements) = &outcome else {
            panic!("expected the grain and its residue, got {outcome:?}")
        };
        let [grain, entry] = movements.as_slice() else {
            panic!("expected two movements, got {movements:?}")
        };
        assert_eq!(grain.origin(), MovementOrigin::Ticket(ticket_id));
        assert_eq!(grain.first_line().owner_id(), Some(scale.joao));
        assert_eq!(grain.first_line().quantity(), 33_700_000);
        assert_eq!(entry.origin(), MovementOrigin::TicketResidue(ticket_id));
        assert_eq!(entry.kind(), MovementKind::Entry);
        assert_eq!(entry.occurred_at(), grain.occurred_at());
        assert_eq!(
            entry.lines(),
            [MovementLine::new(
                scale.company_id,
                residue.id(),
                None,
                None,
                600_000,
                LineCost::Known(0),
            )]
        );
        assert_eq!(
            posted(&scale),
            TicketStockPosted {
                ticket_id,
                company_id: scale.company_id,
                movement_id: grain.id(),
                negative_balance: None,
                harvest_id: Some(scale.current.id()),
                residue: Some(TicketStockResidue {
                    movement_id: entry.id(),
                    product_id: residue.id(),
                    quantity_grams: 600_000,
                }),
                residue_skipped: None,
            }
        );
        assert_eq!(scale.movements.actions().len(), 2);
    }

    #[tokio::test]
    async fn the_residue_goes_to_the_financeiro_with_its_own_category_and_no_source_ticket() {
        let (scale, residue) = cleaning();
        let request = with_impurity(&scale, 600_000);
        let ticket_id = request.ticket_id;

        post(&scale, request).await;

        let events = scale.movements.events();
        assert_eq!(events.len(), 3);
        let grain: MovementRegistered = decode(&events[0]);
        let entry: MovementRegistered = decode(&events[1]);
        assert_eq!(
            (grain.product_id, grain.category.as_str()),
            (scale.soybean.id(), "grain")
        );
        assert_eq!(
            (grain.source_ticket_id, grain.residue_of_ticket_id),
            (Some(ticket_id), None)
        );
        assert_eq!(
            (entry.product_id, entry.category.as_str()),
            (residue.id(), "animal_feed")
        );
        assert_eq!(
            (entry.source_ticket_id, entry.residue_of_ticket_id),
            (None, Some(ticket_id))
        );
        assert_eq!(entry.covered_quantity, None);
    }

    #[tokio::test]
    async fn without_a_residue_product_the_grain_enters_alone_and_the_answer_says_why() {
        let (mut scale, residue) = cleaning();
        let mut removed = soybean_residue(scale.company_id);
        removed.remove();
        scale.usecase.product_repository = Arc::new(FakeProductRepository::with(vec![
            scale.soybean.clone(),
            scale.diesel.clone(),
            residue.clone(),
            removed.clone(),
        ]));

        for (chosen, expected) in [
            (None, ResidueSkipped::NoResidueProduct),
            (
                Some(removed.id()),
                ResidueSkipped::ResidueProductUnavailable,
            ),
            (
                Some(scale.diesel.id()),
                ResidueSkipped::ResidueProductUnavailable,
            ),
        ] {
            choose(&mut scale, chosen);

            let outcome = post(&scale, with_impurity(&scale, 600_000)).await;

            assert!(matches!(&outcome, Outcome::Registered(saved) if saved.len() == 1));
            assert_eq!(posted(&scale).residue_skipped, Some(expected));
            assert_eq!(posted(&scale).residue, None);
        }

        scale.usecase.residue_setting_repository =
            Arc::new(FakeResidueSettingRepository::default().with(
                Uuid::now_v7(),
                scale.soybean.id(),
                Some(residue.id()),
            ));
        post(&scale, with_impurity(&scale, 600_000)).await;

        assert_eq!(
            posted(&scale).residue_skipped,
            Some(ResidueSkipped::NoResidueProduct),
            "the choice of another company"
        );
    }

    #[tokio::test]
    async fn a_ticket_that_leaves_no_residue_says_nothing_about_it() {
        let (mut scale, _) = cleaning();
        choose(&mut scale, None);

        for request in [
            PostTicketStockRequest {
                impurity_grams: None,
                ..with_impurity(&scale, 0)
            },
            with_impurity(&scale, 0),
            with_impurity(&scale, -1),
            PostTicketStockRequest {
                kind: TicketStockKind::Exit,
                ..with_impurity(&scale, 600_000)
            },
            PostTicketStockRequest {
                product_id: scale.urea.id(),
                ..with_impurity(&scale, 600_000)
            },
        ] {
            let outcome = post(&scale, request).await;

            assert!(matches!(&outcome, Outcome::Registered(saved) if saved.len() == 1));
            assert_eq!(posted(&scale).residue, None);
            assert_eq!(posted(&scale).residue_skipped, None);
        }
    }

    #[tokio::test]
    async fn a_residue_that_cannot_be_written_never_stops_the_grain() {
        let (mut scale, residue) = cleaning();
        let own = (scale.company_id, residue.id(), None, None);

        for movements in [
            FakeMovementRepository::default().with_purged(&[residue.id()]),
            FakeMovementRepository::default().with_balance(own, i64::MAX, 0),
        ] {
            holding(&mut scale, movements);

            let outcome = post(&scale, with_impurity(&scale, 600_000)).await;

            assert!(matches!(&outcome, Outcome::Registered(saved) if saved.len() == 1));
            assert_eq!(
                posted(&scale).residue_skipped,
                Some(ResidueSkipped::ResidueProductUnavailable)
            );
            assert_eq!(scale.movements.events().len(), 2);
        }
    }

    #[tokio::test]
    async fn a_refused_ticket_leaves_no_residue() {
        let (mut scale, _) = cleaning();

        for (request, code) in [
            (
                PostTicketStockRequest {
                    owner_id: Some(Uuid::now_v7()),
                    ..with_impurity(&scale, 600_000)
                },
                "owner_not_found",
            ),
            (
                PostTicketStockRequest {
                    harvest_id: Some(Uuid::now_v7()),
                    ..with_impurity(&scale, 600_000)
                },
                "harvest_not_found",
            ),
        ] {
            assert_eq!(post(&scale, request).await, Outcome::Rejected(code));
        }
        assert!(scale.movements.stored().is_empty());

        let soybean_id = scale.soybean.id();
        holding(
            &mut scale,
            FakeMovementRepository::default().with_purged(&[soybean_id]),
        );
        assert_eq!(
            post(&scale, with_impurity(&scale, 600_000)).await,
            Outcome::Rejected("product_not_found")
        );
        assert!(scale.movements.stored().is_empty());
    }
}
