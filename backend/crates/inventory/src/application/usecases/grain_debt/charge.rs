use std::collections::HashMap;
use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once, record_removed};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Actor, PageMeta, PageRequest, StockShortfall, UseCaseError};
use uuid::Uuid;

use super::history::GrainDebtHistoryResponse;
use crate::application::ports::board_price_directory::BoardPriceDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::user_directory::UserDirectory;
use crate::application::repositories::traits::grain_debt_repository::{
    ChargeOutcome, GrainDebtRepository,
};
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{
    MovementRecords, NegativeBalance, Shortfall,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::movement::reverse::GRAIN_DEBT_CHARGE_REVERSAL_ACTIVE;
use crate::application::usecases::movement::{
    balance_overflow, brasilia_date, movement_json, movement_registered_payload,
    negative_balances_json, period_closed,
};
use crate::application::usecases::{LabelIds, load_labels, rule};
use crate::enterprise::entities::grain_debt_action::{
    BoardPriceReference, ChargeDraft, GrainDebtAction, check_charge,
};
use crate::enterprise::entities::harvest::Harvest;
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::entities::product::Product;
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub const GRAIN_DEBT: &str = "grain_debt";

/// SOC-09 (user, 2026-12-29): the debt of a residue product is charged in money too. On only in a
/// release after the one in which `finance` reads such a charge (#160).
pub const RESIDUE_DEBT_CHARGE_ACTIVE: bool = false;

pub const CONFIRMATION_REQUIRED: &str = if GRAIN_DEBT_CHARGE_REVERSAL_ACTIVE {
    "Confira quantidade e preço antes de cobrar."
} else {
    "Por enquanto esta cobrança não pode ser estornada. Confira quantidade e preço."
};

pub struct ChargeGrainDebtRequest {
    pub owner_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub price_per_sack: i64,
    pub expected_open_quantity: i64,
    pub due_on: Option<NaiveDate>,
    pub confirmed: bool,
    pub retry: Option<RequestKey>,
}

pub struct ChargeGrainDebtResponse {
    pub data: GrainDebtHistoryResponse,
    /// The company's own balance the charge left below zero, if any.
    pub negative_balance: Option<NegativeBalance>,
    /// The charge an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct ChargeGrainDebtUseCase {
    grain_debt_repository: Arc<dyn GrainDebtRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    board_price_directory: Arc<dyn BoardPriceDirectory>,
    user_directory: Arc<dyn UserDirectory>,
    residue_charge: bool,
}

fn grouped(whole: i128) -> String {
    let whole = whole.to_string();
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    grouped
}

pub fn sacks_text(grams: i64) -> String {
    let hundredths = (i128::from(grams).abs() * 100 + 30_000) / 60_000;
    format!("{},{:02}", grouped(hundredths / 100), hundredths % 100)
}

/// "1.200,5 kg"
pub(super) fn kilograms_text(grams: i64) -> String {
    let fraction = format!("{:03}", grams % 1_000);
    let fraction = fraction.trim_end_matches('0');
    let comma = if fraction.is_empty() { "" } else { "," };
    format!("{}{comma}{fraction} kg", grouped(i128::from(grams / 1_000)))
}

pub(super) fn harvest_label(harvest: Option<&Harvest>) -> String {
    harvest.map_or_else(
        || "sem safra".to_string(),
        |harvest| harvest.name().to_string(),
    )
}

impl ChargeGrainDebtUseCase {
    pub fn new(
        grain_debt_repository: Arc<dyn GrainDebtRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        board_price_directory: Arc<dyn BoardPriceDirectory>,
        user_directory: Arc<dyn UserDirectory>,
    ) -> Self {
        Self {
            grain_debt_repository,
            product_repository,
            harvest_repository,
            partner_directory,
            board_price_directory,
            user_directory,
            residue_charge: RESIDUE_DEBT_CHARGE_ACTIVE,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ChargeGrainDebtRequest,
    ) -> Result<ChargeGrainDebtResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        if actor.caller().assistant_connection_id().is_some() {
            return Err(UseCaseError::Forbidden("owner"));
        }
        actor.require_owner()?;
        let attempt = request
            .retry
            .clone()
            .map(|retry| Attempt::new(actor, retry))
            .transpose()?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.grain_debt_repository.find_attempt(attempt),
            self.save(actor, user_id, request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved((action, negative)) => {
                self.respond(actor, action, negative, false).await
            }
            Outcome::Replayed(id) => {
                let action = self
                    .grain_debt_repository
                    .find_action(actor.company_id(), id)
                    .await?
                    .filter(|action| action.reversal().is_none())
                    .ok_or_else(record_removed)?;
                self.respond(actor, action, None, true).await
            }
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        user_id: Uuid,
        request: ChargeGrainDebtRequest,
        attempt: Option<&Attempt>,
    ) -> Result<(GrainDebtAction, Option<NegativeBalance>), UseCaseError> {
        let now = Utc::now();
        check_charge(
            request.quantity,
            request.price_per_sack,
            request.due_on,
            brasilia_date(now),
        )?;
        if request.expected_open_quantity <= 0 {
            return Err(UseCaseError::from(shared_kernel::DomainError::Invalid {
                field: "expected_open_quantity",
                message: "Informe a quantidade em aberto que a tela mostrou.".to_string(),
            }));
        }
        if !request.confirmed {
            return Err(UseCaseError::FieldRule {
                code: "grain_debt_charge_unconfirmed",
                field: "confirmed",
                message: CONFIRMATION_REQUIRED.to_string(),
            });
        }

        let company_id = actor.company_id();
        let (product, harvest) = self.references(company_id, &request).await?;
        let is_residue = self
            .grain_debt_repository
            .residue_product_ids(company_id, &[product.id()])
            .await?
            .contains(&product.id());
        if is_residue && !self.residue_charge {
            return Err(rule(
                "residue_debt_grain_only",
                "A quirera é cobrada em grão, nunca em dinheiro.",
            ));
        }
        if !is_residue && !product.is_grain() {
            return Err(rule(
                "grain_debt_charge_not_grain",
                if self.residue_charge {
                    "Só dívidas de grão ou de quirera são cobradas em dinheiro."
                } else {
                    "Só dívidas de grão são cobradas em dinheiro."
                },
            ));
        }

        let board = self
            .board_price_directory
            .in_effect(company_id, &[product.id()], now)
            .await?
            .get(&product.id())
            .copied();
        let reference = BoardPriceReference {
            board_price_id: board.map(|price| price.board_price_id),
            price_per_sack: board.map(|price| price.price_per_sack),
        };
        let action_id = Uuid::now_v7();
        let movement = Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::GrainDebtAction(action_id),
            transfer_purpose: Some(TransferPurpose::Sale),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: now,
            lines: vec![
                MovementLine::new(
                    company_id,
                    product.id(),
                    None,
                    request.harvest_id,
                    -request.quantity,
                    LineCost::Average,
                ),
                MovementLine::new(
                    company_id,
                    product.id(),
                    Some(request.owner_id),
                    request.harvest_id,
                    request.quantity,
                    LineCost::FromOrigin,
                ),
            ],
        })?;
        let action = GrainDebtAction::charge(
            ChargeDraft {
                id: action_id,
                owner_id: request.owner_id,
                product_id: product.id(),
                harvest_id: request.harvest_id,
                quantity: request.quantity,
                price_per_sack: request.price_per_sack,
                due_on: request.due_on,
                charged_on: brasilia_date(movement.occurred_at()),
                reference,
                movement_id: movement.id(),
                created_by: user_id,
            },
            movement.created_at(),
        )?;

        let category = product.category().category();
        let records = |settled: &[Movement], negatives: &[NegativeBalance]| {
            let actions = settled
                .iter()
                .map(|movement| charge_action(actor, &action, movement, negatives))
                .collect();
            let events = settled
                .iter()
                .map(|movement| {
                    let mut payload = movement_registered_payload(movement, category, None);
                    payload.price_per_sack = action.price_per_sack();
                    payload.due_on = action.due_on();
                    payload.actor_user_id = Some(user_id);
                    EventEnvelope::new(actor, &payload)
                })
                .collect();
            MovementRecords { actions, events }
        };

        match self
            .grain_debt_repository
            .charge(
                &action,
                &movement,
                request.expected_open_quantity,
                attempt,
                &records,
            )
            .await?
        {
            ChargeOutcome::Charged(_, negative) => Ok((action, negative.map(|negative| *negative))),
            ChargeOutcome::DebtNotFound => Err(UseCaseError::NotFound(GRAIN_DEBT)),
            ChargeOutcome::DebtChanged => Err(UseCaseError::Conflict {
                code: "grain_debt_changed",
                message: "Esta dívida mudou desde que você abriu. Atualize e tente de novo."
                    .to_string(),
            }),
            ChargeOutcome::DebtExceeded { open_quantity } => Err(UseCaseError::FieldRule {
                code: "grain_debt_exceeded",
                field: "quantity",
                message: if is_residue {
                    format!(
                        "A quantidade passa da dívida em aberto: {}.",
                        kilograms_text(open_quantity)
                    )
                } else {
                    format!(
                        "A quantidade passa da dívida em aberto: {} sc.",
                        sacks_text(open_quantity)
                    )
                },
            }),
            ChargeOutcome::InsufficientStock(shortfall) => Err(own_stock_short(
                actor,
                &product,
                is_residue,
                harvest.as_ref(),
                request.quantity,
                shortfall,
            )),
            ChargeOutcome::Overflow(line) => Err(balance_overflow(line)),
            ChargeOutcome::Unavailable(entity) => Err(UseCaseError::NotFound(entity)),
            ChargeOutcome::PeriodClosed(closed) => Err(period_closed(closed, None)),
        }
    }

    async fn respond(
        &self,
        actor: &Actor,
        action: GrainDebtAction,
        negative_balance: Option<NegativeBalance>,
        replayed: bool,
    ) -> Result<ChargeGrainDebtResponse, UseCaseError> {
        let company_id = actor.company_id();
        let labels = load_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            Some(self.partner_directory.as_ref()),
            company_id,
            LabelIds {
                products: vec![action.product_id()],
                harvests: action.harvest_id().into_iter().collect(),
                partners: vec![action.owner_id()],
            },
        )
        .await?;
        let residues = self
            .grain_debt_repository
            .residue_product_ids(company_id, &[action.product_id()])
            .await?;
        let users = self
            .user_directory
            .names(company_id, &[action.created_by()])
            .await?;
        let page = PageRequest::new(None, None)?;
        Ok(ChargeGrainDebtResponse {
            data: GrainDebtHistoryResponse {
                data: vec![action],
                labels,
                residues,
                users,
                titles: HashMap::new(),
                shows_money: true,
                shows_board_price: true,
                shows_people: true,
                meta: PageMeta::new(&page, 1),
            },
            negative_balance,
            replayed,
        })
    }

    async fn references(
        &self,
        company_id: Uuid,
        request: &ChargeGrainDebtRequest,
    ) -> Result<(Product, Option<Harvest>), UseCaseError> {
        if !self
            .partner_directory
            .exists(company_id, request.owner_id)
            .await?
        {
            return Err(UseCaseError::NotFound("partner"));
        }
        let product = self
            .product_repository
            .find_by_id(company_id, request.product_id)
            .await?
            .ok_or(UseCaseError::NotFound("product"))?;
        let harvest = match request.harvest_id {
            Some(id) => {
                let harvest = self
                    .harvest_repository
                    .find_by_id(company_id, id)
                    .await?
                    .filter(|harvest| product.category().grain_crop() == Some(harvest.crop()))
                    .ok_or(UseCaseError::NotFound("harvest"))?;
                Some(harvest)
            }
            None => None,
        };
        Ok((product, harvest))
    }
}

fn own_stock_short(
    actor: &Actor,
    product: &Product,
    is_residue: bool,
    harvest: Option<&Harvest>,
    quantity: i64,
    shortfall: Shortfall,
) -> UseCaseError {
    let message = if is_residue && shortfall.current > 0 {
        format!(
            "A companhia só tem {} de {}. Registre a entrada que falta ou faça só uma parte.",
            kilograms_text(shortfall.current),
            product.name()
        )
    } else if is_residue {
        format!(
            "O estoque da companhia não tem {} de {} para esta cobrança. Registre a entrada que falta antes de cobrar.",
            kilograms_text(quantity),
            product.name()
        )
    } else {
        format!(
            "O estoque da companhia não tem {} sc de {} em {} para cobrir esta dívida. Registre as entradas que faltam ou compre o grão antes de cobrar.",
            sacks_text(quantity),
            product.name(),
            harvest_label(harvest)
        )
    };
    UseCaseError::StockShortfall {
        code: "insufficient_stock",
        message,
        field: "quantity",
        shortfall: Box::new(StockShortfall {
            index: shortfall.index,
            line: shortfall.line,
            product_id: shortfall.product_id,
            owner_id: shortfall.owner_id,
            harvest_id: shortfall.harvest_id,
            unit: product.unit().as_str().to_string(),
            current: shortfall.current,
            resulting: shortfall.resulting,
        }),
        shows_balances: actor.has("stock_balance:read"),
    }
}

fn charge_action(
    actor: &Actor,
    action: &GrainDebtAction,
    movement: &Movement,
    negatives: &[NegativeBalance],
) -> ActionPerformed {
    let reference = action.reference();
    ActionPerformed::new(
        actor,
        "inventory.grain_debt.charge",
        "grain_debt_action",
        action.id(),
    )
    .after(json!({
        "id": action.id(),
        "kind": action.kind().as_str(),
        "owner_id": action.owner_id(),
        "product_id": action.product_id(),
        "harvest_id": action.harvest_id(),
        "quantity": action.quantity(),
        "price_per_sack": action.price_per_sack(),
        "value": action.value(),
        "due_on": action.due_on(),
        "reference_board_price_id": reference.board_price_id,
        "reference_price_per_sack": reference.price_per_sack,
        "movement": movement_json(movement),
        "negative_balances": negative_balances_json(negatives),
    }))
    .subject_ids([action.owner_id()])
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::DomainError;
    use shared_kernel::events::MovementRegistered;

    use super::*;
    use crate::application::ports::fakes::board_price_directory::FakeBoardPriceDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::user_directory::FakeUserDirectory;
    use crate::application::repositories::fakes::grain_debt_repository::FakeGrainDebtRepository;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{
        decode, integration, member, owner, soybean, soybean_harvest, urea,
    };
    use crate::enterprise::value_objects::product::category::ProductCategory;
    use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;
    use crate::enterprise::value_objects::product::sub_items::FeedType;

    const SACK: i64 = 60_000;

    struct World {
        company_id: Uuid,
        owner: Actor,
        partner: Uuid,
        socio: Uuid,
        soybean: Product,
        quirera: Product,
        urea: Product,
        harvest: Harvest,
        debts: Arc<FakeGrainDebtRepository>,
        usecase: ChargeGrainDebtUseCase,
    }

    fn world_with(own: i64) -> World {
        let company_id = Uuid::now_v7();
        let owner = owner(company_id);
        let (partner, socio) = (Uuid::now_v7(), Uuid::now_v7());
        let soybean = soybean(company_id);
        let quirera = Product::new(
            company_id,
            "Quirera",
            ProductCategory::AnimalFeed(FeedType::CrackedCorn),
            MeasurementUnit::Kilogram,
        )
        .unwrap();
        let urea = urea(company_id);
        let harvest = soybean_harvest(company_id);
        let key = |product: &Product, owner_id: Option<Uuid>| {
            (company_id, product.id(), owner_id, Some(harvest.id()))
        };
        let debts = Arc::new(
            FakeGrainDebtRepository::default()
                .with_balance(key(&soybean, Some(partner)), -300 * SACK)
                .with_balance(key(&soybean, Some(socio)), -200 * SACK)
                .with_balance(key(&soybean, None), own)
                .with_balance((company_id, quirera.id(), Some(partner), None), -5 * SACK)
                .with_balance((company_id, quirera.id(), None, None), 50 * SACK)
                .with_balance((company_id, urea.id(), Some(partner), None), -1_000)
                .with_residue(company_id, quirera.id()),
        );
        let usecase = ChargeGrainDebtUseCase::new(
            debts.clone(),
            Arc::new(FakeProductRepository::with(vec![
                soybean.clone(),
                quirera.clone(),
                urea.clone(),
            ])),
            Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])),
            Arc::new(
                FakePartnerDirectory::default()
                    .with(company_id, partner, "João da Silva")
                    .with(company_id, socio, "Sócio Um"),
            ),
            Arc::new(FakeBoardPriceDirectory::default().with(
                company_id,
                soybean.id(),
                Utc::now() - Duration::days(1),
                6_500,
            )),
            Arc::new(FakeUserDirectory::default().with(
                company_id,
                owner.user_id().unwrap(),
                "Dona Maria",
            )),
        );
        World {
            company_id,
            owner,
            partner,
            socio,
            soybean,
            quirera,
            urea,
            harvest,
            debts,
            usecase,
        }
    }

    fn world() -> World {
        world_with(1_000 * SACK)
    }

    fn request(world: &World) -> ChargeGrainDebtRequest {
        ChargeGrainDebtRequest {
            owner_id: world.partner,
            product_id: world.soybean.id(),
            harvest_id: Some(world.harvest.id()),
            quantity: 100 * SACK,
            price_per_sack: 6_000,
            expected_open_quantity: 300 * SACK,
            due_on: None,
            confirmed: true,
            retry: None,
        }
    }

    async fn charge(
        world: &World,
        actor: &Actor,
        request: ChargeGrainDebtRequest,
    ) -> Result<ChargeGrainDebtResponse, UseCaseError> {
        world.usecase.handle(actor, request).await
    }

    fn owing_quirera(own: i64) -> World {
        let world = world();
        let key = |owner_id| (world.company_id, world.quirera.id(), owner_id, None);
        let debts = Arc::new(
            FakeGrainDebtRepository::default()
                .with_balance(key(Some(world.partner)), -1_200_000)
                .with_balance(key(None), own)
                .with_residue(world.company_id, world.quirera.id()),
        );
        World {
            usecase: ChargeGrainDebtUseCase {
                grain_debt_repository: debts.clone(),
                residue_charge: true,
                ..world.usecase
            },
            debts,
            ..world
        }
    }

    fn quirera_request(world: &World, quantity: i64) -> ChargeGrainDebtRequest {
        ChargeGrainDebtRequest {
            product_id: world.quirera.id(),
            harvest_id: None,
            quantity,
            price_per_sack: 3_000,
            expected_open_quantity: 1_200_000,
            ..request(world)
        }
    }

    fn assert_nothing_written(world: &World) {
        assert!(world.debts.charges().is_empty());
        assert!(world.debts.records().is_empty());
    }

    #[tokio::test]
    async fn charges_with_one_sale_transfer_one_action_one_audit_and_one_priced_event() {
        let world = world();
        let due_on = brasilia_date(Utc::now()) + Duration::days(30);

        let response = charge(
            &world,
            &world.owner,
            ChargeGrainDebtRequest {
                due_on: Some(due_on),
                ..request(&world)
            },
        )
        .await
        .unwrap();

        let charges = world.debts.charges();
        assert_eq!(charges.len(), 1);
        let (action, movement) = &charges[0];
        assert_eq!(response.data.data, vec![action.clone()]);
        assert_eq!(action.price_per_sack(), Some(6_000));
        assert_eq!(action.value(), Some(600_000));
        assert_eq!(action.due_on(), Some(due_on));
        assert_eq!(action.reference().price_per_sack, Some(6_500));
        assert_eq!(action.created_by(), world.owner.user_id().unwrap());
        assert_eq!(
            movement.origin(),
            MovementOrigin::GrainDebtAction(action.id())
        );
        assert_eq!(movement.transfer_purpose(), Some(TransferPurpose::Sale));
        assert_eq!(movement.lines()[0].owner_id(), None);
        assert_eq!(movement.lines()[0].quantity(), -100 * SACK);
        assert_eq!(movement.lines()[1].owner_id(), Some(world.partner));
        assert_eq!(movement.lines()[1].harvest_id(), Some(world.harvest.id()));
        assert_eq!(
            response
                .data
                .users
                .get(&action.created_by())
                .map(String::as_str),
            Some("Dona Maria")
        );

        let records = world.debts.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].actions.len(), 1);
        let audit = &records[0].actions[0];
        assert_eq!(audit.action, "inventory.grain_debt.charge");
        let after = audit.after.as_ref().unwrap();
        assert_eq!(after["price_per_sack"], 6_000);
        assert_eq!(after["reference_price_per_sack"], 6_500);
        assert_eq!(after["due_on"], json!(due_on));
        assert_eq!(records[0].events.len(), 1);
        let event: MovementRegistered = decode(&records[0].events[0]);
        assert_eq!(event.grain_debt_action_id, Some(action.id()));
        assert_eq!(event.origin.as_deref(), Some("grain_debt"));
        assert_eq!(event.price_per_sack, Some(6_000));
        assert_eq!(event.due_on, Some(due_on));
        assert_eq!(event.actor_user_id, world.owner.user_id());
        assert_eq!(event.transfer_purpose, Some(TransferPurpose::Sale));
        assert_eq!(event.category, "grain");
    }

    #[tokio::test]
    async fn without_a_board_price_the_owner_still_charges_and_no_reference_is_kept() {
        let world = world();
        let (actor, asked) = (world.owner.clone(), request(&world));
        let usecase = ChargeGrainDebtUseCase {
            board_price_directory: Arc::new(FakeBoardPriceDirectory::default()),
            ..world.usecase
        };

        let response = usecase.handle(&actor, asked).await.unwrap();

        assert_eq!(
            response.data.data[0].reference(),
            BoardPriceReference::default()
        );
    }

    #[tokio::test]
    async fn only_the_owner_in_person_charges() {
        let world = world();
        let actors = [
            member(world.company_id, &["movement:create", "stock_balance:read"]),
            integration(world.company_id, &["movement:create"]),
            world
                .owner
                .clone()
                .with_assistant_connection(Uuid::now_v7()),
        ];

        for actor in actors {
            assert!(matches!(
                charge(&world, &actor, request(&world)).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        assert_nothing_written(&world);
    }

    #[tokio::test]
    async fn refuses_a_charge_without_the_confirmation() {
        let world = world();

        let result = charge(
            &world,
            &world.owner,
            ChargeGrainDebtRequest {
                confirmed: false,
                ..request(&world)
            },
        )
        .await;

        let Err(UseCaseError::FieldRule { code, message, .. }) = result else {
            panic!("expected a refusal");
        };
        assert_eq!(code, "grain_debt_charge_unconfirmed");
        assert_eq!(message, CONFIRMATION_REQUIRED);
        assert_nothing_written(&world);
    }

    #[tokio::test]
    async fn refuses_a_price_of_zero_and_a_value_under_one_cent_before_writing() {
        let world = world();

        assert!(matches!(
            charge(
                &world,
                &world.owner,
                ChargeGrainDebtRequest {
                    price_per_sack: 0,
                    ..request(&world)
                }
            )
            .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "price_per_sack",
                ..
            }))
        ));
        assert!(matches!(
            charge(
                &world,
                &world.owner,
                ChargeGrainDebtRequest {
                    quantity: 29_999,
                    price_per_sack: 1,
                    ..request(&world)
                }
            )
            .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "grain_debt_charge_value_too_small",
                ..
            }))
        ));
        assert_nothing_written(&world);
    }

    #[tokio::test]
    async fn refuses_a_due_date_before_the_charge_date() {
        let world = world();

        assert!(matches!(
            charge(
                &world,
                &world.owner,
                ChargeGrainDebtRequest {
                    due_on: Some(brasilia_date(Utc::now()) - Duration::days(1)),
                    ..request(&world)
                }
            )
            .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "due_on",
                ..
            }))
        ));
        assert_nothing_written(&world);
    }

    #[tokio::test]
    async fn refuses_a_residue_product_and_a_non_grain_product() {
        let world = world();
        let cases = [
            (
                ChargeGrainDebtRequest {
                    product_id: world.quirera.id(),
                    harvest_id: None,
                    expected_open_quantity: 5 * SACK,
                    quantity: SACK,
                    ..request(&world)
                },
                "residue_debt_grain_only",
            ),
            (
                ChargeGrainDebtRequest {
                    product_id: world.urea.id(),
                    harvest_id: None,
                    expected_open_quantity: 1_000,
                    quantity: 1_000,
                    ..request(&world)
                },
                "grain_debt_charge_not_grain",
            ),
        ];

        for (request, expected) in cases {
            let result = charge(&world, &world.owner, request).await;
            assert!(
                matches!(result, Err(UseCaseError::Domain(DomainError::Rule { code, .. })) if code == expected),
                "{expected}"
            );
        }
        assert_nothing_written(&world);
    }

    #[tokio::test]
    async fn all_or_part_of_a_residue_debt_is_charged_in_money_once_its_switch_is_on() {
        let due_on = brasilia_date(Utc::now()) + Duration::days(30);
        for (quantity, value) in [(1_200_000, 60_000), (600_000, 30_000)] {
            let world = owing_quirera(3_000_000);

            let response = charge(
                &world,
                &world.owner,
                ChargeGrainDebtRequest {
                    due_on: Some(due_on),
                    ..quirera_request(&world, quantity)
                },
            )
            .await
            .unwrap();

            let action = &response.data.data[0];
            assert_eq!(action.value(), Some(value));
            assert_eq!(action.reference(), BoardPriceReference::default());
            assert!(response.data.residues.contains(&world.quirera.id()));
            assert!(response.negative_balance.is_none());
            let (_, movement) = &world.debts.charges()[0];
            assert_eq!(movement.transfer_purpose(), Some(TransferPurpose::Sale));
            let moved: Vec<_> = movement
                .lines()
                .iter()
                .map(|line| (line.owner_id(), line.harvest_id(), line.quantity()))
                .collect();
            assert_eq!(
                moved,
                [
                    (None, None, -quantity),
                    (Some(world.partner), None, quantity)
                ]
            );
            let records = world.debts.records();
            assert_eq!(records[0].actions[0].action, "inventory.grain_debt.charge");
            let event: MovementRegistered = decode(&records[0].events[0]);
            assert_eq!(event.category, "animal_feed");
            assert_eq!(event.origin.as_deref(), Some("grain_debt"));
            assert_eq!(event.grain_debt_action_id, Some(action.id()));
            assert_eq!(event.price_per_sack, Some(3_000));
            assert_eq!(event.due_on, Some(due_on));
        }
    }

    #[tokio::test]
    async fn a_residue_charge_past_the_debt_says_the_open_quantity_in_kilograms() {
        let world = owing_quirera(3_000_000);

        let result = charge(&world, &world.owner, quirera_request(&world, 1_200_001)).await;

        let Err(UseCaseError::FieldRule { code, message, .. }) = result else {
            panic!("expected a refusal");
        };
        assert_eq!(code, "grain_debt_exceeded");
        assert_eq!(message, "A quantidade passa da dívida em aberto: 1.200 kg.");
        assert_nothing_written(&world);
    }

    #[tokio::test]
    async fn a_residue_charge_past_the_company_stock_is_refused_and_says_what_is_left() {
        for (own, expected) in [
            (
                300_000,
                "A companhia só tem 300 kg de Quirera. Registre a entrada que falta ou faça só uma parte.",
            ),
            (
                0,
                "O estoque da companhia não tem 1.200 kg de Quirera para esta cobrança. Registre a entrada que falta antes de cobrar.",
            ),
        ] {
            let world = owing_quirera(own);

            let result = charge(&world, &world.owner, quirera_request(&world, 1_200_000)).await;

            let Err(UseCaseError::StockShortfall { code, message, .. }) = result else {
                panic!("expected a refusal");
            };
            assert_eq!(code, "insufficient_stock");
            assert_eq!(message, expected);
            assert_nothing_written(&world);
        }
    }

    #[tokio::test]
    async fn with_the_residue_charge_on_any_other_product_is_still_refused() {
        let world = owing_quirera(3_000_000);

        let result = charge(
            &world,
            &world.owner,
            ChargeGrainDebtRequest {
                product_id: world.urea.id(),
                ..quirera_request(&world, 1_000)
            },
        )
        .await;

        let Err(UseCaseError::Domain(DomainError::Rule { code, message })) = result else {
            panic!("expected a refusal");
        };
        assert_eq!(code, "grain_debt_charge_not_grain");
        assert_eq!(
            message,
            "Só dívidas de grão ou de quirera são cobradas em dinheiro."
        );
        assert_nothing_written(&world);
    }

    #[tokio::test]
    async fn only_the_owner_in_person_charges_a_residue_debt_of_his_company() {
        let world = owing_quirera(3_000_000);
        let assistant = world
            .owner
            .clone()
            .with_assistant_connection(Uuid::now_v7());

        for actor in [
            member(world.company_id, &["movement:create", "stock_balance:read"]),
            integration(world.company_id, &["movement:create"]),
            assistant,
        ] {
            assert!(matches!(
                charge(&world, &actor, quirera_request(&world, 1_200_000)).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        assert!(matches!(
            charge(
                &world,
                &owner(Uuid::now_v7()),
                quirera_request(&world, 1_200_000)
            )
            .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert_nothing_written(&world);
    }

    #[tokio::test]
    async fn a_socios_debt_is_charged_like_anyones() {
        let world = world();

        let response = charge(
            &world,
            &world.owner,
            ChargeGrainDebtRequest {
                owner_id: world.socio,
                quantity: 200 * SACK,
                price_per_sack: 6_000,
                expected_open_quantity: 200 * SACK,
                ..request(&world)
            },
        )
        .await
        .unwrap();

        let action = &response.data.data[0];
        assert_eq!(action.owner_id(), world.socio);
        assert_eq!(action.value(), Some(1_200_000));
        assert!(response.negative_balance.is_none());
        assert_eq!(world.debts.charges().len(), 1);
    }

    #[tokio::test]
    async fn a_charge_past_the_company_stock_is_accepted_and_says_so() {
        let world = world_with(80 * SACK);

        let response = charge(&world, &world.owner, request(&world)).await.unwrap();

        let negative = response.negative_balance.unwrap();
        assert_eq!(negative.owner_id, None);
        assert_eq!(negative.quantity, -20 * SACK);
        let records = world.debts.records();
        let after = records[0].actions[0].after.as_ref().unwrap();
        assert_eq!(after["negative_balances"][0]["quantity"], -20 * SACK);
    }

    #[tokio::test]
    async fn a_changed_debt_is_a_conflict_and_a_larger_quantity_is_refused() {
        let world = world();

        assert!(matches!(
            charge(
                &world,
                &world.owner,
                ChargeGrainDebtRequest {
                    expected_open_quantity: 200 * SACK,
                    ..request(&world)
                }
            )
            .await,
            Err(UseCaseError::Conflict {
                code: "grain_debt_changed",
                ..
            })
        ));
        let Err(UseCaseError::FieldRule { code, message, .. }) = charge(
            &world,
            &world.owner,
            ChargeGrainDebtRequest {
                quantity: 301 * SACK,
                ..request(&world)
            },
        )
        .await
        else {
            panic!("expected a refusal");
        };
        assert_eq!(code, "grain_debt_exceeded");
        assert_eq!(
            message,
            "A quantidade passa da dívida em aberto: 300,00 sc."
        );
        assert_nothing_written(&world);
    }

    #[tokio::test]
    async fn a_balance_that_is_no_longer_negative_is_not_found() {
        let world = world();
        let paid = Uuid::now_v7();
        let (actor, asked) = (world.owner.clone(), request(&world));
        let usecase = ChargeGrainDebtUseCase {
            partner_directory: Arc::new(FakePartnerDirectory::default().with(
                world.company_id,
                paid,
                "Pago",
            )),
            ..world.usecase
        };

        assert!(matches!(
            usecase
                .handle(
                    &actor,
                    ChargeGrainDebtRequest {
                        owner_id: paid,
                        ..asked
                    }
                )
                .await,
            Err(UseCaseError::NotFound(GRAIN_DEBT))
        ));
        assert!(world.debts.charges().is_empty());
    }

    #[tokio::test]
    async fn ids_of_another_company_are_not_found_and_nothing_is_written() {
        let world = world();
        let other = owner(Uuid::now_v7());

        assert!(matches!(
            charge(&world, &other, request(&world)).await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(matches!(
            charge(
                &world,
                &world.owner,
                ChargeGrainDebtRequest {
                    harvest_id: Some(soybean_harvest(Uuid::now_v7()).id()),
                    ..request(&world)
                }
            )
            .await,
            Err(UseCaseError::NotFound("harvest"))
        ));
        assert!(matches!(
            charge(
                &world,
                &world.owner,
                ChargeGrainDebtRequest {
                    product_id: soybean(Uuid::now_v7()).id(),
                    ..request(&world)
                }
            )
            .await,
            Err(UseCaseError::NotFound("product"))
        ));
        assert_nothing_written(&world);
    }

    #[test]
    fn sacks_are_written_with_two_decimals_in_portuguese() {
        assert_eq!(sacks_text(6_000_000), "100,00");
        assert_eq!(sacks_text(18_000_000), "300,00");
        assert_eq!(sacks_text(30_000), "0,50");
        assert_eq!(sacks_text(60_000_000_000), "1.000.000,00");
        assert_eq!(sacks_text(299), "0,00");
        assert_eq!(sacks_text(300), "0,01");
    }

    #[test]
    fn kilograms_are_written_with_no_more_decimals_than_they_need() {
        assert_eq!(kilograms_text(300_000), "300 kg");
        assert_eq!(kilograms_text(1_200_500), "1.200,5 kg");
        assert_eq!(kilograms_text(45), "0,045 kg");
    }
}
