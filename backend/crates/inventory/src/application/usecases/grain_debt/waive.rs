use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Actor, DomainError, PageMeta, PageRequest, StockShortfall, UseCaseError};
use uuid::Uuid;

use super::charge::{GRAIN_DEBT, harvest_label, kilograms_text, sacks_text};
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
use crate::application::usecases::movement::{
    balance_overflow, movement_json, movement_registered_payload, negative_balances_json,
    period_closed,
};
use crate::application::usecases::{LabelIds, load_labels};
use crate::enterprise::entities::grain_debt_action::{
    BoardPriceReference, GrainDebtAction, WaiveDraft,
};
use crate::enterprise::entities::harvest::Harvest;
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::entities::product::Product;
use crate::enterprise::value_objects::grain_debt_reason::{WAIVE, grain_debt_reason};
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub struct WaiveGrainDebtRequest {
    pub owner_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub reason: String,
    pub expected_open_quantity: i64,
}

pub struct WaiveGrainDebtResponse {
    pub data: GrainDebtHistoryResponse,
    /// The company's own balance it left below zero, if any.
    pub negative_balance: Option<NegativeBalance>,
}

/// "Não cobrar" (ADR 0046 D3.4): the owner, in person, lets a debt go with a reason. The company's own
/// stock takes the loss; no account is created.
pub struct WaiveGrainDebtUseCase {
    grain_debt_repository: Arc<dyn GrainDebtRepository>,
    board_price_directory: Arc<dyn BoardPriceDirectory>,
    names: ActionNames,
}

/// What names an action in the answer.
#[derive(Clone)]
pub struct ActionNames {
    pub products: Arc<dyn ProductRepository>,
    pub harvests: Arc<dyn HarvestRepository>,
    pub partners: Arc<dyn PartnerDirectory>,
    pub users: Arc<dyn UserDirectory>,
}

impl ActionNames {
    /// One action as the owner reads it in the history.
    pub(super) async fn entry(
        &self,
        company_id: Uuid,
        action: GrainDebtAction,
    ) -> Result<GrainDebtHistoryResponse, UseCaseError> {
        let labels = load_labels(
            self.products.as_ref(),
            self.harvests.as_ref(),
            Some(self.partners.as_ref()),
            company_id,
            LabelIds {
                products: vec![action.product_id()],
                harvests: action.harvest_id().into_iter().collect(),
                partners: vec![action.owner_id()],
            },
        )
        .await?;
        let people: Vec<Uuid> = std::iter::once(action.created_by())
            .chain(action.reversal().map(|reversal| reversal.reversed_by))
            .collect();
        let users = self.users.names(company_id, &people).await?;
        let residues = self
            .products
            .is_residue_product(company_id, action.product_id())
            .await?
            .then_some(action.product_id())
            .into_iter()
            .collect();
        let page = PageRequest::new(None, None)?;
        Ok(GrainDebtHistoryResponse {
            data: vec![action],
            labels,
            residues,
            users,
            titles: HashMap::new(),
            shows_money: true,
            shows_board_price: true,
            shows_people: true,
            meta: PageMeta::new(&page, 1),
        })
    }
}

/// The owner of the company, in person: never a key nor the assistant.
pub(in crate::application::usecases) fn owner_in_person(
    actor: &Actor,
) -> Result<Uuid, UseCaseError> {
    let user_id = actor.caller().require_user()?;
    if actor.caller().assistant_connection_id().is_some() {
        return Err(UseCaseError::Forbidden("owner"));
    }
    actor.require_owner()?;
    Ok(user_id)
}

fn positive(field: &'static str, quantity: i64, message: &str) -> Result<(), UseCaseError> {
    if quantity > 0 {
        return Ok(());
    }
    Err(UseCaseError::from(DomainError::Invalid {
        field,
        message: message.to_string(),
    }))
}

impl WaiveGrainDebtUseCase {
    pub fn new(
        grain_debt_repository: Arc<dyn GrainDebtRepository>,
        board_price_directory: Arc<dyn BoardPriceDirectory>,
        names: ActionNames,
    ) -> Self {
        Self {
            grain_debt_repository,
            board_price_directory,
            names,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: WaiveGrainDebtRequest,
    ) -> Result<WaiveGrainDebtResponse, UseCaseError> {
        let user_id = owner_in_person(actor)?;
        positive(
            "quantity",
            request.quantity,
            "A quantidade deve ser maior que zero.",
        )?;
        positive(
            "expected_open_quantity",
            request.expected_open_quantity,
            "Informe a quantidade em aberto que a tela mostrou.",
        )?;
        let reason = grain_debt_reason(&request.reason, WAIVE)?;

        let company_id = actor.company_id();
        let (product, harvest) = self.references(company_id, &request).await?;
        let now = Utc::now();
        let board = self
            .board_price_directory
            .in_effect(company_id, &[product.id()], now)
            .await?
            .get(&product.id())
            .copied();
        let action_id = Uuid::now_v7();
        let line = |owner_id, quantity, cost| {
            MovementLine::new(
                company_id,
                product.id(),
                owner_id,
                request.harvest_id,
                quantity,
                cost,
            )
        };
        let movement = Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::GrainDebtAction(action_id),
            transfer_purpose: Some(TransferPurpose::DebtWaived),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: now,
            lines: vec![
                line(None, -request.quantity, LineCost::Average),
                line(
                    Some(request.owner_id),
                    request.quantity,
                    LineCost::FromOrigin,
                ),
            ],
        })?;
        let action = GrainDebtAction::waive(
            WaiveDraft {
                id: action_id,
                owner_id: request.owner_id,
                product_id: product.id(),
                harvest_id: request.harvest_id,
                quantity: request.quantity,
                reason,
                reference: BoardPriceReference {
                    board_price_id: board.map(|price| price.board_price_id),
                    price_per_sack: board.map(|price| price.price_per_sack),
                },
                movement_id: movement.id(),
                created_by: user_id,
            },
            movement.created_at(),
        )?;

        let category = product.category().category();
        let records = |settled: &[Movement], negatives: &[NegativeBalance]| MovementRecords {
            actions: settled
                .iter()
                .map(|movement| waive_action(actor, &action, movement, negatives))
                .collect(),
            events: settled
                .iter()
                .map(|movement| {
                    let mut payload = movement_registered_payload(movement, category, None);
                    payload.actor_user_id = Some(user_id);
                    EventEnvelope::new(actor, &payload)
                })
                .collect(),
        };
        let outcome = self
            .grain_debt_repository
            .charge(
                &action,
                &movement,
                request.expected_open_quantity,
                None,
                &records,
            )
            .await?;
        let negative_balance = match outcome {
            ChargeOutcome::Charged(_, negative) => negative.map(|negative| *negative),
            ChargeOutcome::DebtNotFound | ChargeOutcome::Residue => {
                return Err(UseCaseError::NotFound(GRAIN_DEBT));
            }
            ChargeOutcome::DebtChanged => {
                return Err(UseCaseError::Conflict {
                    code: "grain_debt_changed",
                    message: "Esta dívida mudou desde que você abriu. Atualize e tente de novo."
                        .to_string(),
                });
            }
            ChargeOutcome::DebtExceeded { open_quantity } => {
                return Err(UseCaseError::FieldRule {
                    code: "grain_debt_exceeded",
                    field: "quantity",
                    message: if product.is_grain() {
                        format!(
                            "A quantidade passa da dívida em aberto: {} sc.",
                            sacks_text(open_quantity)
                        )
                    } else {
                        "A quantidade passa da dívida em aberto.".to_string()
                    },
                });
            }
            ChargeOutcome::InsufficientStock(shortfall) => {
                let is_residue = self
                    .names
                    .products
                    .is_residue_product(company_id, product.id())
                    .await?;
                return Err(own_stock_short(
                    actor,
                    &product,
                    is_residue,
                    harvest.as_ref(),
                    request.quantity,
                    shortfall,
                ));
            }
            ChargeOutcome::Overflow(line) => return Err(balance_overflow(line)),
            ChargeOutcome::Unavailable(entity) => return Err(UseCaseError::NotFound(entity)),
            ChargeOutcome::PeriodClosed(closed) => return Err(period_closed(closed, None)),
        };
        Ok(WaiveGrainDebtResponse {
            data: self.names.entry(company_id, action).await?,
            negative_balance,
        })
    }

    async fn references(
        &self,
        company_id: Uuid,
        request: &WaiveGrainDebtRequest,
    ) -> Result<(Product, Option<Harvest>), UseCaseError> {
        if !self
            .names
            .partners
            .exists(company_id, request.owner_id)
            .await?
        {
            return Err(UseCaseError::NotFound("partner"));
        }
        let product = self
            .names
            .products
            .find_by_id(company_id, request.product_id)
            .await?
            .ok_or(UseCaseError::NotFound("product"))?;
        let Some(harvest_id) = request.harvest_id else {
            return Ok((product, None));
        };
        let harvest = self
            .names
            .harvests
            .find_by_id(company_id, harvest_id)
            .await?
            .filter(|harvest| product.category().grain_crop() == Some(harvest.crop()))
            .ok_or(UseCaseError::NotFound("harvest"))?;
        Ok((product, Some(harvest)))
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
        let left = kilograms_text(shortfall.current);
        format!(
            "A companhia só tem {left} de {}. Registre a entrada que falta ou doe até {left}.",
            product.name()
        )
    } else if is_residue {
        format!(
            "O estoque da companhia não tem {} de {} para esta doação. Registre a entrada que falta ou doe uma quantidade menor.",
            kilograms_text(quantity),
            product.name()
        )
    } else {
        let missing = if product.is_grain() {
            format!("{} sc de {}", sacks_text(quantity), product.name())
        } else {
            format!("{} que baste", product.name())
        };
        format!(
            "O estoque da companhia não tem {missing} em {} para absorver esta perda. Registre as entradas que faltam antes de não cobrar.",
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

fn waive_action(
    actor: &Actor,
    action: &GrainDebtAction,
    movement: &Movement,
    negatives: &[NegativeBalance],
) -> ActionPerformed {
    let reference = action.reference();
    ActionPerformed::new(
        actor,
        "inventory.grain_debt.waive",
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
        "reason": action.reason(),
        "reference_board_price_id": reference.board_price_id,
        "reference_price_per_sack": reference.price_per_sack,
        "movement": movement_json(movement),
        "negative_balances": negative_balances_json(negatives),
    }))
    .personal_fields(["/reason"])
    .subject_ids([action.owner_id()])
    .read_permission("stock_balance:read")
}
